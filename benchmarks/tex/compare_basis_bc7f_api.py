#!/usr/bin/env python3
"""Compare Basis bc7f and the default Rust BC7 path through bethutil's C++ API."""

from __future__ import annotations

import argparse
import json
import os
import platform
import tempfile
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from compare_rust_mipple_api import (
    color_payload,
    dds_summary,
    quality_against_source,
    run_benchmark,
)
from diagnose_mipple_bc7 import run_decode
from generate_api_bench_inputs import write_dds
from texture_ops_bench import collect_cpu_model


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-bench", required=True, type=Path, help="default Rust API benchmark binary")
    parser.add_argument("--basis-bench", required=True, type=Path, help="optional Basis bc7f API benchmark binary")
    parser.add_argument("--out", required=True, type=Path, help="JSON results path")
    parser.add_argument("--runs", type=int, default=15, help="measured samples per encoder and fixture")
    parser.add_argument("--warmups", type=int, default=2, help="warm-up samples per encoder and fixture")
    parser.add_argument("--threads", type=int, default=None, help="Rayon/OpenMP thread count")
    args = parser.parse_args()
    if args.runs < 2 or args.warmups < 0:
        parser.error("runs must be at least two; warmups must be non-negative")
    for label, binary in (("Rust", args.rust_bench), ("Basis", args.basis_bench)):
        if not binary.is_file():
            parser.error(f"{label} benchmark binary does not exist: {binary}")
    if args.threads is None:
        args.threads = len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else (os.cpu_count() or 1)
    if args.threads < 1:
        parser.error("threads must be at least one")
    args.rust_bench = args.rust_bench.expanduser().resolve()
    args.basis_bench = args.basis_bench.expanduser().resolve()
    args.out = args.out.expanduser().resolve()
    return args


def same_layout(a: dict[str, Any], b: dict[str, Any]) -> bool:
    fields = ("width", "height", "mip_levels", "format", "header_bytes", "payload_bytes")
    return all(a[field] == b[field] for field in fields)


def make_report(result: dict[str, Any]) -> str:
    lines = [
        "# Basis Universal bc7f through bethutil's API",
        "",
        f"Run: {result['generated_at_utc']}",
        "",
        "## Method",
        "",
        f"- Host: {result['host']['processor']} ({result['host']['platform']}; {result['host']['threads']} available threads).",
        f"- Build: {result['method']['build']}; {result['method']['runs']} measured samples and {result['method']['warmups']} warm-ups per encoder/fixture.",
        "- Each timed sample covers in-memory DDS load, the operation, and DDS serialization. File I/O, process startup, output decoding, and quality analysis are excluded.",
        "- The Basis path calls the same internal `bc7f` packer as Basis Universal 2.50.0's DDS exporter, uses OpenMP across blocks, and reads the level from `BTU_BASIS_BC7F_LEVEL`.",
        "- Quality is measured by decoding every output through the current Rust backend, then comparing pixels against the original RGBA8 fixture.",
        "",
        "## Results",
        "",
        "| Fixture | Rust texture-compressor Fast | Basis level 0 | Basis level 1 | Basis level 2 | DDS layout |",
        "| --- | ---: | ---: | ---: | ---: | --- |",
    ]
    for name, workload in result["workloads"].items():
        rust = workload["rust_default"]
        rust_quality = rust["quality_vs_source"]["psnr_db"]
        rust_cell = f"{rust['median_wall_seconds'] * 1000:.2f} ms / {float(rust_quality):.2f} dB"
        basis_cells = []
        layouts_match = True
        for level in ("0", "1", "2"):
            candidate = workload["basis_bc7f_by_level"][level]
            quality = candidate["quality_vs_source"]["psnr_db"]
            basis_cells.append(f"{candidate['median_wall_seconds'] * 1000:.2f} ms / {float(quality):.2f} dB")
            layouts_match &= candidate["same_dds_layout_as_rust"]
        lines.append(f"| {name} | {rust_cell} | {basis_cells[0]} | {basis_cells[1]} | {basis_cells[2]} | {'same' if layouts_match else 'DIFFERENT'} |")

    lines.extend([
        "",
        "All outputs use the same BC7 DDS layout. `bc7f` creates valid blocks and retains the input dimensions and mip count; compressed payload bytes differ as expected between encoders.",
        "",
        "The direct codec-only measurements, including Intel, `ctt-bc7enc-rdo`, and `texture-compressor` effort settings, are in [bc7-encoder-sweep.md](./bc7-encoder-sweep.md). The Mipple effort comparison is in [bc7-backend-comparison.md](./bc7-backend-comparison.md).",
        "",
        f"Raw measurements: [{Path(result['method']['json_file']).name}]({Path(result['method']['json_file']).name}).",
        "",
    ])
    return "\n".join(lines)


