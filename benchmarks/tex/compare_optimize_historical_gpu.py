#!/usr/bin/env python3
"""Compare Rust optimize() with historical bethutil using DirectXTex D3D11 BC7."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import platform
import shutil
import statistics
import subprocess
import tempfile
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from compare_rust_mipple_api import color_payload
from generate_api_bench_inputs import write_dds
from texture_ops_bench import collect_cpu_model, dds_info


HISTORICAL_COMMIT = "10e9f468aae8a7e1d443d069d5ae8a4f2b6c6563"
EXPECTED_INPUTS = {
    "4096-varying-alpha": "rust-fast-4096-varying-alpha.dds",
    "4096-opaque": "rust-fast-4096-opaque.dds",
}


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-bench", required=True, type=Path)
    parser.add_argument("--historical-bench", required=True, type=Path)
    parser.add_argument("--api-bench", required=True, type=Path)
    parser.add_argument("--dxvk-dir", required=True, type=Path)
    parser.add_argument("--wine", default=shutil.which("wine"))
    parser.add_argument("--input-dir", type=Path, help="reuse exact single-mip BC7 fixtures")
    parser.add_argument("--expected-adapter", required=True)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--runs", type=int, default=35)
    parser.add_argument("--warmups", type=int, default=3)
    parser.add_argument("--threads", type=int, default=None)
    parser.add_argument("--resize-width", type=int, default=2048)
    parser.add_argument("--resize-height", type=int, default=2048)
    args = parser.parse_args()

    args.rust_bench = args.rust_bench.expanduser()
    args.historical_bench = args.historical_bench.expanduser()
    args.api_bench = args.api_bench.expanduser()
    args.dxvk_dir = args.dxvk_dir.expanduser()
    if args.input_dir is not None:
        args.input_dir = args.input_dir.expanduser()
    for label, path in (
        ("Rust optimize benchmark", args.rust_bench),
        ("historical benchmark", args.historical_bench),
        ("Rust API benchmark", args.api_bench),
    ):
        if not path.is_file():
            parser.error(f"{label} does not exist: {path}")
    if not args.wine:
        parser.error("Wine is required to run the historical Windows benchmark")
    if args.historical_bench.suffix.lower() != ".exe":
        parser.error("historical benchmark must be a Windows .exe")
    if not (args.dxvk_dir / "d3d11.dll").is_file() or not (args.dxvk_dir / "dxgi.dll").is_file():
        parser.error("DXVK directory must contain d3d11.dll and dxgi.dll")
    if args.input_dir is not None:
        args.input_dir = args.input_dir.expanduser().resolve()
    if args.runs < 1 or args.warmups < 0:
        parser.error("runs must be positive and warmups must be non-negative")
    if not (1 <= args.resize_width < 4096 and 1 <= args.resize_height < 4096):
        parser.error("resize dimensions must be positive and smaller than the 4096x4096 inputs")
    if args.resize_width != args.resize_height:
        parser.error("the current deterministic fixtures use square resize targets")
    if args.threads is None:
        args.threads = len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else (os.cpu_count() or 1)
    if args.threads < 1:
        parser.error("threads must be positive")
    return args


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def run_json(command: list[str], env: dict[str, str], cwd: Path | None = None) -> dict[str, Any]:
    process = subprocess.run(command, env=env, cwd=cwd, capture_output=True, text=True)
    if process.returncode != 0:
        raise RuntimeError(
            f"command failed ({process.returncode}): {' '.join(command)}\n"
            f"stdout:\n{process.stdout[-3000:]}\nstderr:\n{process.stderr[-3000:]}"
        )
    try:
        return json.loads(process.stdout.strip().splitlines()[-1])
    except (IndexError, json.JSONDecodeError) as error:
        raise RuntimeError(
            f"command did not return JSON: {' '.join(command)}\n"
            f"stdout:\n{process.stdout[-3000:]}\nstderr:\n{process.stderr[-3000:]}"
        ) from error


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


def validate_layout(info: dict[str, Any], width: int, height: int, mips: int, format_name: str) -> None:
    actual = (info["width"], info["height"], info["mip_levels"], info["format"])
    expected = (width, height, mips, format_name)
    if actual != expected:
        raise RuntimeError(f"unexpected DDS layout: expected {expected}, got {actual}")


def prepare_inputs(
    args: argparse.Namespace, api_bench: Path, work: Path, env: dict[str, str]
) -> dict[str, Path]:
    inputs: dict[str, Path] = {}
    for name, fixture_name in EXPECTED_INPUTS.items():
        if args.input_dir is not None:
            path = args.input_dir / fixture_name
            if not path.is_file():
                raise RuntimeError(f"missing input fixture: {path}")
        else:
            opaque = name == "4096-opaque"
            rgba = work / f"{name}-rgba.dds"
            path = work / fixture_name
            payload = color_payload(4096, 4096, 0x7E87, opaque_alpha=opaque)
            write_dds(rgba, 4096, 4096, 28, 0x7E87, payload)
            del payload
            result = run_json([str(api_bench), "bc7", str(rgba), "1", "0", str(path)], env)
            if result.get("operation") != "bc7" or result.get("backend") != "rust-default":
                raise RuntimeError(f"could not prepare Rust BC7 input: {result}")
        summary = dds_summary(path)
        validate_layout(summary, 4096, 4096, 1, "bc7")
        inputs[name] = path
    return inputs


def prepare_historical_program(binary: Path, dxvk_dir: Path, work: Path) -> Path:
    run_dir = work / "historical-program"
    run_dir.mkdir()
    run_binary = run_dir / binary.name
    shutil.copy2(binary, run_binary)
    for dll in binary.parent.glob("*.dll"):
        if dll.name.casefold() in {"d3d11.dll", "dxgi.dll"}:
            continue
        shutil.copy2(dll, run_dir / dll.name)
    for name in ("d3d11.dll", "dxgi.dll"):
        shutil.copy2(dxvk_dir / name, run_dir / name)
    return run_binary


def run_rust(
    binary: Path,
    source: Path,
    output: Path,
    runs: int,
    warmups: int,
    width: int,
    height: int,
    env: dict[str, str],
) -> dict[str, Any]:
    result = run_json(
        [str(binary), str(source), str(output), str(runs), str(warmups), str(width), str(height)],
        env,
    )
    if result.get("backend") != "rust-fast":
        raise RuntimeError(f"expected rust-fast backend, got {result.get('backend')!r}")
    operations = result.get("effective_operations", {})
    if operations != {"decompression": True, "resize": True, "mipmaps": True, "compression": True}:
        raise RuntimeError(f"Rust did not perform the full optimize pipeline: {operations}")
    steps = result.get("optimization_steps", {})
    if (
        steps.get("best_format") != 98
        or steps.get("resize") != {"width": width, "height": height}
        or not steps.get("mipmaps")
    ):
        raise RuntimeError(f"unexpected Rust optimization steps: {steps}")
    return result


def run_historical(
    wine: str,
    binary: Path,
    source: Path,
    output: Path,
    runs: int,
    warmups: int,
    width: int,
    height: int,
    expected_adapter: str,
    env: dict[str, str],
) -> dict[str, Any]:
    result = run_json(
        [wine, str(binary), str(source), str(output), str(runs), str(warmups), str(width), str(height)],
        env,
        cwd=binary.parent,
    )
    if result.get("backend") != "historical-cpp":
        raise RuntimeError(f"expected historical C++ backend, got {result.get('backend')!r}")
    if result.get("compression_backend") != "DirectXTex D3D11 GPU":
        raise RuntimeError(f"historical run did not report DirectXTex D3D11 GPU: {result}")
    adapters = result.get("adapter_names", [])
    if not adapters or result.get("adapter_count") != len(adapters) or adapters[0] != expected_adapter:
        raise RuntimeError(f"unexpected Direct3D adapter list: {adapters}")
    operations = result.get("effective_operations", {})
    if operations != {"decompression": True, "resize": True, "mipmaps": True, "compression": True}:
        raise RuntimeError(f"historical bethutil did not perform the full optimize pipeline: {operations}")
    steps = result.get("optimization_steps", {})
    if (
        steps.get("best_format") != 98
        or steps.get("resize") != {"width": width, "height": height}
        or not steps.get("mipmaps")
    ):
        raise RuntimeError(f"unexpected historical optimization steps: {steps}")
    return result


def compare_bytes(left: bytes, right: bytes) -> dict[str, Any]:
    if len(left) != len(right):
        raise RuntimeError(f"cannot compare buffers of different sizes: {len(left)} and {len(right)}")
    if left == right:
        return {"exact": True, "sample_count": len(left), "max_abs_error": 0, "rmse": 0.0, "psnr_db": "inf"}
    try:
        import numpy as np
    except ImportError:
        squared_error = 0
        max_error = 0
        for x, y in zip(left, right):
            delta = abs(x - y)
            squared_error += delta * delta
            max_error = max(max_error, delta)
    else:
        squared_error = 0
        max_error = 0
        chunk_size = 4 * 1024 * 1024
        for offset in range(0, len(left), chunk_size):
            count = min(chunk_size, len(left) - offset)
            a = np.frombuffer(left, dtype=np.uint8, count=count, offset=offset).astype(np.int16)
            b = np.frombuffer(right, dtype=np.uint8, count=count, offset=offset).astype(np.int16)
            difference = a - b
            max_error = max(max_error, int(difference.max()), int(-difference.min()))
            squared_error += int(np.square(difference, dtype=np.int32).sum(dtype=np.uint64))
    rmse = math.sqrt(squared_error / len(left))
    return {
        "exact": False,
        "sample_count": len(left),
        "max_abs_error": max_error,
        "rmse": rmse,
        "psnr_db": 20 * math.log10(255 / rmse) if rmse else "inf",
    }


def compare_decoded_mips(
    api_bench: Path,
    rust_output: Path,
    historical_output: Path,
    work: Path,
    env: dict[str, str],
    width: int,
    height: int,
) -> dict[str, Any]:
    decoded_paths = {
        "rust": work / "decoded-rust.dds",
        "historical-directxtex-gpu": work / "decoded-historical.dds",
    }
    decoded_paths["rust"].parent.mkdir(parents=True, exist_ok=True)
    for name, source in (
        ("rust", rust_output),
        ("historical-directxtex-gpu", historical_output),
    ):
        decoded = run_json(
            [str(api_bench), "decompress", str(source), "1", "0", str(decoded_paths[name])],
            env,
        )
        if decoded.get("backend") != "rust-default" or not decoded_paths[name].is_file():
            raise RuntimeError(f"could not decode {name} output with the common Rust decoder: {decoded}")

    layouts = {
        name: dds_info(path, read_levels=True)
        for name, path in decoded_paths.items()
    }
    rust = layouts["rust"]
    expected_mips = max(width, height).bit_length()
    per_mip = []
    historical = layouts["historical-directxtex-gpu"]
    if (
        (rust["width"], rust["height"], rust["mip_count"], rust["format"])
        != (width, height, expected_mips, "rgba8")
        or (historical["width"], historical["height"], historical["mip_count"], historical["format"])
        != (rust["width"], rust["height"], rust["mip_count"], rust["format"])
    ):
        raise RuntimeError(f"decoded DDS layouts differ: {layouts}")
    for mip in range(rust["mip_count"]):
        per_mip.append(
            {
                "mip": mip,
                "width": rust["level_info"][mip]["width"],
                "height": rust["level_info"][mip]["height"],
                **compare_bytes(rust["levels"][mip], historical["levels"][mip]),
            }
        )
    return {
        "decoded_layout": {
            name: {
                "width": info["width"],
                "height": info["height"],
                "mip_levels": info["mip_count"],
                "format": info["format"],
            }
            for name, info in layouts.items()
        },
        "same_decoder": "current Rust rust-default backend",
        "rust_vs_historical_directxtex_gpu_per_mip": per_mip,
    }


def summarize_comparison(rust: dict[str, Any], historical: dict[str, Any]) -> dict[str, float]:
    rust_total = float(rust["median_wall_seconds"])
    historical_total = float(historical["median_wall_seconds"])
    rust_optimize = float(rust["median_phase_seconds"]["compute_steps_and_optimize"])
    historical_optimize = float(historical["median_phase_seconds"]["compute_steps_and_optimize"])
    return {
        "rust_speedup": historical_total / rust_total,
        "rust_wall_time_reduction_percent": 100.0 * (1.0 - rust_total / historical_total),
        "absolute_wall_time_saved_ms": 1000.0 * (historical_total - rust_total),
        "optimize_phase_speedup": historical_optimize / rust_optimize,
    }


def write_markdown(path: Path, data: dict[str, Any]) -> None:
    results = data["results"]
    first_result = next(iter(results.values()))
    output_layout = first_result["rust"]["output"]
    wine_version = data["host"]["wine_version"].removeprefix("wine-")
    lines = [
        "# Full optimize() pipeline: Rust vs historical bethutil DirectXTex GPU",
        "",
        "## End-to-end timings",
        "",
        f"Each sample loads a one-mip 4096x4096 BC7 DDS, runs compute_optimization_steps() and optimize() with SSE settings and a {output_layout['width']}x{output_layout['height']} resize, then saves a {output_layout['mip_levels']}-mip BC7 DDS. The historical column is the C++ bethutil path from the recorded git commit; DirectXTex D3D11 GPU compression is required for every successful sample.",
        "",
        "| Input | Rust total (ms) | Historical bethutil + DXTex GPU (ms) | Rust speedup | Rust wall-time reduction | Rust-vs-GPU mip0 PSNR |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for name, result in results.items():
        rust_ms = result["rust"]["benchmark"]["median_wall_seconds"] * 1000
        historical_ms = result["historical_directxtex_gpu"]["benchmark"]["median_wall_seconds"] * 1000
        comparison = result["comparison"]
        psnr = result["decoded_quality"]["rust_vs_historical_directxtex_gpu_per_mip"][0]["psnr_db"]
        psnr_text = "∞" if psnr == "inf" else f"{float(psnr):.2f} dB"
        lines.append(
            f"| {name} | {rust_ms:.2f} | {historical_ms:.2f} | "
            f"{comparison['rust_speedup']:.2f}x | {comparison['rust_wall_time_reduction_percent']:.1f}% | {psnr_text} |"
        )

    lines.extend(
        [
            "",
            "## Phase medians",
            "",
            "The optimize phase includes BC7 decompression, resize, mip generation, and BC7 compression. C++ D3D11 device initialization is shown separately and is excluded from timed samples.",
            "",
            "| Input | Backend | Load (ms) | compute steps + optimize (ms) | Save (ms) | D3D11 init (ms, excluded) |",
            "| --- | --- | ---: | ---: | ---: | ---: |",
        ]
    )
    for name, result in results.items():
        rust = result["rust"]["benchmark"]
        historical = result["historical_directxtex_gpu"]["benchmark"]
        rust_phases = rust["median_phase_seconds"]
        cpp_phases = historical["median_phase_seconds"]
        lines.append(
            f"| {name} | Rust Fast | {rust_phases['load'] * 1000:.2f} | "
            f"{rust_phases['compute_steps_and_optimize'] * 1000:.2f} | {rust_phases['save'] * 1000:.2f} | — |"
        )
        lines.append(
            f"| {name} | Historical C++ + DirectXTex GPU | {cpp_phases['load'] * 1000:.2f} | "
            f"{cpp_phases['compute_steps_and_optimize'] * 1000:.2f} | {cpp_phases['save'] * 1000:.2f} | "
            f"{historical['device_init_seconds'] * 1000:.2f} |"
        )

    lines.extend(
        [
            "",
            "## Output compatibility",
            "",
            f"Both paths produced {output_layout['width']}x{output_layout['height']} BC7 DDS files with {output_layout['mip_levels']} mips and the same {output_layout['file_bytes']:,}-byte layout. The outputs were decoded with the same Rust decoder before comparison. Top-mip PSNR is reported above; the JSON includes RMSE, maximum byte error, and PSNR for every mip. The final 1x1 mip has only four channel samples, so its score is sensitive to small absolute differences.",
            "",
            "| Input | Top mip RMSE | Max byte error | Lowest mip PSNR |",
            "| --- | ---: | ---: | ---: |",
        ]
    )
    for name, result in results.items():
        per_mip = result["decoded_quality"]["rust_vs_historical_directxtex_gpu_per_mip"]
        first = per_mip[0]
        worst = min(per_mip, key=lambda row: float("inf") if row["psnr_db"] == "inf" else float(row["psnr_db"]))
        worst_text = "∞" if worst["psnr_db"] == "inf" else f"{float(worst['psnr_db']):.2f} dB"
        lines.append(
            f"| {name} | {first['rmse']:.3f} | {first['max_abs_error']} | {worst_text} at mip {worst['mip']} |"
        )

    lines.extend(
        [
            "",
            "## Method",
            "",
            f"- Historical source revision: {data['method']['historical_source_revision']}. The temporary Release build applies the [GPU-only guard](../historical-gpu-only.patch), which fails when the D3D11 compression callback is unavailable and cannot silently use the CPU BC7 fallback.",
            f"- The historical app runs under Wine {wine_version} with app-local DXVK DLLs. DXGI reported {data['host']['gpu_adapter']}; the benchmark requires this exact adapter before accepting results.",
            "- DirectXTex GPU compression is used for BC7 encoding. Load, BC7 decode, resize, mip generation, and save are all included in the end-to-end sample.",
            f"- {data['method']['runs']['runs']} measured samples and {data['method']['runs']['warmups']} warmups per workload and backend. Process startup is outside both timers; Wine startup and D3D11 device initialization are outside the historical sample timer.",
            f"- Rust uses texture-compressor Effort::Fast with Rayon limited to {data['host']['rayon_threads']} threads. Both C++ and Rust use Release builds.",
            f"- Build note: {data['method']['build_note']}",
            "- Inputs are deterministic single-mip BC7 fixtures. Both backends read the same bytes; input SHA-256 values are in the JSON.",
            f"- Host: {data['host']['cpu']}; {data['host']['logical_cpus']} logical CPUs; Wine {wine_version}; DXVK DLL SHA-256 values are in the JSON.",
            "",
            "The raw timing samples, input/output hashes, effective operations, and all per-mip quality measurements are in the adjacent JSON file.",
        ]
    )
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def main() -> int:
    args = parse_args()
    args.rust_bench = args.rust_bench.expanduser().resolve()
    args.historical_bench = args.historical_bench.expanduser().resolve()
    args.api_bench = args.api_bench.expanduser().resolve()
    args.dxvk_dir = args.dxvk_dir.expanduser().resolve()
    args.out = args.out.expanduser().resolve()
    args.out.parent.mkdir(parents=True, exist_ok=True)

    env = os.environ.copy()
    env["RAYON_NUM_THREADS"] = str(args.threads)
    env["WINEDEBUG"] = "-all"
    env["WINEDLLOVERRIDES"] = "d3d11,dxgi=n,b"
    env["DXVK_LOG_LEVEL"] = "none"
    wine = shutil.which(args.wine) or str(Path(args.wine).expanduser().resolve())
    wine_version = subprocess.run([wine, "--version"], capture_output=True, text=True, check=True).stdout.strip()
    resize_mips = max(args.resize_width, args.resize_height).bit_length()

    host = {
        "os": platform.platform(),
        "cpu": collect_cpu_model(),
        "logical_cpus": os.cpu_count(),
        "rayon_threads": args.threads,
        "wine_version": wine_version,
        "gpu_adapter": args.expected_adapter,
        "dxvk_d3d11_sha256": sha256(args.dxvk_dir / "d3d11.dll"),
        "dxvk_dxgi_sha256": sha256(args.dxvk_dir / "dxgi.dll"),
        "rust_benchmark_sha256": sha256(args.rust_bench),
        "historical_benchmark_sha256": sha256(args.historical_bench),
    }

    results: dict[str, Any] = {}
    with tempfile.TemporaryDirectory(prefix="bethutil-historical-gpu-") as temporary:
        work = Path(temporary)
        historical_binary = prepare_historical_program(args.historical_bench, args.dxvk_dir, work)
        inputs = prepare_inputs(args, args.api_bench, work, env)

        for name, source in inputs.items():
            input_summary = dds_summary(source)
            rust_output = work / f"{name}-rust-optimized.dds"
            historical_output = work / f"{name}-historical-optimized.dds"
            rust = run_rust(
                args.rust_bench,
                source,
                rust_output,
                args.runs,
                args.warmups,
                args.resize_width,
                args.resize_height,
                env,
            )
            historical = run_historical(
                wine,
                historical_binary,
                source,
                historical_output,
                args.runs,
                args.warmups,
                args.resize_width,
                args.resize_height,
                args.expected_adapter,
                env,
            )
            expected_output = (args.resize_width, args.resize_height, resize_mips, "bc7")
            rust_output_summary = dds_summary(rust_output)
            historical_output_summary = dds_summary(historical_output)
            validate_layout(rust_output_summary, *expected_output)
            validate_layout(historical_output_summary, *expected_output)
            quality = compare_decoded_mips(
                args.api_bench,
                rust_output,
                historical_output,
                work / name,
                env,
                args.resize_width,
                args.resize_height,
            )
            results[name] = {
                "input": input_summary,
                "rust": {"benchmark": rust, "output": rust_output_summary},
                "historical_directxtex_gpu": {
                    "benchmark": historical,
                    "output": historical_output_summary,
                },
                "comparison": summarize_comparison(rust, historical),
                "decoded_quality": quality,
            }
            print(f"completed {name}", flush=True)

    data = {
        "schema_version": 1,
        "generated_at_utc": datetime.now(timezone.utc).isoformat(),
        "host": host,
        "method": {
            "historical_source_revision": HISTORICAL_COMMIT,
            "historical_compression_backend": "DirectXTex D3D11 GPU; CPU BC7 fallback disabled by a benchmark-only failure guard",
            "rust_compression_backend": "texture-compressor Effort::Fast",
            "pipeline": "file load -> compute_optimization_steps + optimize -> file save",
            "settings": (
                f"Settings::get(Game::SSE), resize to {args.resize_width}x{args.resize_height}, "
                "decompress BC7, regenerate full mip chain, recompress to BC7_UNORM"
            ),
            "output_mip_levels": resize_mips,
            "resize_target": {"width": args.resize_width, "height": args.resize_height},
            "runs": {"runs": args.runs, "warmups": args.warmups},
            "build": "CMake Release (-O3 -DNDEBUG) for historical C++; Cargo/CMake Release for Rust",
            "build_note": (
                "The MinGW benchmark build omits _GLIBCXX_PARALLEL because this toolchain has no OpenMP support. "
                "Both fixtures have add_transparent_alpha=false, so the GNU parallel transform is not exercised."
            ),
            "timing": "per-sample wall time includes load, compute_optimization_steps + optimize, and save; process startup, Wine startup, and D3D11 device initialization are excluded",
            "quality": "all outputs decoded with the same Rust decoder; byte error, RMSE, and PSNR recorded for each mip",
        },
        "results": results,
    }
    args.out.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    markdown_path = args.out.with_suffix(".md")
    write_markdown(markdown_path, data)
    print(f"wrote {args.out}")
    print(f"wrote {markdown_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
