# Rust Fast vs DirectXTex GPU BC7

> Archived run from before the final pure Rust API migration. The encoder was the same Rust `texture-compressor` path, but the measured API interval included the old C++ wrapper.

## Result

On this host, DirectXTex's BC7 GPU encoder was slower than bethutil's Rust `Fast` encoder at every tested size, including 4096². Quick mode narrowed the gap, but Rust remained faster. Quality was within about 1 dB on the 256² and 1024² fixtures. On the 4096² fixtures, Rust Fast was 1.8–3.3 dB higher in PSNR than DirectXTex. Both decoders produced identical RGBA8 pixels for every encoded output.

| Input | Rust Fast API total / encode (ms) | DirectXTex default: one file / 8-file average (ms per image) | DirectXTex `-bc q`: one file / 8-file average (ms per image) | PSNR Rust / default / quick (dB) |
| --- | ---: | ---: | ---: | ---: |
| 256², varying alpha | 0.919 / 0.761 | 184.9 / 33.8 | 138.6 / 22.1 | 46.22 / 46.61 / 46.59 |
| 256², opaque | 0.801 / 0.658 | 189.8 / 36.0 | 155.1 / 29.3 | 48.39 / 49.37 / 48.79 |
| 1024², varying alpha | 9.709 / 7.684 | 313.6 / 149.1 | 225.3 / 49.3 | 52.73 / 51.98 / 51.96 |
| 1024², opaque | 8.316 / 6.206 | 318.2 / 176.4 | 200.6 / 67.2 | 53.97 / 54.66 / 53.62 |
| 4096², varying alpha | 102.845 / 72.712 | 1796.7 / 1670.9 | 415.3 / 274.8 | 55.52 / 53.71 / 53.69 |
| 4096², opaque | 120.111 / 89.502 | 1985.3 / 1863.6 | 562.3 / 424.6 | 58.65 / 56.89 / 55.37 |

Rust's first timing column is the full C++ API interval: load an in-memory DDS, encode, and serialize a DDS. The second value is encode-only and excludes load and serialization. DirectXTex's one-file time is `texconv`'s processing time for one input in a fresh process. The batch average is the total processing time for eight identical inputs divided by eight; `texconv` reuses one D3D11 device for those eight conversions. The 4096² batches followed the single-file warmups and had no separate batch warmup.

Compared with Rust's API total, the eight-file DirectXTex batch averaged 15–45× slower in default mode and 2.7–37× slower with `-bc q`. At 4096² specifically, Rust was 15.5–16.2× faster than the default batch and 2.7–3.5× faster than the quick batch; the single-file processing-time ratios were 16.5–17.5× and 4.0–4.7×. DirectXTex's quick setting improved 4096² batch throughput by about 6.1× on varying-alpha and 4.4× on opaque input, at a PSNR cost of 0.02 dB and 1.53 dB respectively versus default.

## Quality and compatibility

PSNR is measured against each original RGBA8 input after decoding the BC7 output with bethutil's Rust decoder. On the 256² and 1024² fixtures, DirectXTex's default GPU search was slightly better on three inputs and 0.75 dB lower on the 1024² varying-alpha input; quick search ranged from 0.77 dB lower to 0.40 dB higher. On the 4096² fixtures, Rust Fast was 1.76–1.81 dB higher than default and 1.83–3.28 dB higher than quick.

All outputs use `BC7_UNORM`, one mip, and the same expected DDS payload sizes: 65,536 compressed bytes at 256², 1,048,576 at 1024², and 16,777,216 at 4096², plus the 148-byte DDS headers. DirectXTex and Rust decoders produced byte-identical RGBA8 pixels when cross-decoding both encoders' outputs, including `-bc q` outputs.

## GPU path and method

The test ran Microsoft's `texconv` 2026.5.8.1 under Wine 11.0 with DXVK 3.1.1 on an AMD Radeon 890M Graphics adapter using RADV/Mesa 26.1.8. DXVK logged that adapter, skipped the llvmpipe software device, and DirectXTex reported `DirectCompute 5.0` on the Radeon 890M. The runs used DXVK's native `d3d11.dll` and `dxgi.dll`; no CPU-fallback warning appeared. Wine's built-in D3D path reported a mismatched legacy adapter name, so it was excluded from the GPU measurements.

The 256² and 1024² inputs are the existing RGBA8 DDS cases from the BC7 backend study. The 4096² fixtures use the same procedural color pattern as the benchmark's [`color_payload`](../texture_bench_fixtures.py) helper with seed `0x7E87`; the opaque version keeps identical RGB bytes and sets alpha to 255. Each fixture has one mip. Both encoders wrote one mip with `-f BC7_UNORM`. DirectXTex used alpha weight 1.0; the quick runs add `-bc q`. These 4096² cases are synthetic fixtures rather than captured production textures, so their quality scores describe this image pattern.

Rust Fast was measured in Release mode with 35 runs, 3 warm-ups, and 24 Rayon threads. DirectXTex used 10 measured single-file runs after 2 warm-ups and 5 measured eight-file batch runs per workload. The table uses texconv's internal `Processing time`, so Wine launch time is excluded; DirectXTex's processing timer includes DDS file work and D3D11 device setup. The external process wall times are retained separately in the JSON but are not used in the table. In the 4096² single-file runs, the external wall medians were 6.25–6.46 s for default and 4.87–5.03 s for quick, including Wine startup. Rust's API timer uses DDS bytes in memory and excludes process startup and disk I/O, so the batch numbers are the more useful DirectXTex throughput comparison. These timings describe Wine + DXVK on this Radeon; a native Windows driver may behave differently.

The raw timing samples, input hashes, host details, PSNR values, and cross-decoder checks are in the [JSON results](./rust-fast-vs-directxtex-gpu.json).
