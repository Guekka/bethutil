#!/usr/bin/env python3
"""Compare texture resize, mip generation, BC4 mip-chain encoding, and DDS decode.

The runner is stdlib-only and works on Windows or Linux. On Linux, pass a Wine
executable for DirectXTex's texconv.exe. Raw results are written as JSON.
"""

from __future__ import annotations

import argparse
import csv
import ctypes
import hashlib
import io
import json
import math
import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any


DXGI_FORMATS = {
    28: ("rgba8", 4, 0),  # R8G8B8A8_UNORM
    29: ("rgba8", 4, 0),  # R8G8B8A8_UNORM_SRGB
    49: ("rg8", 2, 0),  # R8G8_UNORM
    61: ("r8", 1, 0),  # R8_UNORM
    71: ("bc1", 0, None),
    72: ("bc1", 0, None),  # BC1_UNORM_SRGB
    77: ("bc3", 0, None),
    78: ("bc3", 0, None),  # BC3_UNORM_SRGB
    80: ("bc4", 0, None),
    81: ("bc4", 0, None),  # BC4_SNORM
    83: ("bc5", 0, None),
    84: ("bc5", 0, None),  # BC5_SNORM
    95: ("bc6h", 0, None),
    96: ("bc6h", 0, None),  # BC6H_SF16
    98: ("bc7", 0, None),
    99: ("bc7", 0, None),  # BC7_UNORM_SRGB
    87: ("rgba8", 4, 2),  # B8G8R8A8_UNORM
    91: ("rgba8", 4, 2),  # B8G8R8A8_UNORM_SRGB
}

LEGACY_FOURCC = {
    b"DXT1": ("bc1", 8),
    b"DXT3": ("bc2", 16),
    b"DXT5": ("bc3", 16),
    b"ATI1": ("bc4", 8),
    b"BC4U": ("bc4", 8),
    b"BC4S": ("bc4", 8),
    b"ATI2": ("bc5", 16),
    b"BC5U": ("bc5", 16),
    b"BC5S": ("bc5", 16),
}


def finite_number(value: float) -> float | str:
    return value if math.isfinite(value) else "inf"


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def png_info(path: Path) -> dict[str, Any]:
    data = path.read_bytes()
    if len(data) < 33 or data[:8] != b"\x89PNG\r\n\x1a\n":
        raise RuntimeError(f"not a PNG: {path}")
    width = int.from_bytes(data[16:20], "big")
    height = int.from_bytes(data[20:24], "big")
    bit_depth = data[24]
    color_type = data[25]
    return {
        "width": width,
        "height": height,
        "bit_depth": bit_depth,
        "color_type": color_type,
        "file_bytes": len(data),
        "sha256": sha256(path),
    }


