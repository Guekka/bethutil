#!/usr/bin/env python3
"""Write deterministic DX10 DDS inputs for the in-process texture benchmark."""

from __future__ import annotations

import argparse
import random
import struct
from pathlib import Path


def write_dds(
    path: Path,
    width: int,
    height: int,
    dxgi_format: int,
    seed: int,
    payload: bytes | None = None,
) -> None:
    bytes_per_pixel = {28: 4, 29: 4, 49: 2, 61: 1}[dxgi_format]
    pitch = width * bytes_per_pixel
    flags = 0x1 | 0x2 | 0x4 | 0x8 | 0x1000  # CAPS, HEIGHT, WIDTH, PITCH, PIXELFORMAT
    pixel_format = [32, 0x4, int.from_bytes(b"DX10", "little"), 0, 0, 0, 0, 0]
    caps = 0x1000  # DDSCAPS_TEXTURE
    header = [124, flags, height, width, pitch, 0, 0, *([0] * 11), *pixel_format, caps, 0, 0, 0, 0]
    dx10_header = [dxgi_format, 3, 0, 1, 0]  # 2D resource, one array slice, alpha mode unknown
    if payload is None:
        payload = random.Random(seed).randbytes(width * height * bytes_per_pixel)
    if len(payload) != width * height * bytes_per_pixel:
        raise ValueError("payload length does not match the DDS dimensions and format")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"DDS " + struct.pack("<31I", *header) + struct.pack("<5I", *dx10_header) + payload)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    write_dds(args.output / "height-r8-2048.dds", 2048, 2048, 61, 0xB7A)
    write_dds(args.output / "color-rgba8-1024.dds", 1024, 1024, 28, 0x7E87)
    write_dds(args.output / "color-rgba8-256.dds", 256, 256, 28, 0xBC7)


if __name__ == "__main__":
    main()
