#!/usr/bin/env python3
"""Benchmark the SSE optimize pipeline against DirectXTex GPU BC7 via Wine."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import platform
import re
import shutil
import statistics
import subprocess
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from compare_rust_mipple_api import color_payload
from generate_api_bench_inputs import write_dds
from texture_ops_bench import collect_cpu_model, dds_info, parse_internal_seconds


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-bench", required=True, type=Path)
    parser.add_argument("--api-bench", required=True, type=Path)
    parser.add_argument("--texconv", required=True, type=Path)
    parser.add_argument("--wine", default=shutil.which("wine"))
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--input-dir", type=Path, help="reuse pre-generated 4096² fixtures instead of regenerating them")
    parser.add_argument("--resize-width", type=int, default=2048)
    parser.add_argument("--resize-height", type=int, default=2048)
    parser.add_argument("--runs", type=int, default=35)
    parser.add_argument("--warmups", type=int, default=3)
    parser.add_argument("--directx-single-runs", type=int, default=5)
    parser.add_argument("--directx-single-warmups", type=int, default=1)
    parser.add_argument("--directx-batch-runs", type=int, default=3)
    parser.add_argument("--batch-files", type=int, default=8)
    parser.add_argument("--threads", type=int, default=None)
    args = parser.parse_args()
    for label, path in (
        ("Rust optimize benchmark", args.rust_bench),
        ("Rust API benchmark", args.api_bench),
        ("texconv", args.texconv),
    ):
        if not path.is_file():
            parser.error(f"{label} does not exist: {path}")
    if os.name != "nt" and args.texconv.suffix.lower() == ".exe" and not args.wine:
        parser.error("Wine is required to run texconv.exe on this host")
    if args.runs < 1 or args.warmups < 0 or args.directx_single_runs < 1:
        parser.error("runs must be positive and warmups must be non-negative")
    if args.directx_single_warmups < 0 or args.directx_batch_runs < 1 or args.batch_files < 2:
        parser.error("DirectXTex batch runs must be positive and batch-files must be at least two")
    if not (1 <= args.resize_width < 4096 and 1 <= args.resize_height < 4096):
        parser.error("resize dimensions must be positive and smaller than the 4096x4096 inputs")
    if args.resize_width != args.resize_height:
        parser.error("the square fixture currently requires a square resize target")
    if args.threads is None:
        args.threads = len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else (os.cpu_count() or 1)
    if args.threads < 1:
        parser.error("threads must be positive")
    return args


def compare_bytes(a: bytes, b: bytes) -> dict[str, Any]:
    if len(a) != len(b):
        raise RuntimeError(f"cannot compare byte arrays of lengths {len(a)} and {len(b)}")
    if a == b:
        return {"exact": True, "sample_count": len(a), "max_abs_error": 0, "rmse": 0.0, "psnr_db": "inf"}

    try:
        import numpy as np
    except ImportError:
        # Keep the script usable without NumPy; this fallback is slower on 4K images.
        sse = 0
        max_error = 0
        for x, y in zip(a, b):
            delta = abs(x - y)
            sse += delta * delta
            max_error = max(max_error, delta)
    else:
        sse = 0
        max_error = 0
        chunk_bytes = 4 * 1024 * 1024
        for offset in range(0, len(a), chunk_bytes):
            end = min(offset + chunk_bytes, len(a))
            left = np.frombuffer(a, dtype=np.uint8, count=end - offset, offset=offset).astype(np.int16)
            right = np.frombuffer(b, dtype=np.uint8, count=end - offset, offset=offset).astype(np.int16)
            difference = left - right
            max_error = max(max_error, int(difference.max()), int(-difference.min()))
            sse += int(np.square(difference, dtype=np.int32).sum(dtype=np.uint64))

    rmse = math.sqrt(sse / len(a))
    return {
        "exact": False,
        "sample_count": len(a),
        "max_abs_error": max_error,
        "rmse": rmse,
        "psnr_db": 20 * math.log10(255 / rmse) if rmse else "inf",
    }


def dds_summary(path: Path) -> dict[str, Any]:
    info = dds_info(path)
    return {
        "width": info["width"],
        "height": info["height"],
        "mip_levels": info["mip_count"],
        "format": info["format"],
        "file_bytes": info["file_bytes"],
        "sha256": info["sha256"],
    }


def run_json(command: list[str], env: dict[str, str]) -> dict[str, Any]:
    process = subprocess.run(command, env=env, check=True, capture_output=True, text=True)
    try:
        return json.loads(process.stdout.strip().splitlines()[-1])
    except (IndexError, json.JSONDecodeError) as error:
        raise RuntimeError(f"benchmark returned invalid JSON:\n{process.stdout}\n{process.stderr}") from error


def run_optimize_bench(
    binary: Path,
    source: Path,
    output: Path,
    runs: int,
    warmups: int,
    resize_width: int,
    resize_height: int,
    env: dict[str, str],
) -> dict[str, Any]:
    output.parent.mkdir(parents=True, exist_ok=True)
    result = run_json(
        [str(binary), str(source), str(output), str(runs), str(warmups), str(resize_width), str(resize_height)],
        env,
    )
    if result.get("backend") != "rust-fast":
        raise RuntimeError(f"expected Rust Fast backend, got {result.get('backend')!r}")
    steps = result.get("optimization_steps", {})
    expected_resize = {"width": resize_width, "height": resize_height}
    operations = result.get("effective_operations", {})
    if (
        steps.get("best_format") != 98
        or steps.get("resize") != expected_resize
        or not steps.get("mipmaps")
        or operations != {"decompression": True, "resize": True, "mipmaps": True, "compression": True}
    ):
        raise RuntimeError(f"unexpected optimize steps for SSE settings: {steps}")
    if not output.is_file():
        raise RuntimeError(f"optimize benchmark did not write output: {output}")
    return result


def texconv_command(
    texconv: Path,
    wine: str | None,
    inputs: list[Path],
    output_dir: Path,
    quick: bool,
    resize_width: int,
    resize_height: int,
) -> list[str]:
    command = [
        str(texconv),
        "-nologo",
        "-y",
        "-gpu",
        "0",
        "-w",
        str(resize_width),
        "-h",
        str(resize_height),
        "-m",
        "0",
        "-f",
        "BC7_UNORM",
    ]
    if quick:
        command.extend(["-bc", "q"])
    command.extend(["--timing", "-o", str(output_dir), "--", *(str(path) for path in inputs)])
    if os.name != "nt" and texconv.suffix.lower() == ".exe":
        assert wine is not None
        command.insert(0, wine)
    return command


def run_texconv(
    texconv: Path,
    wine: str | None,
    inputs: list[Path],
    output_dir: Path,
    quick: bool,
    resize_width: int,
    resize_height: int,
    env: dict[str, str],
) -> tuple[dict[str, Any], list[Path]]:
    output_dir.mkdir(parents=True, exist_ok=True)
    command = texconv_command(texconv, wine, inputs, output_dir, quick, resize_width, resize_height)
    started = time.perf_counter()
    process = subprocess.run(command, env=env, capture_output=True, text=True)
    wall_seconds = time.perf_counter() - started
    output = process.stdout + "\n" + process.stderr
    if process.returncode != 0:
        raise RuntimeError(f"texconv failed ({process.returncode}): {' '.join(command)}\n{output[-3000:]}")

    reported_seconds = parse_internal_seconds(output)
    if reported_seconds is None:
        raise RuntimeError(f"texconv did not report --timing output:\n{output[-3000:]}")
    gpu_lines = [line.strip() for line in output.splitlines() if "Using DirectCompute" in line]
    if not gpu_lines:
        raise RuntimeError(f"texconv did not confirm DirectCompute GPU use:\n{output[-3000:]}")

    output_paths = [output_dir / f"{path.stem}.dds" for path in inputs]
    for path in output_paths:
        if not path.is_file():
            raise RuntimeError(f"texconv did not produce expected output: {path}")
    return {
        "processing_seconds": reported_seconds,
        "process_wall_seconds_including_wine_startup": wall_seconds,
        "directcompute_confirmation": gpu_lines[-1],
        "output_file_bytes": [path.stat().st_size for path in output_paths],
    }, output_paths


def summarize(samples: list[dict[str, Any]], files_per_process: int) -> dict[str, Any]:
    processing = [float(sample["processing_seconds"]) for sample in samples]
    process_wall = [float(sample["process_wall_seconds_including_wine_startup"]) for sample in samples]
    return {
        "runs": len(samples),
        "files_per_process": files_per_process,
        "median_processing_seconds_per_process": statistics.median(processing),
        "median_processing_seconds_per_file": statistics.median(processing) / files_per_process,
        "median_process_wall_seconds_including_wine_startup": statistics.median(process_wall),
        "processing_samples_seconds_per_process": processing,
        "processing_samples_seconds_per_file": [x / files_per_process for x in processing],
        "process_wall_samples_seconds_including_wine_startup": process_wall,
        "directcompute_confirmations": [sample["directcompute_confirmation"] for sample in samples],
    }


def run_directx_mode(
    name: str,
    source: Path,
    batch_inputs: list[Path],
    mode: str,
    work: Path,
    args: argparse.Namespace,
    env: dict[str, str],
) -> tuple[dict[str, Any], Path]:
    quick = mode == "quick"
    single_samples: list[dict[str, Any]] = []
    batch_samples: list[dict[str, Any]] = []
    last_output: Path | None = None

    for index in range(args.directx_single_warmups + args.directx_single_runs):
        timing, outputs = run_texconv(
            args.texconv,
            args.wine,
            [source],
            work / name / f"directx-{mode}-single-{index}",
            quick,
            args.resize_width,
            args.resize_height,
            env,
        )
        last_output = outputs[0]
        if index >= args.directx_single_warmups:
            single_samples.append(timing)

    for index in range(args.directx_batch_runs):
        timing, _outputs = run_texconv(
            args.texconv,
            args.wine,
            batch_inputs,
            work / name / f"directx-{mode}-batch-{index}",
            quick,
            args.resize_width,
            args.resize_height,
            env,
        )
        batch_samples.append(timing)

    assert last_output is not None
    return {
        "settings": f"texconv -gpu 0 -w {args.resize_width} -h {args.resize_height} -m 0 -f BC7_UNORM"
        + (" -bc q" if quick else " default search"),
        "single_file": summarize(single_samples, 1),
        "batch": summarize(batch_samples, len(batch_inputs)),
    }, last_output


def decode_dds(api_bench: Path, source: Path, output: Path, env: dict[str, str]) -> dict[str, Any]:
    output.parent.mkdir(parents=True, exist_ok=True)
    result = run_json([str(api_bench), "decompress", str(source), "1", "0", str(output)], env)
    if not output.is_file():
        raise RuntimeError(f"Rust decoder did not write output: {output}")
    return result


def decoded_comparison(decoded: dict[str, Path]) -> dict[str, Any]:
    outputs = {name: dds_info(path, read_levels=True) for name, path in decoded.items()}
    rust = outputs["rust"]
    expected_shape = (rust["width"], rust["height"])
    expected_mips = max(expected_shape).bit_length()
    for name, info in outputs.items():
        if (
            (info["width"], info["height"]) != expected_shape
            or info["format"] != "rgba8"
            or info["mip_count"] != expected_mips
        ):
            raise RuntimeError(f"unexpected decoded texture layout for {name}: {info}")
    if rust["mip_count"] != expected_mips:
        raise RuntimeError(f"expected a {expected_mips}-level output mip chain, got {rust['mip_count']}")

    result: dict[str, Any] = {"rust_vs_directxtex_decoded_per_mip": {}}
    for name, info in outputs.items():
        if name == "rust":
            continue
        if info["mip_count"] != rust["mip_count"]:
            raise RuntimeError(f"mip count mismatch for {name}: {info['mip_count']} vs {rust['mip_count']}")
        result["rust_vs_directxtex_decoded_per_mip"][name] = [
            {
                "mip": mip,
                "width": rust["level_info"][mip]["width"],
                "height": rust["level_info"][mip]["height"],
                **compare_bytes(rust["levels"][mip], info["levels"][mip]),
            }
            for mip in range(rust["mip_count"])
        ]
    result["decoded_layout"] = {
        name: {
            "width": info["width"],
            "height": info["height"],
            "mip_levels": info["mip_count"],
            "format": info["format"],
        }
        for name, info in outputs.items()
    }
    return result


def speedup(directx_seconds: float, rust_seconds: float) -> float:
    return directx_seconds / rust_seconds


def format_psnr(value: float | str) -> str:
    return "∞" if value == "inf" else f"{float(value):.2f}"


def write_markdown(path: Path, data: dict[str, Any]) -> None:
    results = data["results"]
    single_warmups = data["method"]["runs"]["directx_single_warmups"]
    batch_files = data["method"]["runs"]["batch_files"]
    resize_target = data["method"]["resize_target"]
    warmup_word = "warmup" if single_warmups == 1 else "warmups"
    lines = [
        "# Full `optimize()` pipeline: Rust vs DirectXTex GPU",
        "",
        "## Results",
        "",
        f"Each Rust measurement loads a one-mip 4096² BC7 DDS, calls `compute_optimization_steps()` and `optimize()` with `Game::SSE` plus a {resize_target['width']}×{resize_target['height']} resize target, then saves the result. It therefore decompresses BC7, resizes, generates the full mip chain, and recompresses to BC7. DirectXTex uses the same BC7 input with `texconv -gpu 0 -w {resize_target['width']} -h {resize_target['height']} -m 0 -f BC7_UNORM`; `-bc q` is the quick-search variant. The table uses `texconv`'s internal `Processing time`, so Wine startup is excluded. Batch timings divide one process's aggregate time across {batch_files} unique input files; this also amortizes D3D11 setup.",
        "",
        f"| Workload | Rust `optimize()` (ms) | DXTex default single (ms) | DXTex default batch {batch_files} (ms/file) | DXTex quick single (ms) | DXTex quick batch {batch_files} (ms/file) | Rust speedup vs default batch / quick batch |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for name, result in results.items():
        rust_ms = result["rust"]["benchmark"]["median_wall_seconds"] * 1000
        default = result["directxtex_gpu"]["default"]
        quick = result["directxtex_gpu"]["quick"]
        default_single = default["single_file"]["median_processing_seconds_per_file"] * 1000
        default_batch = default["batch"]["median_processing_seconds_per_file"] * 1000
        quick_single = quick["single_file"]["median_processing_seconds_per_file"] * 1000
        quick_batch = quick["batch"]["median_processing_seconds_per_file"] * 1000
        lines.append(
            f"| {name.replace('-', ' ')}: 4096² → {result['rust']['output']['width']}×{result['rust']['output']['height']} BC7 | {rust_ms:.1f} | {default_single:.1f} | {default_batch:.1f} | "
            f"{quick_single:.1f} | {quick_batch:.1f} | "
            f"{speedup(default_batch / 1000, rust_ms / 1000):.2f}× / {speedup(quick_batch / 1000, rust_ms / 1000):.2f}× |"
        )

    lines.extend(
        [
            "",
            "## Output agreement and layout",
            "",
            "| Input | DXTex default vs Rust, base-mip PSNR | DXTex quick vs Rust, base-mip PSNR | Output layout |",
            "| --- | ---: | ---: | --- |",
        ]
    )
    for name, result in results.items():
        quality = result["decoded_quality"]["rust_vs_directxtex_decoded_per_mip"]
        default_psnr = format_psnr(quality["directx-default"][0]["psnr_db"])
        quick_psnr = format_psnr(quality["directx-quick"][0]["psnr_db"])
        layout = result["rust"]["output"]
        lines.append(
            f"| {name.replace('-', ' ')} | {default_psnr} dB | {quick_psnr} dB | "
            f"{layout['width']}×{layout['height']}, {layout['mip_levels']} mips, {layout['format']} |"
        )

    lines.extend(
        [
            "",
            "Every BC7 output is decoded to RGBA8 with the same Rust decoder. The table's PSNR measures top-mip agreement between DirectXTex and Rust outputs; RMSE/PSNR for every mip is in the JSON. These full-pipeline comparisons include resize, mip-generation, and BC7 encoding differences, so they are not encoder-only scores or measures against an independent reference image.",
            "",
            "## Method",
            "",
            f"- Rust calls the actual `compute_optimization_steps()` and `optimize()` path using SSE settings with resize target {resize_target['width']}×{resize_target['height']}: decode BC7, resize, regenerate all mips, and encode BC7. Input load and output save are inside measured wall time; benchmark process startup is outside it. The encoder is `texture-compressor` `Effort::Fast`, with Rayon capped at the host's available logical CPUs.",
            "- The C++ benchmark was built with CMake Release (`-O3 -DNDEBUG`) and the Rust library with Cargo `--release`; sanitizer and coverage instrumentation were disabled. This workspace also needed warning-only suppressions for unrelated BSA/NIF `-Werror` diagnostics.",
            f"- Sample counts: Rust {data['method']['runs']['rust']} measured runs with {data['method']['runs']['rust_warmups']} warmups; DirectXTex {data['method']['runs']['directx_single']} single-file runs after {single_warmups} {warmup_word}, plus {data['method']['runs']['directx_batch']} batch runs of {data['method']['runs']['batch_files']} files.",
            f"- DirectXTex runs Microsoft's `texconv.exe` under Wine with DXVK. The script requires a `Using DirectCompute ...` line on every measured call and records the reported adapter. Single-file numbers are per invocation; batch numbers process {batch_files} byte-identical copies in one process. External process wall times are preserved in JSON but include Wine startup and are not used in the table.",
            "- This checkout's `optimize()` implementation is C++ orchestration over the Rust texture backend. The DirectXTex GPU figures therefore come from the equivalent `texconv` command line, not a DirectXTex implementation inside this checkout.",
            "- Fixtures are deterministic 4096² synthetic gradient/grain inputs with varying-alpha and opaque variants. They are encoded to a single-mip BC7 DDS once before timing; the same compressed bytes feed Rust and DirectXTex. They are useful for repeatable comparison but are not production textures.",
            "",
            f"Host: {data['host']['cpu']}; {data['host']['logical_cpus']} logical CPUs; {data['host']['gpu_adapter']}; Wine {data['host']['wine_version'].removeprefix('wine-')}.",
            "",
            "Raw samples, phases, hashes, output layouts, DirectCompute confirmations and per-mip comparisons are in the adjacent JSON file.",
        ]
    )
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def main() -> int:
    args = parse_args()
    args.rust_bench = args.rust_bench.expanduser().resolve()
    args.api_bench = args.api_bench.expanduser().resolve()
    args.texconv = args.texconv.expanduser().resolve()
    args.out = args.out.expanduser().resolve()
    if args.input_dir is not None:
        args.input_dir = args.input_dir.expanduser().resolve()
    args.out.parent.mkdir(parents=True, exist_ok=True)

    env = os.environ.copy()
    env["RAYON_NUM_THREADS"] = str(args.threads)
    if os.name != "nt" and args.texconv.suffix.lower() == ".exe":
        env["WINEDEBUG"] = "-all"
        env["WINEDLLOVERRIDES"] = "d3d11,dxgi=n,b"

    wine_version = "native"
    if args.wine:
        version = subprocess.run([args.wine, "--version"], capture_output=True, text=True, check=True)
        wine_version = version.stdout.strip()

    host: dict[str, Any] = {
        "os": platform.platform(),
        "cpu": collect_cpu_model(),
        "logical_cpus": os.cpu_count(),
        "rayon_threads": args.threads,
        "wine_version": wine_version,
        "texconv_sha256": hashlib.sha256(args.texconv.read_bytes()).hexdigest(),
    }
    results: dict[str, Any] = {}

    with tempfile.TemporaryDirectory(prefix="bethutil-optimize-gpu-") as temporary:
        work = Path(temporary)
        for name, opaque in (("4096-varying-alpha", False), ("4096-opaque", True)):
            if args.input_dir is not None:
                rgba_input = args.input_dir / f"api-input-{name}.dds"
                if not rgba_input.is_file():
                    raise RuntimeError(f"missing input fixture: {rgba_input}")
            else:
                rgba_input = work / "inputs" / f"api-input-{name}.dds"
                rgba_input.parent.mkdir(parents=True, exist_ok=True)
                payload = color_payload(4096, 4096, 0x7E87, opaque_alpha=opaque)
                write_dds(rgba_input, 4096, 4096, 28, 0x7E87, payload)
                del payload

            input_path = work / name / f"{name}-bc7.dds"
            input_path.parent.mkdir(parents=True, exist_ok=True)
            fixture_encode = run_json(
                [str(args.api_bench), "bc7", str(rgba_input), "1", "0", str(input_path)], env
            )
            if fixture_encode.get("operation") != "bc7" or fixture_encode.get("backend") not in (
                "rust-default",
                "mipple",
            ):
                raise RuntimeError(f"could not prepare BC7 input fixture: {fixture_encode}")
            input_summary = dds_summary(input_path)
            if (input_summary["width"], input_summary["height"], input_summary["mip_levels"], input_summary["format"]) != (
                4096,
                4096,
                1,
                "bc7",
            ):
                raise RuntimeError(f"unexpected BC7 input fixture layout: {input_summary}")

            rust_output = work / name / "rust" / "optimized.dds"
            rust_benchmark = run_optimize_bench(
                args.rust_bench,
                input_path,
                rust_output,
                args.runs,
                args.warmups,
                args.resize_width,
                args.resize_height,
                env,
            )
            rust_output_summary = dds_summary(rust_output)
            expected_mips = max(args.resize_width, args.resize_height).bit_length()
            expected_output = (
                args.resize_width,
                args.resize_height,
                expected_mips,
                "bc7",
            )
            if (
                rust_output_summary["width"],
                rust_output_summary["height"],
                rust_output_summary["mip_levels"],
                rust_output_summary["format"],
            ) != expected_output:
                raise RuntimeError(f"unexpected Rust optimized DDS layout: {rust_output_summary}")

            batch_dir = work / name / "batch-inputs"
            batch_dir.mkdir(parents=True, exist_ok=True)
            batch_inputs = []
            for index in range(args.batch_files):
                duplicate = batch_dir / f"{name}-{index:02}.dds"
                shutil.copyfile(input_path, duplicate)
                batch_inputs.append(duplicate)

            directx: dict[str, Any] = {}
            directx_outputs: dict[str, Path] = {}
            for mode in ("default", "quick"):
                mode_result, output_path = run_directx_mode(
                    name, input_path, batch_inputs, mode, work, args, env
                )
                directx[mode] = mode_result
                directx_outputs[mode] = output_path
                mode_summary = dds_summary(output_path)
                if (
                    mode_summary["width"],
                    mode_summary["height"],
                    mode_summary["mip_levels"],
                    mode_summary["format"],
                ) != expected_output:
                    raise RuntimeError(f"unexpected DirectXTex {mode} DDS layout: {mode_summary}")
                mode_result["output"] = mode_summary

            decoded_paths = {"rust": rust_output}
            decoded_paths.update({f"directx-{mode}": path for mode, path in directx_outputs.items()})
            decoded: dict[str, Path] = {}
            for backend, source in decoded_paths.items():
                decoded_path = work / name / "decoded" / f"{backend}.dds"
                decoder_result = decode_dds(args.api_bench, source, decoded_path, env)
                decoded[backend] = decoded_path
                if decoder_result.get("backend") not in ("rust-default", "mipple"):
                    raise RuntimeError(f"unexpected decoder benchmark backend: {decoder_result}")

            results[name] = {
                "input_rgba8": dds_summary(rgba_input),
                "input": input_summary,
                "rust": {
                    "benchmark": rust_benchmark,
                    "output": rust_output_summary,
                },
                "directxtex_gpu": directx,
                "decoded_quality": decoded_comparison(decoded),
            }
            print(f"completed {name}", flush=True)

        all_confirmations = [
            line
            for result in results.values()
            for mode in result["directxtex_gpu"].values()
            for group in (mode["single_file"], mode["batch"])
            for line in group["directcompute_confirmations"]
        ]
        adapter = re.search(r'on "([^"]+)"', all_confirmations[0])
        if adapter is None:
            raise RuntimeError(f"could not parse DirectCompute adapter from {all_confirmations[0]!r}")
        host["gpu_adapter"] = adapter.group(1)
        if not all(line == all_confirmations[0] for line in all_confirmations):
            raise RuntimeError("DirectCompute adapter/mode changed during benchmark")

        data: dict[str, Any] = {
            "schema_version": 1,
            "generated_at_utc": datetime.now(timezone.utc).isoformat(),
            "host": host,
            "method": {
                "inputs": "4096x4096 RGBA8 deterministic gradient/grain fixtures, compressed once to one-mip BC7 DDS before timing; varying-alpha and opaque variants",
                "settings": f"Settings::get(Game::SSE) with resize target {args.resize_width}x{args.resize_height}: decompress BC7, resize, regenerate full mip chain, recompress to BC7_UNORM",
                "resize_target": {"width": args.resize_width, "height": args.resize_height},
                "rust_timing": "file load -> compute_optimization_steps + optimize -> file save; benchmark process startup excluded",
                "rust_backend": "texture-compressor 0.2.4 Effort::Fast; Rayon thread count recorded in host",
                "build": "CMake Release (-O3 -DNDEBUG) for C++; Cargo --release for Rust; ASan/UBSan and coverage instrumentation disabled",
                "build_note": "The existing Release build required -Wno-unused-variable and -Wno-return-type for unrelated BSA/NIF -Werror diagnostics; no BSA/NIF source was changed",
                "directxtex_commands": {
                    "default": f"texconv -gpu 0 -w {args.resize_width} -h {args.resize_height} -m 0 -f BC7_UNORM --timing",
                    "quick": f"texconv -gpu 0 -bc q -w {args.resize_width} -h {args.resize_height} -m 0 -f BC7_UNORM --timing",
                },
                "directxtex_timing": "texconv-reported Processing time; Wine process wall times are retained separately and are not used because they include Wine startup",
                "runs": {
                    "rust": args.runs,
                    "rust_warmups": args.warmups,
                    "directx_single": args.directx_single_runs,
                    "directx_single_warmups": args.directx_single_warmups,
                    "directx_batch": args.directx_batch_runs,
                    "batch_files": args.batch_files,
                },
                "quality": "Rust decoder decompresses every output BC7 mip for all backends; base-mip and per-mip PSNR/RMSE compare DirectXTex outputs to Rust outputs and measure pipeline-output agreement, not independent source-image fidelity.",
            },
            "results": results,
        }

    args.out.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    markdown_path = args.out.with_suffix(".md")
    write_markdown(markdown_path, data)
    print(f"wrote {args.out}", flush=True)
    print(f"wrote {markdown_path}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
