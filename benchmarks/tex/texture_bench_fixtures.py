"""Deterministic texture patterns shared by the pure Rust benchmark runners."""

from __future__ import annotations

import math
import random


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
