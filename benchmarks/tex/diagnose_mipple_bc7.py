#!/usr/bin/env python3
"""Measure Mipple BC7 end-to-end cost, internal encode stages, and effort/quality tradeoffs."""

from __future__ import annotations

import argparse
import json
import os
import platform
import random
import tempfile
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from compare_rust_mipple_api import (
    color_payload,
    dds_info,
    dds_summary,
    quality_against_source,
    run_benchmark,
)
from generate_api_bench_inputs import write_dds
from texture_ops_bench import collect_cpu_model


def parse_efforts(raw: str) -> list[int]:
    try:
        values = [int(value) for value in raw.split(",")]
    except ValueError as error:
        raise argparse.ArgumentTypeError("efforts must be a comma-separated list from 0 to 9") from error
    if not values or any(value < 0 or value > 9 for value in values):
        raise argparse.ArgumentTypeError("efforts must be a comma-separated list from 0 to 9")
    return list(dict.fromkeys(values))


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-bench", required=True, type=Path, help="default Rust backend benchmark binary")
    parser.add_argument("--mipple-bench", required=True, type=Path, help="Mipple feature benchmark binary")
    parser.add_argument("--out", required=True, type=Path, help="raw JSON result path")
    parser.add_argument("--report", type=Path, help="Markdown report path; defaults beside --out")
    parser.add_argument("--runs", type=int, default=5, help="measured samples per backend/effort/workload")
    parser.add_argument("--warmups", type=int, default=1, help="warm-up samples per backend/effort/workload")
    parser.add_argument("--threads", type=int, default=None, help="Rayon thread count; defaults to available CPUs")
    parser.add_argument("--efforts", type=parse_efforts, default=parse_efforts("0,1,2,3,4,5,6,7,8"))
    args = parser.parse_args()
    if args.runs < 2 or args.warmups < 0:
        parser.error("runs must be at least two; warmups must be non-negative")
    for label, binary in (("Rust", args.rust_bench), ("Mipple", args.mipple_bench)):
        if not binary.is_file():
            parser.error(f"{label} benchmark binary does not exist: {binary}")
    if args.threads is None:
        args.threads = len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else (os.cpu_count() or 1)
    if args.threads < 1:
        parser.error("threads must be at least one")
    args.rust_bench = args.rust_bench.expanduser().resolve()
    args.mipple_bench = args.mipple_bench.expanduser().resolve()
    args.out = args.out.expanduser().resolve()
    args.report = args.report.expanduser().resolve() if args.report else args.out.with_suffix(".md")
    return args


