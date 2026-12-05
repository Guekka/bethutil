#!/usr/bin/env python3
"""Compare Rust and Mipple backends through bethutil's C++ texture API."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import platform
import random
import statistics
import subprocess
import tempfile
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from generate_api_bench_inputs import write_dds
from texture_ops_bench import collect_cpu_model, compare_bytes, dds_info


def heightmap_payload(width: int, height: int, seed: int) -> bytes:
    x_values = [45 * math.sin(x * 0.013) + 22 * math.sin(x * 0.0031) for x in range(width)]
    y_values = [42 * math.cos(y * 0.009) + 18 * math.sin(y * 0.0027) for y in range(height)]
    noise = random.Random(seed)
    pixels = bytearray(width * height)
    for y, y_value in enumerate(y_values):
        row = y * width
        for x, x_value in enumerate(x_values):
            value = round(128 + x_value + y_value + noise.randrange(-3, 4))
            pixels[row + x] = max(0, min(255, value))
    return bytes(pixels)


def color_payload(width: int, height: int, seed: int, opaque_alpha: bool = False) -> bytes:
    x_values = [x / max(1, width - 1) for x in range(width)]
    y_values = [y / max(1, height - 1) for y in range(height)]
    noise = random.Random(seed)
    pixels = bytearray(width * height * 4)
    offset = 0
    for y, fy in enumerate(y_values):
        for x, fx in enumerate(x_values):
            grain = noise.randrange(-2, 3)
            red = round(42 + 175 * fx + 18 * math.sin(8 * math.pi * fy + 3 * math.pi * fx))
            green = round(36 + 180 * fy + 16 * math.sin(7 * math.pi * fx - 2 * math.pi * fy))
            blue = round(126 + 76 * math.sin(4 * math.pi * fx) * math.cos(3 * math.pi * fy))
            alpha = 255 if opaque_alpha else round(192 + 63 * (0.5 + 0.5 * math.sin(2 * math.pi * (fx + fy))))
            rgba = [max(0, min(255, channel + grain)) for channel in (red, green, blue, alpha)]
            if opaque_alpha:
                rgba[3] = 255
            pixels[offset : offset + 4] = bytes(rgba)
            offset += 4
    return bytes(pixels)


def normal_payload(width: int, height: int, seed: int) -> bytes:
    x_values = [x / max(1, width - 1) for x in range(width)]
    y_values = [y / max(1, height - 1) for y in range(height)]
    noise = random.Random(seed)
    pixels = bytearray(width * height * 2)
    offset = 0
    for y, fy in enumerate(y_values):
        for x, fx in enumerate(x_values):
            grain = noise.randrange(-1, 2)
            red = round(128 + 50 * math.sin(5 * math.pi * fx + 2 * math.pi * fy))
            green = round(128 + 48 * math.cos(4 * math.pi * fy - 3 * math.pi * fx))
            pixels[offset : offset + 2] = bytes(
                max(0, min(255, channel + grain)) for channel in (red, green)
            )
            offset += 2
    return bytes(pixels)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-bench", required=True, type=Path, help="default Rust backend benchmark binary")
    parser.add_argument("--mipple-bench", required=True, type=Path, help="Mipple feature benchmark binary")
    parser.add_argument("--out", required=True, type=Path, help="JSON results path")
    parser.add_argument("--runs", type=int, default=35, help="measured samples per backend and workload")
    parser.add_argument("--batches", type=int, default=5, help="interleaved benchmark batches")
    parser.add_argument("--warmups", type=int, default=2, help="warm-up samples per batch")
    parser.add_argument("--threads", type=int, default=None, help="Rayon thread count; defaults to available CPUs")
    parser.add_argument("--mipple-effort", type=int, choices=range(10), default=5, help="Mipple encoder effort (0-9)")
    args = parser.parse_args()
    if args.runs < 2 or args.batches < 1 or args.runs % args.batches != 0 or args.warmups < 0:
        parser.error("runs must be at least two and divisible by batches; warmups must be non-negative")
    for label, binary in (("Rust", args.rust_bench), ("Mipple", args.mipple_bench)):
        if not binary.is_file():
            parser.error(f"{label} benchmark binary does not exist: {binary}")
    if args.threads is None:
        args.threads = len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else (os.cpu_count() or 1)
    if args.threads < 1:
        parser.error("threads must be at least one")
    return args


def run_benchmark(
    binary: Path,
    expected_backend: str,
    operation: str,
    source: Path,
    runs: int,
    warmups: int,
    env: dict[str, str],
    output: Path | None = None,
) -> dict[str, Any]:
    command = [str(binary), operation, str(source), str(runs), str(warmups)]
    if output is not None:
        command.append(str(output))
    process = subprocess.run(command, env=env, check=True, capture_output=True, text=True)
    result = json.loads(process.stdout.strip().splitlines()[-1])
    if result.get("backend") != expected_backend:
        raise RuntimeError(f"{binary} identifies itself as {result.get('backend')!r}, expected {expected_backend!r}")
    if len(result.get("wall_samples_seconds", [])) != runs:
        raise RuntimeError(f"{binary} returned an unexpected wall-sample count")
    if output is not None and not output.is_file():
        raise RuntimeError(f"benchmark did not write its requested output: {output}")
    return result


def payload_and_header(path: Path) -> tuple[dict[str, Any], bytes, bytes]:
    data = path.read_bytes()
    info = dds_info(path, read_levels=True)
    header_bytes = 148 if data[84:88] == b"DX10" else 128
    payload = data[header_bytes:]
    return info, data[:header_bytes], payload


def dds_summary(path: Path) -> dict[str, Any]:
    info, _header, payload = payload_and_header(path)
    return {
        "width": info["width"],
        "height": info["height"],
        "mip_levels": info["mip_count"],
        "format": info["format"],
        "header_bytes": 148 if path.read_bytes()[84:88] == b"DX10" else 128,
        "payload_bytes": len(payload),
        "file_bytes": info["file_bytes"],
        "file_sha256": info["sha256"],
        "payload_sha256": hashlib.sha256(payload).hexdigest(),
    }


def compare_outputs(a: Path, b: Path) -> dict[str, Any]:
    info_a, header_a, payload_a = payload_and_header(a)
    info_b, header_b, payload_b = payload_and_header(b)
    same_layout = (
        info_a["width"], info_a["height"], info_a["mip_count"], info_a["format"]
    ) == (
        info_b["width"], info_b["height"], info_b["mip_count"], info_b["format"]
    )
    result: dict[str, Any] = {
        "same_dimensions_format_and_mip_count": same_layout,
        "header_bytes_identical": header_a == header_b,
        "payload_bytes_identical": payload_a == payload_b,
        "payload_sha256": {
            "rust": hashlib.sha256(payload_a).hexdigest(),
            "mipple": hashlib.sha256(payload_b).hexdigest(),
        },
    }
    if same_layout and info_a["format"] in ("r8", "rg8", "rgba8"):
        levels_a = info_a["levels"]
        levels_b = info_b["levels"]
        if len(levels_a) == len(levels_b) and all(
            len(x) == len(y) for x, y in zip(levels_a, levels_b)
        ):
            result["uncompressed_payload_error"] = compare_bytes(payload_a, payload_b)
            result["per_mip_error"] = [compare_bytes(x, y) for x, y in zip(levels_a, levels_b)]
    return result


def quality_against_source(source: Path, decoded: Path) -> dict[str, Any]:
    source_info = dds_info(source, read_levels=True)
    decoded_info = dds_info(decoded, read_levels=True)
    if (source_info["width"], source_info["height"]) != (decoded_info["width"], decoded_info["height"]):
        raise RuntimeError(f"decoded dimensions do not match source: {source} -> {decoded}")
    if source_info["format"] != decoded_info["format"]:
        raise RuntimeError(f"decoded format does not match source: {source} -> {decoded}")
    return compare_bytes(source_info["levels"][0], decoded_info["levels"][0])


def sample_summary(result: dict[str, Any]) -> dict[str, Any]:
    wall = result["wall_samples_seconds"]
    cpu = result["process_cpu_samples_seconds"]
    return {
        "median_wall_seconds": statistics.median(wall),
        "p25_wall_seconds": statistics.quantiles(wall, n=4, method="inclusive")[0],
        "p75_wall_seconds": statistics.quantiles(wall, n=4, method="inclusive")[2],
        "median_process_cpu_seconds": statistics.median(cpu),
        "p25_process_cpu_seconds": statistics.quantiles(cpu, n=4, method="inclusive")[0],
        "p75_process_cpu_seconds": statistics.quantiles(cpu, n=4, method="inclusive")[2],
        "minimum_wall_seconds": min(wall),
        "maximum_wall_seconds": max(wall),
        "wall_samples_seconds": wall,
        "process_cpu_samples_seconds": cpu,
    }


def benchmark_workload(
    name: str,
    operation: str,
    source: Path,
    binaries: dict[str, tuple[Path, str]],
    args: argparse.Namespace,
    env: dict[str, str],
) -> dict[str, Any]:
    samples: dict[str, dict[str, list[float]]] = {
        key: {"wall": [], "cpu": []} for key in binaries
    }
    output_bytes: dict[str, int] = {}
    batch_medians: dict[str, list[dict[str, float]]] = {key: [] for key in binaries}
    runs_per_batch = args.runs // args.batches

    for batch in range(args.batches):
        order = list(binaries)
        if batch % 2:
            order.reverse()
        for key in order:
            binary, expected_backend = binaries[key]
            run = run_benchmark(
                binary,
                expected_backend,
                operation,
                source,
                runs_per_batch,
                args.warmups,
                env,
            )
            samples[key]["wall"].extend(run["wall_samples_seconds"])
            samples[key]["cpu"].extend(run["process_cpu_samples_seconds"])
            output_bytes[key] = int(run["output_bytes"])
            batch_medians[key].append(
                {
                    "median_wall_seconds": float(run["median_wall_seconds"]),
                    "median_process_cpu_seconds": float(run["median_process_cpu_seconds"]),
                }
            )
        print(f"{name}: completed batch {batch + 1}/{args.batches}", flush=True)

    summaries = {
        key: sample_summary(
            {
                "wall_samples_seconds": values["wall"],
                "process_cpu_samples_seconds": values["cpu"],
            }
        )
        for key, values in samples.items()
    }
    baseline = summaries["rust-default"]["median_wall_seconds"]
    candidate = summaries["mipple"]["median_wall_seconds"]
    return {
        "operation": operation,
        "input": source.name,
        "input_dds": dds_summary(source),
        "timing": summaries,
        "batch_medians": batch_medians,
        "mipple_speedup_over_rust": baseline / candidate,
        "mipple_percent_change_vs_rust": (candidate / baseline - 1) * 100,
        "output_bytes": output_bytes,
    }


def main() -> int:
    args = parse_args()
    args.out = args.out.expanduser().resolve()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    binaries = {
        "rust-default": (args.rust_bench.expanduser().resolve(), "rust-default"),
        "mipple": (args.mipple_bench.expanduser().resolve(), "mipple"),
    }
    env = os.environ.copy()
    env["RAYON_NUM_THREADS"] = str(args.threads)
    env["BTU_MIPPLE_ENCODE_EFFORT"] = str(args.mipple_effort)

    with tempfile.TemporaryDirectory(prefix="bethutil-rust-mipple-api-") as temp_dir:
        work = Path(temp_dir)
        inputs = work / "inputs"
        outputs = work / "outputs"
        outputs.mkdir()
        write_dds(
            inputs / "height-r8-2048.dds",
            2048,
            2048,
            61,
            0xB7A,
            heightmap_payload(2048, 2048, 0xB7A),
        )
        write_dds(
            inputs / "color-rgba8-1024.dds",
            1024,
            1024,
            28,
            0x7E87,
            color_payload(1024, 1024, 0x7E87),
        )
        write_dds(
            inputs / "color-rgba8-srgb-1024.dds",
            1024,
            1024,
            29,
            0x7E87,
            color_payload(1024, 1024, 0x7E87),
        )
        write_dds(
            inputs / "color-rgba8-opaque-1024.dds",
            1024,
            1024,
            28,
            0xA1B3,
            color_payload(1024, 1024, 0xA1B3, opaque_alpha=True),
        )
        write_dds(
            inputs / "color-rgba8-256.dds",
            256,
            256,
            28,
            0xBC7,
            color_payload(256, 256, 0xBC7),
        )
        write_dds(
            inputs / "normal-rg8-1024.dds",
            1024,
            1024,
            49,
            0xB35,
            normal_payload(1024, 1024, 0xB35),
        )

        workload_inputs = {
            "resize_r8_2048_to_1024": ("resize", inputs / "height-r8-2048.dds"),
            "resize_rgba8_1024_to_512": ("resize", inputs / "color-rgba8-1024.dds"),
            "resize_rg8_1024_to_512": ("resize", inputs / "normal-rg8-1024.dds"),
            "resize_rgba8_srgb_1024_to_512": ("resize", inputs / "color-rgba8-srgb-1024.dds"),
            "mip_chain_r8_2048": ("mipmaps", inputs / "height-r8-2048.dds"),
            "mip_chain_rgba8_1024": ("mipmaps", inputs / "color-rgba8-1024.dds"),
            "mip_chain_rg8_1024": ("mipmaps", inputs / "normal-rg8-1024.dds"),
            "mip_chain_rgba8_srgb_1024": ("mipmaps", inputs / "color-rgba8-srgb-1024.dds"),
            "encode_bc1_rgba8_opaque_1024": ("bc1", inputs / "color-rgba8-opaque-1024.dds"),
            "encode_bc2_rgba8_256": ("bc2", inputs / "color-rgba8-256.dds"),
            "encode_bc3_rgba8_1024": ("bc3", inputs / "color-rgba8-1024.dds"),
            "encode_bc4_r8_2048": ("bc4", inputs / "height-r8-2048.dds"),
            "encode_bc5_rg8_1024": ("bc5", inputs / "normal-rg8-1024.dds"),
            "encode_bc6h_rgba8_256": ("bc6", inputs / "color-rgba8-256.dds"),
            "encode_bc7_rgba8_256": ("bc7", inputs / "color-rgba8-256.dds"),
            "encode_bc7_rgba8_1024": ("bc7", inputs / "color-rgba8-1024.dds"),
        }

        output_paths: dict[str, Path] = {}
        for backend, (binary, label) in binaries.items():
            for name, (operation, source) in workload_inputs.items():
                path = outputs / f"{backend}-{name}.dds"
                run_benchmark(binary, label, operation, source, 1, 1, env, path)
                output_paths[f"{backend}:{name}"] = path

        encoded_workloads = {
            "bc1": "encode_bc1_rgba8_opaque_1024",
            "bc2": "encode_bc2_rgba8_256",
            "bc3": "encode_bc3_rgba8_1024",
            "bc4": "encode_bc4_r8_2048",
            "bc5": "encode_bc5_rg8_1024",
            "bc6": "encode_bc6h_rgba8_256",
            "bc7_256": "encode_bc7_rgba8_256",
            "bc7_1024": "encode_bc7_rgba8_1024",
        }
        decode_inputs: dict[str, dict[str, Path]] = {format_name: {} for format_name in encoded_workloads}
        for encoded_backend in binaries:
            for format_name, workload_name in encoded_workloads.items():
                decode_inputs[format_name][encoded_backend] = output_paths[
                    f"{encoded_backend}:{workload_name}"
                ]

        quality_sources = {
            "bc1": inputs / "color-rgba8-opaque-1024.dds",
            "bc2": inputs / "color-rgba8-256.dds",
            "bc3": inputs / "color-rgba8-1024.dds",
            "bc4": inputs / "height-r8-2048.dds",
            "bc5": inputs / "normal-rg8-1024.dds",
            "bc6": inputs / "color-rgba8-256.dds",
            "bc7_256": inputs / "color-rgba8-256.dds",
            "bc7_1024": inputs / "color-rgba8-1024.dds",
        }

        decoded_paths: dict[str, dict[str, dict[str, Path]]] = {}
        for format_name, encoded_sources in decode_inputs.items():
            decoded_paths[format_name] = {}
            for encoded_backend, source in encoded_sources.items():
                decoded_paths[format_name][encoded_backend] = {}
                for decoder, (binary, label) in binaries.items():
                    path = outputs / f"decode-{decoder}-{encoded_backend}-{format_name}.dds"
                    run_benchmark(binary, label, "decompress", source, 1, 1, env, path)
                    decoded_paths[format_name][encoded_backend][decoder] = path

        workloads: dict[str, dict[str, Any]] = {}
        for name, (operation, source) in workload_inputs.items():
            row = benchmark_workload(name, operation, source, binaries, args, env)
            paths = {backend: output_paths[f"{backend}:{name}"] for backend in binaries}
            row["outputs"] = {backend: dds_summary(path) for backend, path in paths.items()}
            row["compatibility"] = compare_outputs(paths["rust-default"], paths["mipple"])
            workloads[name] = row

            if operation in ("bc1", "bc2", "bc3", "bc4", "bc5", "bc6", "bc7"):
                if operation == "bc7":
                    format_name = f"bc7_{name.rsplit('_', 1)[-1]}"
                else:
                    format_name = operation
                decode_check: dict[str, Any] = {}
                for encoded_backend in binaries:
                    decoder_paths = decoded_paths[format_name][encoded_backend]
                    decoder_outputs = {decoder: dds_summary(path) for decoder, path in decoder_paths.items()}
                    decode_check[encoded_backend] = {
                        "decoded_output_formats": {
                            decoder: dds_info(path)["format"] for decoder, path in decoder_paths.items()
                        },
                        "decoded_pixels_match_between_backends": compare_outputs(
                            decoder_paths["rust-default"], decoder_paths["mipple"]
                        )["payload_bytes_identical"],
                        "decoded_output_compatibility": compare_outputs(
                            decoder_paths["rust-default"], decoder_paths["mipple"]
                        ),
                        "quality_vs_source": {
                            decoder: quality_against_source(quality_sources[format_name], path)
                            for decoder, path in decoder_paths.items()
                        },
                        "decoded_outputs": decoder_outputs,
                    }
                row["decoder_cross_checks"] = decode_check

        for format_name, encoded_sources in decode_inputs.items():
            for encoded_backend, source in encoded_sources.items():
                decode_name = f"decode_{format_name}_from_{encoded_backend}_output"
                operation = "decompress"
                row = benchmark_workload(decode_name, operation, source, binaries, args, env)
                paths = decoded_paths[format_name][encoded_backend]
                row["outputs"] = {decoder: dds_summary(path) for decoder, path in paths.items()}
                row["compatibility"] = compare_outputs(paths["rust-default"], paths["mipple"])
                row["quality_vs_source"] = {
                    decoder: quality_against_source(quality_sources[format_name], path)
                    for decoder, path in paths.items()
                }
                workloads[decode_name] = row

        input_paths = {path.name: path for _, path in workload_inputs.values()}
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
                "baseline": "bethutil-tex-rs default backend, Release",
                "candidate": "bethutil-tex-rs with Mipple backend, Release",
                "runs_per_backend_per_workload": args.runs,
                "batches": args.batches,
                "warmups_per_batch": args.warmups,
                "interleaved_backend_order": True,
                "rayon_threads": args.threads,
                "mipple_encode_effort": args.mipple_effort,
                "mipple_codecs_exercised": ["BC1", "BC3", "BC4", "BC5", "BC7"],
                "mipple_fallback_codecs_exercised": ["BC2", "BC6H"],
                "input_profile": "smooth deterministic height, normal, and color patterns with small seeded noise; color inputs include opaque, varying-alpha, and sRGB variants",
                "mipple_gpu": "off",
                "mipple_rdo": False,
                "timed_scope": "C++ API: load from in-memory DDS bytes, perform one operation, serialize output DDS to memory; file I/O and process startup excluded",
                "process_cpu_clock": "std::clock() around each timed operation",
            },
            "inputs": {
                path.name: dds_summary(path)
                for path in input_paths.values()
            },
            "workloads": workloads,
        }

    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(f"Wrote {args.out}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