def dds_info(path: Path, read_levels: bool = False) -> dict[str, Any]:
    data = path.read_bytes()
    if len(data) < 128 or data[:4] != b"DDS " or int.from_bytes(data[4:8], "little") != 124:
        raise RuntimeError(f"not a supported DDS file: {path}")

    height = int.from_bytes(data[12:16], "little")
    width = int.from_bytes(data[16:20], "little")
    mip_count = max(1, int.from_bytes(data[28:32], "little"))
    fourcc = data[84:88]
    rgb_bits = int.from_bytes(data[88:92], "little")
    red_mask = int.from_bytes(data[92:96], "little")
    offset = 128
    red_index: int | None = None
    block_bytes: int | None = None
    pixel_bytes: int | None = None
    fmt: str

    if fourcc == b"DX10":
        if len(data) < 148:
            raise RuntimeError(f"truncated DX10 DDS header: {path}")
        dxgi = int.from_bytes(data[128:132], "little")
        dimension = int.from_bytes(data[132:136], "little")
        array_size = int.from_bytes(data[140:144], "little")
        if dimension != 3 or array_size != 1:
            raise RuntimeError(f"only 2D, single-layer DDS is supported: {path}")
        if dxgi not in DXGI_FORMATS:
            raise RuntimeError(f"unsupported DXGI format {dxgi} in {path}")
        fmt, pixel_bytes, red_index = DXGI_FORMATS[dxgi]
        if fmt.startswith("bc"):
            block_bytes = 8 if fmt in ("bc1", "bc4") else 16
        offset = 148
    elif fourcc in LEGACY_FOURCC:
        fmt, block_bytes = LEGACY_FOURCC[fourcc]
    elif rgb_bits == 8:
        fmt, pixel_bytes, red_index = "r8", 1, 0
    elif rgb_bits == 32:
        fmt, pixel_bytes = "rgba8", 4
        for index in range(4):
            if red_mask == (0xFF << (8 * index)):
                red_index = index
                break
        if red_index is None:
            raise RuntimeError(f"cannot locate the red channel in {path}")
    else:
        raise RuntimeError(f"unsupported DDS pixel format {fourcc!r}/{rgb_bits}bpp in {path}")

    # Cubemaps are multi-face resources even when their legacy header has no DX10 array size.
    if int.from_bytes(data[112:116], "little") & 0x200:
        raise RuntimeError(f"cubemap DDS is not supported by this benchmark: {path}")

    levels: list[dict[str, Any]] = []
    cursor = offset
    total_texels = 0
    for level in range(mip_count):
        w = max(1, width >> level)
        h = max(1, height >> level)
        if block_bytes is not None:
            size = max(1, (w + 3) // 4) * max(1, (h + 3) // 4) * block_bytes
        else:
            assert pixel_bytes is not None
            size = w * h * pixel_bytes
        if cursor + size > len(data):
            raise RuntimeError(f"truncated mip {level} in {path}")
        levels.append({
            "level": level,
            "width": w,
            "height": h,
            "offset": cursor,
            "size": size,
        })
        cursor += size
        total_texels += w * h

    info: dict[str, Any] = {
        "width": width,
        "height": height,
        "mip_count": mip_count,
        "format": fmt,
        "file_bytes": len(data),
        "payload_bytes": cursor - offset,
        "mip_texels": total_texels,
        "sha256": sha256(path),
    }
    if read_levels:
        info["levels"] = [data[x["offset"] : x["offset"] + x["size"]] for x in levels]
        info["level_info"] = levels
        info["red_index"] = red_index
        info["pixel_bytes"] = pixel_bytes
    return info


def r8_levels(path: Path) -> tuple[dict[str, Any], list[bytes]]:
    info = dds_info(path, read_levels=True)
    levels: list[bytes] = []
    for payload in info["levels"]:
        if info["format"] == "r8":
            levels.append(payload)
        elif info["format"] == "rg8":
            levels.append(payload[0::2])
        elif info["format"] == "rgba8":
            stride = int(info["pixel_bytes"])
            red = int(info["red_index"])
            levels.append(payload[red::stride])
        else:
            raise RuntimeError(f"expected R8 or RGBA8 DDS, got {info['format']}: {path}")
    return info, levels


def compare_bytes(a: bytes, b: bytes) -> dict[str, Any]:
    if len(a) != len(b):
        raise RuntimeError(f"cannot compare byte arrays of lengths {len(a)} and {len(b)}")
    if a == b:
        return {
            "exact": True,
            "sample_count": len(a),
            "max_abs_error": 0,
            "rmse": 0.0,
            "psnr_db": "inf",
        }
    sse = 0
    max_error = 0
    for x, y in zip(a, b):
        delta = abs(x - y)
        sse += delta * delta
        max_error = max(max_error, delta)
    rmse = math.sqrt(sse / len(a))
    return {
        "exact": False,
        "sample_count": len(a),
        "max_abs_error": max_error,
        "rmse": rmse,
        "psnr_db": 20 * math.log10(255 / rmse) if rmse else "inf",
    }


def compare_mip_chains(a: Path, b: Path) -> dict[str, Any]:
    ia, la = r8_levels(a)
    ib, lb = r8_levels(b)
    if (ia["width"], ia["height"], len(la)) != (ib["width"], ib["height"], len(lb)):
        raise RuntimeError("resize/mipmap outputs have different dimensions or mip counts")
    return {
        "reference_format": ia["format"],
        "candidate_format": ib["format"],
        "level_comparisons": [
            {
                "level": i,
                "width": max(1, ia["width"] >> i),
                "height": max(1, ia["height"] >> i),
                **compare_bytes(x, y),
            }
            for i, (x, y) in enumerate(zip(la, lb))
        ],
        "all_levels_exact": all(x == y for x, y in zip(la, lb)),
    }


def parse_internal_seconds(output: str) -> float | None:
    match = re.search(r"Processing time:\s*([0-9.]+)\s*seconds", output, re.IGNORECASE)
    if match:
        return float(match.group(1))
    match = re.search(r"time:.*?total\s+([0-9.]+)s", output, re.IGNORECASE)
    return float(match.group(1)) if match else None


def process_cpu_seconds(process: subprocess.Popen[str]) -> float | None:
    if os.name == "nt":
        from ctypes import wintypes

        class FileTime(ctypes.Structure):
            _fields_ = [("low", wintypes.DWORD), ("high", wintypes.DWORD)]

        times = [FileTime() for _ in range(4)]
        kernel = ctypes.windll.kernel32
        get_times = kernel.GetProcessTimes
        get_times.argtypes = [
            wintypes.HANDLE,
            ctypes.POINTER(FileTime),
            ctypes.POINTER(FileTime),
            ctypes.POINTER(FileTime),
            ctypes.POINTER(FileTime),
        ]
        if not get_times(wintypes.HANDLE(int(process._handle)), *[ctypes.byref(x) for x in times]):
            return None

        def ticks(ft: FileTime) -> int:
            return (ft.high << 32) | ft.low

        return (ticks(times[2]) + ticks(times[3])) / 10_000_000

    import resource

    return None


class Runner:
    def __init__(self, wine: str | None, threads: int):
        self.wine = wine
        self.threads = threads
        self.base_env = os.environ.copy()
        self.base_env["RAYON_NUM_THREADS"] = str(threads)
        if wine:
            self.base_env.setdefault("WINEDEBUG", "-all")

    def command(self, argv: list[str]) -> list[str]:
        if os.name != "nt" and Path(argv[0]).suffix.lower() == ".exe":
            if not self.wine:
                raise RuntimeError("texconv.exe on Linux needs Wine; pass --wine or put wine on PATH")
            return [self.wine, *argv]
        return argv

    def run(self, argv: list[str], cwd: Path) -> dict[str, Any]:
        cmd = self.command(argv)
        try:
            import resource

            usage_before = resource.getrusage(resource.RUSAGE_CHILDREN) if os.name != "nt" else None
        except ImportError:
            usage_before = None

        start = time.perf_counter()
        process = subprocess.Popen(
            cmd,
            cwd=cwd,
            env=self.base_env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        stdout, stderr = process.communicate()
        wall = time.perf_counter() - start
        cpu = process_cpu_seconds(process)
        if os.name != "nt" and usage_before is not None:
            usage_after = resource.getrusage(resource.RUSAGE_CHILDREN)
            cpu = (usage_after.ru_utime - usage_before.ru_utime) + (usage_after.ru_stime - usage_before.ru_stime)

        output = stdout + "\n" + stderr
        if process.returncode != 0:
            raise RuntimeError(
                f"command failed ({process.returncode}): {' '.join(cmd)}\n{output[-1600:]}"
            )
        return {
            "wall_seconds": wall,
            "process_cpu_seconds": cpu,
            "reported_seconds": parse_internal_seconds(output),
            "stdout": stdout,
            "stderr": stderr,
        }


def thread_flags(threads: int) -> list[str]:
    return ["-no_multithreading"] if threads == 1 else ["-max_threads", str(threads)]


def output_info(path: Path) -> dict[str, Any]:
    if not path.is_file():
        raise RuntimeError(f"expected output file was not created: {path}")
    if path.suffix.lower() == ".dds":
        info = dds_info(path)
    elif path.suffix.lower() == ".png":
        info = png_info(path)
    else:
        info = {"file_bytes": path.stat().st_size, "sha256": sha256(path)}
    return info


def summarize_runs(runs: list[dict[str, Any]]) -> dict[str, Any]:
    def median(key: str) -> float | None:
        vals = [float(x[key]) for x in runs if x.get(key) is not None]
        return statistics.median(vals) if vals else None

    return {
        "median_wall_seconds": median("wall_seconds"),
        "median_process_cpu_seconds": median("process_cpu_seconds"),
        "median_reported_seconds": median("reported_seconds"),
        "minimum_wall_seconds": min(float(x["wall_seconds"]) for x in runs),
        "runs": runs,
    }


def benchmark_case(
    name: str,
    methods: list[dict[str, Any]],
    runner: Runner,
    work: Path,
    runs: int,
    warmups: int,
    threads: int,
) -> tuple[dict[str, Any], dict[str, Path]]:
    measurements: dict[str, list[dict[str, Any]]] = {m["label"]: [] for m in methods}
    last_output: dict[str, Path] = {}

    for warmup in range(warmups):
        for method in methods:
            run_dir = work / name / method["id"] / f"warmup-{warmup}"
            run_dir.mkdir(parents=True, exist_ok=True)
            output_path = method["output"](run_dir)
            timing = runner.run(method["command"](run_dir, threads), run_dir)
            output_info(output_path)

    for iteration in range(runs):
        offset = iteration % len(methods)
        ordered = methods[offset:] + methods[:offset]
        for method in ordered:
            run_dir = work / name / method["id"] / f"run-{iteration}"
            run_dir.mkdir(parents=True, exist_ok=True)
            output_path = method["output"](run_dir)
            timing = runner.run(method["command"](run_dir, threads), run_dir)
            result = {
                "wall_seconds": timing["wall_seconds"],
                "process_cpu_seconds": timing["process_cpu_seconds"],
                "reported_seconds": timing["reported_seconds"],
                "output": output_info(output_path),
            }
            measurements[method["label"]].append(result)
            last_output[method["label"]] = output_path
            print(f"{name}: run {iteration + 1}/{runs} {method['label']} {timing['wall_seconds']:.3f}s", flush=True)

    return {
        "name": name,
        "runs_per_method": runs,
        "warmups_per_method": warmups,
        "methods": {
            method["label"]: {
                "configuration": method["configuration"],
                "thread_setting": threads,
                **summarize_runs(measurements[method["label"]]),
            }
            for method in methods
        },
    }, last_output


def texconv_command(texconv: str, *args: str) -> list[str]:
    return [texconv, "-nologo", "-y", "-nogpu", "--timing", *args]


def texconv_convert(
    runner: Runner, texconv: str, source: Path, output_dir: Path, fmt: str, extra: list[str] | None = None
) -> tuple[Path, dict[str, Any]]:
    output_dir.mkdir(parents=True, exist_ok=True)
    timing = runner.run(
        texconv_command(
            texconv,
            "-m",
            "1",
            "-f",
            fmt,
            *(extra or []),
            "-o",
            str(output_dir),
            "--",
            str(source),
        ),
        output_dir,
    )
    result = output_dir / f"{source.stem}.dds"
    output_info(result)
    return result, timing


def median_prep(timing: dict[str, Any]) -> dict[str, Any]:
    return {
        "wall_seconds": timing["wall_seconds"],
        "process_cpu_seconds": timing["process_cpu_seconds"],
        "reported_seconds": timing["reported_seconds"],
    }


def score_with_mipple(mipple: str, source: Path, dds: Path, runner: Runner, cwd: Path) -> dict[str, Any]:
    result = runner.run([mipple, "score", str(source), str(dds), "--csv"], cwd)
    rows = list(csv.reader(io.StringIO(result["stdout"].strip())))
    if not rows or len(rows[-1]) < 11:
        raise RuntimeError(f"could not parse mipple score output:\n{result['stdout']}\n{result['stderr']}")
    row = rows[-1]
    return {
        "psnr_db": row[5],
        "ssim": float(row[6]),
        "raw_bytes": int(row[8]),
        "zstd_bytes": int(row[9]),
        "deflate_bytes": int(row[10]),
    }


def compare_images(mipple: str, a: Path, b: Path, runner: Runner, cwd: Path) -> dict[str, Any]:
    result = runner.run([mipple, "compare", str(a), str(b)], cwd)
    output = result["stdout"] + result["stderr"]
    def read(pattern: str) -> str | None:
        match = re.search(pattern, output, re.IGNORECASE)
        return match.group(1) if match else None

    return {
        "psnr_rgb_db": read(r"PSNR RGB\s+([0-9.]+|inf)\s+dB"),
        "psnr_luma_db": read(r"PSNR luma\s+([0-9.]+|inf)\s+dB"),
        "ssim_luma": read(r"SSIM luma\s+([0-9.]+)"),
    }


def query_version(runner: Runner, path: str, args: list[str], cwd: Path) -> str | None:
    try:
        output = runner.run([path, *args], cwd)
    except Exception:
        return None
    text = output["stdout"] + output["stderr"]
    return text.splitlines()[0].strip() if text.splitlines() else None


def resolve_executable(value: str, label: str, parser: argparse.ArgumentParser) -> str:
    path = Path(value).expanduser()
    if path.is_file():
        return str(path.resolve())
    found = shutil.which(value)
    if found:
        return str(Path(found).resolve())
    parser.error(f"{label} executable does not exist or is not on PATH: {value}")
    raise AssertionError("argparse.error always exits")


def collect_cpu_model() -> str | None:
    if sys.platform.startswith("linux"):
        try:
            for line in Path("/proc/cpuinfo").read_text(encoding="utf-8", errors="replace").splitlines():
                if line.lower().startswith("model name"):
                    return line.split(":", 1)[1].strip()
        except OSError:
            pass
    return platform.processor() or None


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-dds", required=True, type=Path, help="single-layer BC4 height-map DDS")
    parser.add_argument("--decode-dds", nargs="*", type=Path, default=[], help="DDS files to benchmark decoding")
    parser.add_argument("--texconv", required=True, help="DirectXTex texconv executable")
    parser.add_argument("--basisu", required=True, help="Basis Universal basisu executable")
    parser.add_argument("--mipple", required=True, help="Mipple executable")
    parser.add_argument("--wine", help="Wine executable when texconv.exe is run on Linux")
    parser.add_argument("--out", required=True, type=Path, help="JSON result file")
    parser.add_argument("--runs", type=int, default=5, help="measured repetitions per method (default: 5)")
    parser.add_argument("--warmups", type=int, default=1, help="unmeasured warm-ups per method (default: 1)")
    parser.add_argument("--threads", type=int, default=None, help="thread limit for Mipple and Basis (default: available CPUs)")
    args = parser.parse_args()

    source = args.source_dds.expanduser().resolve()
    if not source.is_file():
        parser.error(f"source DDS does not exist: {source}")
    source_info = dds_info(source)
    if source_info["format"] != "bc4":
        parser.error(f"--source-dds must be BC4; got {source_info['format']}")
    if args.runs < 1 or args.warmups < 0:
        parser.error("--runs must be positive and --warmups non-negative")

    if args.decode_dds:
        decode_inputs = [p.expanduser().resolve() for p in args.decode_dds]
    else:
        decode_inputs = [source]
    for path in decode_inputs:
        if not path.is_file():
            parser.error(f"decode DDS does not exist: {path}")
        dds_info(path)

    if args.threads is None:
        threads = len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else (os.cpu_count() or 1)
    else:
        threads = args.threads
    if threads < 1:
        parser.error("--threads must be at least one")

    texconv = resolve_executable(args.texconv, "texconv", parser)
    basisu = resolve_executable(args.basisu, "basisu", parser)
    mipple = resolve_executable(args.mipple, "mipple", parser)

    wine = args.wine
    if os.name != "nt" and Path(texconv).suffix.lower() == ".exe":
        wine = wine or shutil.which("wine") or shutil.which("wine64")
        if not wine:
            parser.error("texconv.exe on Linux needs Wine; pass --wine or put wine on PATH")
        wine = shutil.which(wine) or (str(Path(wine).expanduser().resolve()) if Path(wine).is_file() else None)
        if not wine:
            parser.error("Wine executable does not exist or is not on PATH")
    elif os.name == "nt":
        wine = None

    out = args.out.expanduser().resolve()
    out.parent.mkdir(parents=True, exist_ok=True)
    runner = Runner(wine, threads)
    decode_inputs_info = []
    for path in decode_inputs:
        info = dds_info(path)
        decode_inputs_info.append({"name": path.name, **{k: info[k] for k in ("width", "height", "mip_count", "format", "file_bytes", "sha256")}})

    result: dict[str, Any] = {
        "schema_version": 1,
        "generated_at_utc": datetime.now(timezone.utc).isoformat(),
        "host": {
            "os": platform.platform(),
            "architecture": platform.machine(),
            "cpu": collect_cpu_model(),
            "available_threads": threads,
            "mipple_gpu": None,
        },
        "tools": {
            "texconv": query_version(runner, texconv, ["--help"], out.parent),
            "basisu": query_version(runner, basisu, ["-version"], out.parent),
            "mipple": query_version(runner, mipple, ["--version"], out.parent),
            "wine": None if not wine else query_version(runner, wine, ["--version"], out.parent),
        },
        "source_dds": {"name": source.name, **{k: source_info[k] for k in ("width", "height", "mip_count", "format", "file_bytes", "sha256")}},
        "decode_inputs": decode_inputs_info,
        "settings": {
            "runs": args.runs,
            "warmups": args.warmups,
            "threads": threads,
            "filters": ["DirectXTex default", "box"],
        },
        "preparation": {},
        "operations": {},
    }
    try:
        gpu = runner.run([mipple, "gpu"], out.parent)
        result["host"]["mipple_gpu"] = (gpu["stdout"] + gpu["stderr"]).strip()
    except Exception:
        pass

    with tempfile.TemporaryDirectory(prefix="bethutil_texture_bench_") as temp:
        work = Path(temp)
        prep_r8, timing_r8 = texconv_convert(runner, texconv, source, work / "prepared-r8", "R8_UNORM")
        prep_rgba, timing_rgba = texconv_convert(
            runner, texconv, source, work / "prepared-rgba", "R8G8B8A8_UNORM"
        )
        prep_png_dir = work / "prepared-png"
        prep_png_dir.mkdir(parents=True)
        png_run = runner.run(
            texconv_command(
                texconv,
                "-m",
                "1",
                "-ft",
                "PNG",
                "-o",
                str(prep_png_dir),
                "--",
                str(prep_rgba),
            ),
            prep_png_dir,
        )
        prep_png = prep_png_dir / f"{source.stem}.png"
        png_data_info = png_info(prep_png)

        r8_info, r8_data = r8_levels(prep_r8)
        rgba_info, rgba_data = r8_levels(prep_rgba)
        if r8_data[0] != rgba_data[0]:
            raise RuntimeError("DirectXTex R8 and RGBA preparation outputs do not preserve the same red-channel data")

        result["preparation"] = {
            "description": "Decode the source BC4 top mip once to R8, RGBA8 DDS, and a shared PNG; preparation is excluded from operation timings.",
            "r8_dds": {"name": prep_r8.name, **{k: r8_info[k] for k in ("width", "height", "mip_count", "format", "file_bytes")}},
            "rgba_dds": {"name": prep_rgba.name, **{k: rgba_info[k] for k in ("width", "height", "mip_count", "format", "file_bytes")}},
            "shared_png": {"name": prep_png.name, **png_data_info},
            "rgba_channel_match": True,
            "directxtex_decode_r8": median_prep(timing_r8),
            "directxtex_decode_rgba": median_prep(timing_rgba),
            "directxtex_dds_to_png": median_prep(png_run),
        }

        width, height = source_info["width"], source_info["height"]
        expected_mips = max(width, height).bit_length()
        target_width, target_height = max(1024, width // 2), max(1024, height // 2)

        resize_methods = [
            {
                "id": "directxtex-default",
                "label": "DirectXTex R8 default",
                "configuration": "texconv CPU; R8 input/output; default filter; non-WIC; separate alpha",
                "command": lambda d, _t: texconv_command(
                    texconv,
                    "-m", "1", "-nowic", "-sepalpha", "-f", "R8_UNORM",
                    "-w", str(target_width), "-h", str(target_height), "-o", str(d), "--", str(prep_r8),
                ),
                "output": lambda d: d / f"{prep_r8.stem}.dds",
            },
            {
                "id": "directxtex-box",
                "label": "DirectXTex R8 box",
                "configuration": "texconv CPU; R8 input/output; explicit box; non-WIC; separate alpha",
                "command": lambda d, _t: texconv_command(
                    texconv,
                    "-m", "1", "-if", "BOX", "-nowic", "-sepalpha", "-f", "R8_UNORM",
                    "-w", str(target_width), "-h", str(target_height), "-o", str(d), "--", str(prep_r8),
                ),
                "output": lambda d: d / f"{prep_r8.stem}.dds",
            },
            {
                "id": "basisu",
                "label": "Basis R8",
                "configuration": "basisu DDS R8; linear; fixed box resampler",
                "command": lambda d, t: [
                    basisu, "-dds", "-dds_format", "R8", "-linear", "-resample", str(target_width), str(target_height),
                    *thread_flags(t), "-file", str(prep_rgba), "-output_file", str(d / "resize.dds"),
                ],
                "output": lambda d: d / "resize.dds",
            },
        ]
        resize_case, resize_paths = benchmark_case(
            "resize-r8-box", resize_methods, runner, work, args.runs, args.warmups, threads
        )
        for method in resize_methods:
            info = dds_info(resize_paths[method["label"]])
            if (info["width"], info["height"], info["format"], info["mip_count"]) != (
                target_width, target_height, "r8", 1
            ):
                raise RuntimeError(f"unexpected resize output from {method['label']}: {info}")
        resize_case["comparisons"] = {
            "basis_vs_directxtex_default": compare_mip_chains(
                resize_paths["DirectXTex R8 default"], resize_paths["Basis R8"]
            ),
            "basis_vs_directxtex_box": compare_mip_chains(
                resize_paths["DirectXTex R8 box"], resize_paths["Basis R8"]
            ),
        }
        result["operations"]["resize_r8"] = resize_case

        mip_methods = [
            {
                "id": "directxtex-default",
                "label": "DirectXTex R8 default",
                "configuration": "texconv CPU; R8 input/output; full chain; default filter; non-WIC; separate alpha",
                "command": lambda d, _t: texconv_command(
                    texconv, "-m", "0", "-nowic", "-sepalpha", "-f", "R8_UNORM", "-o", str(d),
                    "--", str(prep_r8),
                ),
                "output": lambda d: d / f"{prep_r8.stem}.dds",
            },
            {
                "id": "directxtex-box",
                "label": "DirectXTex R8 box",
                "configuration": "texconv CPU; R8 input/output; full chain; explicit box; non-WIC; separate alpha",
                "command": lambda d, _t: texconv_command(
                    texconv, "-m", "0", "-if", "BOX", "-nowic", "-sepalpha", "-f", "R8_UNORM", "-o", str(d),
                    "--", str(prep_r8),
                ),
                "output": lambda d: d / f"{prep_r8.stem}.dds",
            },
            {
                "id": "basisu",
                "label": "Basis R8",
                "configuration": "basisu DDS R8; linear; full box mip chain; resample from previous mip",
                "command": lambda d, t: [
                    basisu, "-dds", "-dds_format", "R8", "-linear", "-mipmap", "-mip_filter", "box", "-mip_fast",
                    *thread_flags(t), "-file", str(prep_rgba), "-output_file", str(d / "mips.dds"),
                ],
                "output": lambda d: d / "mips.dds",
            },
        ]
        mip_case, mip_paths = benchmark_case("mipmap-r8-box", mip_methods, runner, work, args.runs, args.warmups, threads)
        mip_infos = {method["label"]: dds_info(mip_paths[method["label"]]) for method in mip_methods}
        for label, info in mip_infos.items():
            if info["format"] != "r8" or info["mip_count"] != expected_mips:
                raise RuntimeError(f"unexpected mip-chain output from {label}: {info}")
        mip_case["comparisons"] = {
            "basis_vs_directxtex_default": compare_mip_chains(
                mip_paths["DirectXTex R8 default"], mip_paths["Basis R8"]
            ),
            "basis_vs_directxtex_box": compare_mip_chains(
                mip_paths["DirectXTex R8 box"], mip_paths["Basis R8"]
            ),
        }
        mip_case["mip_count"] = expected_mips
        result["operations"]["mipmap_r8"] = mip_case

        bc4_methods = [
            {
                "id": "directxtex-default",
                "label": "DirectXTex BC4 default",
                "configuration": "texconv CPU; R8 DDS input; BC4_UNORM; full chain; default filter",
                "command": lambda d, _t: texconv_command(
                    texconv, "-m", "0", "-nowic", "-sepalpha", "-f", "BC4_UNORM", "-o", str(d),
                    "--", str(prep_r8),
                ),
                "output": lambda d: d / f"{prep_r8.stem}.dds",
            },
            {
                "id": "directxtex-box",
                "label": "DirectXTex BC4 box",
                "configuration": "texconv CPU; R8 DDS input; BC4_UNORM; full chain; explicit box",
                "command": lambda d, _t: texconv_command(
                    texconv, "-m", "0", "-if", "BOX", "-nowic", "-sepalpha", "-f", "BC4_UNORM", "-o", str(d),
                    "--", str(prep_r8),
                ),
                "output": lambda d: d / f"{prep_r8.stem}.dds",
            },
            {
                "id": "basisu",
                "label": "Basis BC4",
                "configuration": "basisu direct DDS BC4; linear; full box mip chain",
                "command": lambda d, t: [
                    basisu, "-dds", "-dds_format", "BC4", "-linear", "-mipmap", "-mip_filter", "box", "-mip_fast",
                    *thread_flags(t), "-file", str(prep_png), "-output_file", str(d / "bc4.dds"),
                ],
                "output": lambda d: d / "bc4.dds",
            },
            {
                "id": "mipple-e5",
                "label": "Mipple BC4 e5",
                "configuration": "mipple BC4 effort 5; mask role; full mip chain; automatic CPU/GPU selection",
                "command": lambda d, _t: [
                    mipple, "encode", str(prep_png), "-o", str(d / "bc4.dds"), "-f", "bc4", "-e", "5", "--role", "mask",
                ],
                "output": lambda d: d / "bc4.dds",
            },
        ]
        bc4_case, bc4_paths = benchmark_case("encode-bc4-mip-chain", bc4_methods, runner, work, args.runs, args.warmups, threads)
        bc4_case["quality_level_0"] = {
            label: score_with_mipple(mipple, prep_png, path, runner, work)
            for label, path in bc4_paths.items()
        }
        bc4_case["payload_bits_per_texel_including_mips"] = {
            label: round(dds_info(path)["payload_bytes"] * 8 / dds_info(path)["mip_texels"], 4)
            for label, path in bc4_paths.items()
        }
        result["operations"]["encode_bc4_mip_chain"] = bc4_case

        for index, decode_source in enumerate(decode_inputs):
            info = dds_info(decode_source)
            name = re.sub(r"[^A-Za-z0-9._-]+", "_", decode_source.stem)
            methods = [
                {
                    "id": "directxtex",
                    "label": "DirectXTex PNG",
                    "configuration": "texconv CPU; decode top mip to PNG",
                    "command": lambda d, _t, src=decode_source: texconv_command(
                        texconv, "-m", "1", "-ft", "PNG", "-o", str(d), "--", str(src)
                    ),
                    "output": lambda d, src=decode_source: d / f"{src.stem}.png",
                },
                {
                    "id": "mipple",
                    "label": "Mipple PNG",
                    "configuration": "mipple decode top mip to PNG",
                    "command": lambda d, _t, src=decode_source: [
                        mipple, "decode", "--level", "0", "--output", str(d / "decoded.png"), str(src),
                    ],
                    "output": lambda d: d / "decoded.png",
                },
            ]
            decode_case, decode_paths = benchmark_case(
                f"decode-top-mip-{name}", methods, runner, work, args.runs, args.warmups, threads
            )
            for method in methods:
                image = png_info(decode_paths[method["label"]])
                if (image["width"], image["height"]) != (info["width"], info["height"]):
                    raise RuntimeError(f"decode dimension mismatch for {method['label']} on {decode_source.name}")
            decode_case["source"] = {"name": decode_source.name, **{k: info[k] for k in ("width", "height", "mip_count", "format")}}
            decode_case["comparison"] = compare_images(
                mipple, decode_paths["DirectXTex PNG"], decode_paths["Mipple PNG"], runner, work
            )

            # Basis Universal unpacks every DDS level and fans out to its available target formats.
            # This is intentionally a separate, one-run measurement rather than a peer decode row.
            basis_dir = work / f"basis-full-unpack-{index}"
            basis_dir.mkdir(parents=True, exist_ok=True)
            try:
                basis_timing = runner.run(
                    [basisu, "-unpack", "-no_ktx", "-file", str(decode_source), "-output_path", str(basis_dir)],
                    basis_dir,
                )
                unpack_files = [p for p in basis_dir.rglob("*") if p.is_file()]
                decode_case["basis_full_unpack"] = {
                    "configuration": "basisu -unpack -no_ktx; all source mips and all PNG target variants",
                    "runs": 1,
                    "wall_seconds": basis_timing["wall_seconds"],
                    "process_cpu_seconds": basis_timing["process_cpu_seconds"],
                    "file_count": len(unpack_files),
                    "total_output_bytes": sum(p.stat().st_size for p in unpack_files),
                    "note": "Different workload: Basis emits every mip and many target PNG variants, so this is not a single-image decode comparison.",
                }
            except Exception as error:
                decode_case["basis_full_unpack"] = {
                    "unsupported_or_failed": str(error),
                    "note": "Basis DDS unpack is a fan-out operation, not a single-image decode comparison.",
                }
            result["operations"][f"decode_{name}"] = decode_case

        args.out.parent.mkdir(parents=True, exist_ok=True)
        tmp_result = args.out.with_suffix(args.out.suffix + ".tmp")
        tmp_result.write_text(json.dumps(result, indent=2, allow_nan=False) + "\n", encoding="utf-8")
        tmp_result.replace(args.out)

    print(f"wrote {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
