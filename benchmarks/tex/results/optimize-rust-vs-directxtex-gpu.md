# Full `optimize()` pipeline: Rust vs DirectXTex GPU

> Archived run from before the final pure Rust API migration. This measurement used C++ orchestration around the Rust backend, so its timings are not measurements of the current direct Rust API.

## Results

Each Rust measurement loads a one-mip 4096² BC7 DDS, calls `compute_optimization_steps()` and `optimize()` with `Game::SSE` plus a 2048×2048 resize target, then saves the result. It therefore decompresses BC7, resizes, generates the full mip chain, and recompresses to BC7. DirectXTex uses the same BC7 input with `texconv -gpu 0 -w 2048 -h 2048 -m 0 -f BC7_UNORM`; `-bc q` is the quick-search variant. The table uses `texconv`'s internal `Processing time`, so Wine startup is excluded. Batch timings divide one process's aggregate time across 8 unique input files; this also amortizes D3D11 setup.

| Workload | Rust `optimize()` (ms) | DXTex default single (ms) | DXTex default batch 8 (ms/file) | DXTex quick single (ms) | DXTex quick batch 8 (ms/file) | Rust speedup vs default batch / quick batch |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 4096 varying alpha: 4096² → 2048×2048 BC7 | 335.7 | 1005.8 | 896.8 | 538.9 | 393.5 | 2.67× / 1.17× |
| 4096 opaque: 4096² → 2048×2048 BC7 | 340.3 | 1014.6 | 952.9 | 574.9 | 435.3 | 2.80× / 1.28× |

## Output agreement and layout

| Input | DXTex default vs Rust, base-mip PSNR | DXTex quick vs Rust, base-mip PSNR | Output layout |
| --- | ---: | ---: | --- |
| 4096 varying alpha | 45.03 dB | 45.03 dB | 2048×2048, 12 mips, bc7 |
| 4096 opaque | 46.35 dB | 46.34 dB | 2048×2048, 12 mips, bc7 |

Every BC7 output is decoded to RGBA8 with the same Rust decoder. The table's PSNR measures top-mip agreement between DirectXTex and Rust outputs; RMSE/PSNR for every mip is in the JSON. These full-pipeline comparisons include resize, mip-generation, and BC7 encoding differences, so they are not encoder-only scores or measures against an independent reference image.

## Method

- Rust calls the actual `compute_optimization_steps()` and `optimize()` path using SSE settings with resize target 2048×2048: decode BC7, resize, regenerate all mips, and encode BC7. Input load and output save are inside measured wall time; benchmark process startup is outside it. The encoder is `texture-compressor` `Effort::Fast`, with Rayon capped at the host's available logical CPUs.
- The C++ benchmark was built with CMake Release (`-O3 -DNDEBUG`) and the Rust library with Cargo `--release`; sanitizer and coverage instrumentation were disabled. This workspace also needed warning-only suppressions for unrelated BSA/NIF `-Werror` diagnostics.
- Sample counts: Rust 35 measured runs with 3 warmups; DirectXTex 5 single-file runs after 1 warmup, plus 3 batch runs of 8 files.
- DirectXTex runs Microsoft's `texconv.exe` under Wine with DXVK. The script requires a `Using DirectCompute ...` line on every measured call and records the reported adapter. Single-file numbers are per invocation; batch numbers process 8 byte-identical copies in one process. External process wall times are preserved in JSON but include Wine startup and are not used in the table.
- This checkout's `optimize()` implementation is C++ orchestration over the Rust texture backend. The DirectXTex GPU figures therefore come from the equivalent `texconv` command line, not a DirectXTex implementation inside this checkout.
- Fixtures are deterministic 4096² synthetic gradient/grain inputs with varying-alpha and opaque variants. They are encoded to a single-mip BC7 DDS once before timing; the same compressed bytes feed Rust and DirectXTex. They are useful for repeatable comparison but are not production textures.

Host: AMD Ryzen AI 9 HX PRO 370 w/ Radeon 890M; 24 logical CPUs; AMD Radeon 890M Graphics (RADV STRIX1); Wine 11.0.

Raw samples, phases, hashes, output layouts, DirectCompute confirmations and per-mip comparisons are in the adjacent JSON file.