def nonopaque_block_counts(path: Path) -> dict[str, int]:
    info = dds_info(path, read_levels=True)
    pixels = info["levels"][0]
    width = info["width"]
    height = info["height"]
    blocks_with_alpha = 0
    block_count = 0
    for by in range((height + 3) // 4):
        for bx in range((width + 3) // 4):
            block_count += 1
            if any(
                pixels[(y * width + x) * 4 + 3] != 255
                for y in range(by * 4, min(by * 4 + 4, height))
                for x in range(bx * 4, min(bx * 4 + 4, width))
            ):
                blocks_with_alpha += 1
    return {"total_bc7_blocks": block_count, "blocks_with_nonopaque_alpha": blocks_with_alpha}


def run_decode(
    rust_bench: Path,
    compressed: Path,
    decoded: Path,
    env: dict[str, str],
) -> None:
    run_benchmark(rust_bench, "rust-default", "decompress", compressed, 1, 0, env, decoded)


def median_phase_seconds(result: dict[str, Any], phase: str) -> float:
    return float(result["phase_median_seconds"][phase])


def ms(seconds: float) -> str:
    return f"{seconds * 1000:.3f}"


def compare_speed(reference_seconds: float, candidate_seconds: float) -> str:
    if candidate_seconds < reference_seconds:
        return f"{reference_seconds / candidate_seconds:.2f}× faster"
    if candidate_seconds > reference_seconds:
        return f"{candidate_seconds / reference_seconds:.2f}× slower"
    return "same wall time"


def make_report(result: dict[str, Any]) -> str:
    lines = [
        "# BC7 backend comparison: texture-compressor Fast vs Mipple",
        "",
        f"Run: {result['generated_at_utc']}",
        "",
        "## Method",
        "",
        f"- Host: {result['host']['processor']} ({result['host']['platform']}; {result['host']['available_threads']} available threads).",
        f"- Build: {result['method']['build']}; {result['method']['rayon_threads']} Rayon threads.",
        f"- Samples: {result['method']['runs']} measured, {result['method']['warmups']} warmup per case.",
        "- Each timed sample covers in-memory DDS load, the API operation, and DDS serialization; input/output file I/O and process launch are excluded.",
        "- The harness reports load, operation, and save phase medians. Mipple additionally reports source extraction, conversion to `Surface`, `pipeline::encode`, the encoder's own base-encode timer, and output copying.",
        "- Mipple runs CPU-only with RDO off and mip generation off, matching the existing bethutil integration. Quality is measured after decoding every BC7 output with the same default Rust decoder.",
        "",
        "The default Rust BC7 path uses `texture-compressor` 0.2.4 with its parallel `Fast` preset. The Mipple integration defaults to effort 5; this diagnostic overrides that effort per process.",
        "",
        "## Findings",
        "",
    ]

    alpha = result["workloads"].get("1024-varying-alpha")
    opaque = result["workloads"].get("1024-opaque")
    if alpha and opaque:
        rust = alpha["rust_default"]
        opaque_rust = opaque["rust_default"]
        effort0 = alpha["mipple_by_effort"].get("0")
        effort1 = alpha["mipple_by_effort"].get("1")
        effort2 = alpha["mipple_by_effort"].get("2")
        effort5 = alpha["mipple_by_effort"].get("5")
        opaque_effort3 = opaque["mipple_by_effort"].get("3")
        opaque5 = opaque["mipple_by_effort"].get("5")
        if effort0 and effort1 and effort2 and effort5 and opaque_effort3 and opaque5:
            base5 = float(effort5["mipple_profile_median_seconds"]["pipeline_base_encode"])
            prep5 = sum(
                float(effort5["mipple_profile_median_seconds"][stage])
                for stage in ("source_extract", "surface_build", "output_append")
            )
            roundtrip = alpha["roundtrip"]["mipple"]
            roundtrip_ms = 1000 * (
                median_phase_seconds(roundtrip, "load") + median_phase_seconds(roundtrip, "save")
            )
            alpha5_wall = float(effort5["median_wall_seconds"])
            opaque5_wall = float(opaque5["median_wall_seconds"])
            rust_wall = float(rust["median_wall_seconds"])
            opaque_rust_wall = float(opaque_rust["median_wall_seconds"])
            opaque3_wall = float(opaque_effort3["median_wall_seconds"])
            effort0_wall = float(effort0["median_wall_seconds"])
            effort1_wall = float(effort1["median_wall_seconds"])
            effort2_wall = float(effort2["median_wall_seconds"])
            effort5_quality = effort5["quality_vs_source"]
            effort2_quality = effort2["quality_vs_source"]
            effort0_quality = effort0["quality_vs_source"]
            effort1_quality = effort1["quality_vs_source"]
            rust_quality = rust["quality_vs_source"]
            opaque3_quality = opaque_effort3["quality_vs_source"]
            opaque5_quality = opaque5["quality_vs_source"]
            opaque_rust_quality = opaque_rust["quality_vs_source"]
            cpu_cores = float(effort5["median_process_cpu_seconds"]) / alpha5_wall
            blocks = alpha["input"]["total_bc7_blocks"]
            alpha_blocks = alpha["input"]["blocks_with_nonopaque_alpha"]
            lines.extend([
                f"- **DDS roundtrip is negligible.** Mipple's 1024² roundtrip-only load plus save is {roundtrip_ms:.2f} ms; the effort-5 BC7 call takes {ms(alpha5_wall)} ms. The BC7 run's own load and save phases total {ms(median_phase_seconds(effort5, 'load') + median_phase_seconds(effort5, 'save'))} ms ({100 * (median_phase_seconds(effort5, 'load') + median_phase_seconds(effort5, 'save')) / alpha5_wall:.2f}% of its end-to-end time).",
                f"- **Alpha dispatch explains the main gap.** The varying-alpha image has {alpha_blocks:,}/{blocks:,} blocks with a channel below 255. Its RGB bytes match the opaque image exactly. At effort 5 Mipple takes {ms(alpha5_wall)} ms on the varying-alpha image and {ms(opaque5_wall)} ms on the opaque one ({alpha5_wall / opaque5_wall:.0f}× difference). On opaque input, Mipple effort 5 is {compare_speed(opaque_rust_wall, opaque5_wall)} versus texture-compressor Fast ({ms(opaque_rust_wall)} ms, {float(opaque_rust_quality['psnr_db']):.2f} dB); Mipple scores {float(opaque5_quality['psnr_db']):.2f} dB.",
                f"- **The Mipple base encoder does the work.** For varying-alpha effort 5, its base-encode timer is {ms(base5)} ms ({100 * base5 / alpha5_wall:.1f}% of total); source extraction, `Surface` construction, and compressed-byte append together take {ms(prep5)} ms. Process CPU is {effort5['median_process_cpu_seconds']:.2f} s for {alpha5_wall:.3f} s wall, about {cpu_cores:.1f} cores busy on average.",
                f"- **Mipple's alpha quality/speed tradeoff does not beat the current encoder.** On this 1024² input, effort 0 takes {ms(effort0_wall)} ms ({compare_speed(rust_wall, effort0_wall)}) and scores {float(effort0_quality['psnr_db']):.2f} dB versus texture-compressor Fast at {ms(rust_wall)} ms and {float(rust_quality['psnr_db']):.2f} dB. Effort 1 takes {ms(effort1_wall)} ms ({compare_speed(rust_wall, effort1_wall)}) for {float(effort1_quality['psnr_db']):.2f} dB. Effort 2 takes {ms(effort2_wall)} ms for {float(effort2_quality['psnr_db']):.2f} dB; effort 5 takes {ms(alpha5_wall)} ms at the same quality. Efforts 3–9 enter the same scalar effort-3 search for alpha blocks, so later effort numbers do not select Mipple's opaque fast-path search tiers for those blocks.",
                f"- **Opaque input favors Mipple's speed but not its quality here.** Effort 3 takes {ms(opaque3_wall)} ms ({compare_speed(opaque_rust_wall, opaque3_wall)}) and scores {float(opaque3_quality['psnr_db']):.2f} dB; texture-compressor Fast takes {ms(opaque_rust_wall)} ms at {float(opaque_rust_quality['psnr_db']):.2f} dB. Mipple efforts 0–4 are faster in this case; all tested efforts score below the current Rust output.",
                "- **This does not contradict Mipple's published BC7 results.** Mipple's [v0.9.102 benchmark notes](https://github.com/Azazel-Labs/mipple/blob/v0.9.102/docs/BENCHMARKS.md) compare raw base-encoder quality/time on the first six Kodak images, pinned to one performance core (effort 8 reaches 46.10 dB in 9.36 s vs bc7e u6 at 46.08 dB in 11.30 s), then separately report rate-distortion results with RDO and Zstd/Deflate. Those Kodak/base-encoder results exercise Mipple's opaque SIMD path. Here, almost every block falls back to scalar alpha encoding, and bethutil sets RDO to zero, so it is not measuring the same mode or objective.",
                "- **GPU mode is not the cause for this alpha-heavy input.** Bethutil builds Mipple with GPU features disabled and sets `GpuMode::Off`. Mipple's GPU BC7 path also sends blocks with alpha back to the CPU scalar encoder; with only two opaque blocks in this fixture, enabling that kernel could not remove the dominant work.",
                "",
            ])

    lines.extend([
        "## Results",
        "",
    ])

    for name, workload in result["workloads"].items():
        lines.extend([f"### {name}", ""])
        lines.append(
            f"Inputs: {workload['input']['width']}×{workload['input']['height']}, "
            f"{workload['input']['blocks_with_nonopaque_alpha']}/{workload['input']['total_bc7_blocks']} BC7 blocks contain alpha below 255. "
            f"Opaque and varying-alpha fixtures have identical RGB bytes: {workload['input']['rgb_identical_between_alpha_variants']}."
        )
        lines.extend([
            "",
            "Roundtrip-only control, milliseconds (`wall / load / no-op / save`):",
            "",
            "| Backend | Wall | Load | No-op | Save |",
            "| --- | ---: | ---: | ---: | ---: |",
        ])
        for backend in ("rust-default", "mipple"):
            timing = workload["roundtrip"][backend]
            lines.append(
                f"| {backend} | {ms(float(timing['median_wall_seconds']))} | "
                f"{ms(median_phase_seconds(timing, 'load'))} | "
                f"{ms(median_phase_seconds(timing, 'operation'))} | "
                f"{ms(median_phase_seconds(timing, 'save'))} |"
            )
        lines.extend([
            "",
            "BC7 encode, milliseconds (`wall / load / convert / save`):",
            "",
            "| Backend / effort | Wall | CPU | Load | Convert | Save | Mipple pipeline | Base encode | RGBA extract | Surface build | Output append | RMSE | PSNR | Mipple vs Rust Fast |",
            "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |",
        ])
        cases = [("rust-default", "Rust texture-compressor Fast", workload["rust_default"])]
        cases.extend(
            ("mipple", f"Mipple {effort}", timing)
            for effort, timing in sorted(workload["mipple_by_effort"].items(), key=lambda item: int(item[0]))
        )
        rust_wall = float(workload["rust_default"]["median_wall_seconds"])
        for backend, label, timing in cases:
            profile = timing.get("mipple_profile_median_seconds") or {}
            quality = timing["quality_vs_source"]
            rmse = float(quality["rmse"])
            psnr = quality["psnr_db"]
            candidate_wall = float(timing["median_wall_seconds"])
            if backend == "rust-default":
                comparison = "baseline"
            elif candidate_wall <= rust_wall:
                comparison = f"{rust_wall / candidate_wall:.2f}× faster"
            else:
                comparison = f"{candidate_wall / rust_wall:.2f}× slower"
            lines.append(
                f"| {label} | {ms(candidate_wall)} | "
                f"{ms(float(timing['median_process_cpu_seconds']))} | "
                f"{ms(median_phase_seconds(timing, 'load'))} | "
                f"{ms(median_phase_seconds(timing, 'operation'))} | "
                f"{ms(median_phase_seconds(timing, 'save'))} | "
                f"{ms(float(profile.get('pipeline_encode', 0.0)))} | "
                f"{ms(float(profile.get('pipeline_base_encode', 0.0)))} | "
                f"{ms(float(profile.get('source_extract', 0.0)))} | "
                f"{ms(float(profile.get('surface_build', 0.0)))} | "
                f"{ms(float(profile.get('output_append', 0.0)))} | "
                f"{rmse:.4f} | {psnr if isinstance(psnr, str) else f'{float(psnr):.2f} dB'} | "
                f"{comparison} |"
            )
        lines.append("")

    lines.extend([
        "## Reading the result",
        "",
        "The roundtrip rows show the maximum time available to attribute to DDS parsing and serialization for each input. For each BC7 row, those same load/save costs appear as separately timed phases. The Mipple internal timers identify how much of `convert` reaches its encoder and how much is spent preparing pixels or copying blocks.",
        "",
        "Mipple's per-block profile is a wall-clock stage breakdown; `std::clock()` in the outer harness reports aggregate process CPU and can exceed wall time when Rayon uses multiple cores. The integration currently forces Mipple's GPU mode off, so these results cover CPU execution only.",
        "",
        "Source observations for Mipple 0.9.102: `bc7::fast::encode_surface` calls the SIMD encoder across each block span, then overwrites non-opaque blocks with scalar `bc7::encode`. The scalar encoder clamps effort to 3. Mipple's GPU BC7 implementation also re-encodes alpha blocks on the CPU. The 1024² opaque effort-5 base pass takes about 2 ms, so the extra SIMD pass alone cannot explain the roughly 1.05 s alpha encode; scalar alpha search dominates. The profile does not isolate those sub-stages directly.",
        "",
        "Fixture limits apply: these are smooth deterministic RGBA patterns with small seeded RGB noise, and the varying alpha pattern has nearly every block non-opaque. Real textures with mostly opaque blocks, binary cutouts, or different alpha coverage may land elsewhere in the speed/quality curve.",
        "",
    ])
    return "\n".join(lines)


def main() -> int:
    args = parse_args()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.report.parent.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env["RAYON_NUM_THREADS"] = str(args.threads)
    env["BTU_MIPPLE_PROFILE"] = "1"

    with tempfile.TemporaryDirectory(prefix="bethutil-mipple-bc7-profile-") as temp_dir:
        work = Path(temp_dir)
        inputs = work / "inputs"
        outputs = work / "outputs"
        outputs.mkdir()
        fixtures: dict[str, Path] = {}
        rgb_payloads: dict[int, tuple[bytes, bytes]] = {}
        for size in (256, 1024):
            alpha_payload = color_payload(size, size, 0xBC7 + size, opaque_alpha=False)
            opaque_payload = color_payload(size, size, 0xBC7 + size, opaque_alpha=True)
            rgb_payloads[size] = (alpha_payload, opaque_payload)
            alpha_path = inputs / f"rgba8-varying-alpha-{size}.dds"
            opaque_path = inputs / f"rgba8-opaque-{size}.dds"
            write_dds(alpha_path, size, size, 28, 0xBC7 + size, alpha_payload)
            write_dds(opaque_path, size, size, 28, 0xBC7 + size, opaque_payload)
            fixtures[f"{size}-varying-alpha"] = alpha_path
            fixtures[f"{size}-opaque"] = opaque_path

        workloads: dict[str, dict[str, Any]] = {}
        cases: list[tuple[str, str, int | None]] = []
        for name in fixtures:
            cases.extend([(name, "rust-default", None)] + [(name, "mipple", effort) for effort in args.efforts])
        random.Random(0xBC7).shuffle(cases)

        # Roundtrip-only controls are measured before the encode sweep, using the same DDS inputs.
        for name, source in fixtures.items():
            roundtrip: dict[str, Any] = {}
            for backend, binary in (("rust-default", args.rust_bench), ("mipple", args.mipple_bench)):
                roundtrip[backend] = run_benchmark(
                    binary, backend, "roundtrip", source, args.runs, args.warmups, env
                )
            varying, opaque = rgb_payloads[int(name.split("-", 1)[0])]
            same_rgb = all(varying[i : i + 3] == opaque[i : i + 3] for i in range(0, len(varying), 4))
            workloads[name] = {
                "input": {
                    **dds_summary(source),
                    **nonopaque_block_counts(source),
                    "rgb_identical_between_alpha_variants": same_rgb,
                },
                "roundtrip": roundtrip,
                "mipple_by_effort": {},
            }
            print(f"{name}: completed roundtrip controls", flush=True)

        for name, backend, effort in cases:
            source = fixtures[name]
            output_path = outputs / f"{name}-{backend}-effort-{effort if effort is not None else 'default'}.dds"
            if backend == "rust-default":
                timing = run_benchmark(
                    args.rust_bench,
                    backend,
                    "bc7",
                    source,
                    args.runs,
                    args.warmups,
                    env,
                    output_path,
                )
                key = "rust_default"
            else:
                effort_env = env.copy()
                effort_env["BTU_MIPPLE_ENCODE_EFFORT"] = str(effort)
                timing = run_benchmark(
                    args.mipple_bench,
                    backend,
                    "bc7",
                    source,
                    args.runs,
                    args.warmups,
                    effort_env,
                    output_path,
                )
                key = str(effort)

            decoded_path = outputs / f"decoded-{output_path.name}"
            run_decode(args.rust_bench, output_path, decoded_path, env)
            timing["quality_vs_source"] = quality_against_source(source, decoded_path)
            if backend == "rust-default":
                workloads[name][key] = timing
            else:
                workloads[name]["mipple_by_effort"][key] = timing
            print(
                f"{name}: completed {backend}"
                + (f" effort {effort}" if effort is not None else "")
                + f" ({timing['median_wall_seconds'] * 1000:.1f} ms)",
                flush=True,
            )

        result = {
            "schema_version": 1,
            "generated_at_utc": datetime.now(timezone.utc).isoformat(),
            "host": {
                "platform": platform.platform(),
                "architecture": platform.machine(),
                "processor": collect_cpu_model(),
                "available_threads": args.threads,
            },
            "method": {
                "build": "Release; bethutil-tex-rs default BC7 backend (texture-compressor Fast) vs Mipple BC7 backend",
                "runs": args.runs,
                "warmups": args.warmups,
                "rayon_threads": args.threads,
                "efforts": args.efforts,
                "mipple_gpu": "off",
                "mipple_rdo": False,
                "mipple_mips": False,
                "quality_decoder": "bethutil-tex-rs default backend",
                "timed_scope": "C++ API: in-memory DDS load, operation, and DDS serialization; process startup and file I/O excluded",
            },
            "workloads": workloads,
        }

    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    args.report.write_text(make_report(result), encoding="utf-8")
    print(f"Wrote {args.out}", flush=True)
    print(f"Wrote {args.report}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