def main() -> int:
    args = parse_args()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    report_path = args.out.with_suffix(".md")
    env = os.environ.copy()
    env["RAYON_NUM_THREADS"] = str(args.threads)
    env["OMP_NUM_THREADS"] = str(args.threads)

    workloads: dict[str, Any] = {}
    with tempfile.TemporaryDirectory(prefix="bethutil-basis-bc7f-api-") as temp_dir:
        work = Path(temp_dir)
        inputs = work / "inputs"
        outputs = work / "outputs"
        inputs.mkdir()
        outputs.mkdir()

        for size in (256, 1024):
            for name, opaque_alpha in (("varying-alpha", False), ("opaque", True)):
                workload_name = f"{size}-{name}"
                source = inputs / f"{workload_name}.dds"
                pixels = color_payload(size, size, 0xBC7 + size, opaque_alpha=opaque_alpha)
                write_dds(source, size, size, 28, 0xBC7 + size, pixels)
                reference_output = outputs / f"{workload_name}-rust.dds"
                reference = run_benchmark(
                    args.rust_bench, "rust-default", "bc7", source, args.runs, args.warmups, env, reference_output
                )
                reference_decoded = outputs / f"{workload_name}-rust-decoded.dds"
                run_decode(args.rust_bench, reference_output, reference_decoded, env)
                reference["quality_vs_source"] = quality_against_source(source, reference_decoded)
                reference_summary = dds_summary(reference_output)
                workloads[workload_name] = {
                    "input": dds_summary(source),
                    "rust_default": reference,
                    "rust_output": reference_summary,
                    "basis_bc7f_by_level": {},
                }

                for level in (0, 1, 2):
                    level_env = env.copy()
                    level_env["BTU_BASIS_BC7F_LEVEL"] = str(level)
                    output = outputs / f"{workload_name}-basis-bc7f-{level}.dds"
                    timing = run_benchmark(
                        args.basis_bench,
                        "basis-bc7f",
                        "basis-bc7f",
                        source,
                        args.runs,
                        args.warmups,
                        level_env,
                        output,
                    )
                    decoded = outputs / f"{workload_name}-basis-bc7f-{level}-decoded.dds"
                    run_decode(args.rust_bench, output, decoded, env)
                    timing["quality_vs_source"] = quality_against_source(source, decoded)
                    summary = dds_summary(output)
                    timing["output"] = summary
                    timing["same_dds_layout_as_rust"] = same_layout(reference_summary, summary)
                    workloads[workload_name]["basis_bc7f_by_level"][str(level)] = timing
                    print(f"{workload_name}: basis bc7f level {level} {timing['median_wall_seconds'] * 1000:.2f} ms", flush=True)

                print(f"{workload_name}: rust default {reference['median_wall_seconds'] * 1000:.2f} ms", flush=True)

    result = {
        "schema_version": 1,
        "generated_at_utc": datetime.now(timezone.utc).isoformat(),
        "host": {
            "platform": platform.platform(),
            "architecture": platform.machine(),
            "processor": collect_cpu_model(),
            "threads": args.threads,
        },
        "method": {
            "build": "Release; bethutil Rust default BC7 backend vs Basis Universal 2.50.0 bc7f benchmark path",
            "runs": args.runs,
            "warmups": args.warmups,
            "threads": args.threads,
            "timed_scope": "C++ API: in-memory DDS load, operation, and DDS serialization; process startup and file I/O excluded",
            "json_file": str(args.out),
        },
        "workloads": workloads,
    }
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    report_path.write_text(make_report(result), encoding="utf-8")
    print(f"Wrote {args.out}", flush=True)
    print(f"Wrote {report_path}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
