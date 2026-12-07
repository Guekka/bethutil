# Bethutil Rust API: default backend vs Mipple

Run: 2026-12-04T20:02:00.573276+00:00. Full raw measurements are in [rust-vs-mipple-api.json](./rust-vs-mipple-api.json).

Historical note: BC2 and BC6H rows were measured before their encode/decode paths were removed from the Rust backend. The current API benchmark no longer exposes those operations; unsupported DDS files remain opaque pass-through data.

## Result

Mipple is not a blanket performance replacement for the Rust backend measured here. It improves some BCn decoders, but loses on the current resize/mipmap path and most encoders.

- **Resize and mip generation:** Mipple was slower in wall time in all eight workloads, by 1.27–2.83×. Its process CPU time was lower, so the latency loss came with less aggregate CPU work in this run.
- **Encoding:** Mipple BC5 was 1.36× faster in wall time, while using 2.47× the aggregate CPU time. Mipple BC1 and BC3 were about 2× slower, BC4 about 10× slower, and BC7 about 18–23× slower. BC2 and BC6H used the existing Rust fallback and produced identical payloads.
- **Decoding:** Mipple was consistently faster for BC3 (about 1.30×), BC4 (1.55–1.65×), and BC7 (1.28–2.02×). BC5 was slightly slower. BC1 results were noisy and mixed. BC2 and BC6H used the existing fallback.
- **Format compatibility:** All 32 workload pairs had identical DDS header bytes, dimensions, format, mip count, and output byte sizes. For the smooth fixtures, Mipple’s 2× resize differed by at most one channel value; full mip chains differed by at most four, with aggregate RMSE 0.366–0.371. BC7 decoded pixels were identical between backends; BC1/3/4/5 differed by at most one value.

The quality results are input-dependent. On these synthetic smooth fixtures, Mipple’s BC1/BC3/BC7 outputs had somewhat lower error under the default decoder, while BC4 and BC5 outputs had higher error under that decoder. Mipple’s own BC4/BC5 decoder scored those same Mipple outputs much better, which exposes a one-level reconstruction difference between the two decoder implementations.

## Method

| Setting | Value |
| --- | --- |
| Host | AMD Ryzen AI 9 HX PRO 370 w/ Radeon 890M; Linux-7.0.0-44-generic-x86_64-with-glibc2.44; x86_64 |
| Threads | 24 Rayon threads |
| Build | bethutil-tex-rs default backend, Release vs bethutil-tex-rs with Mipple backend, Release |
| Samples | 35 measured runs per backend/workload, 5 interleaved batches, 2 warmups per batch |
| Mipple settings | effort 5, GPU off, RDO false |
| Timed path | C++ API: load from in-memory DDS bytes, perform one operation, serialize output DDS to memory; file I/O and process startup excluded |
| CPU clock | std::clock() around each timed operation; this includes CPU time from worker threads |

Inputs were deterministic smooth height, color, and normal patterns with small seeded noise. Color coverage included opaque alpha, varying alpha, and sRGB. This is a controlled comparison, not a representative corpus of real game textures.

The wall column is the median across 35 observations. CPU is aggregate process CPU time, so it can exceed wall time when the backend uses multiple cores. The JSON includes every sample, quartiles, batch medians, file/payload hashes, and per-mip errors.

## Resize and mip generation

Times are milliseconds, shown as `wall / process CPU`. “Mipple latency” compares the two pooled wall medians.

| Workload | Rust wall / CPU | Mipple wall / CPU | Mipple latency | Output RMSE / max Δ |
| --- | ---: | ---: | --- | ---: |
| `resize_r8_2048_to_1024` | 3.509 / 12.124 | 7.224 / 7.225 | 2.06× slower | 0.610 / 1 |
| `resize_rgba8_1024_to_512` | 3.718 / 9.958 | 4.748 / 4.752 | 1.28× slower | 0.605 / 1 |
| `resize_rg8_1024_to_512` | 1.840 / 6.516 | 3.444 / 3.428 | 1.87× slower | 0.603 / 1 |
| `resize_rgba8_srgb_1024_to_512` | 3.281 / 8.526 | 5.099 / 5.100 | 1.55× slower | 0.605 / 1 |
| `mip_chain_r8_2048` | 4.767 / 26.291 | 13.465 / 13.469 | 2.82× slower | 0.368 / 4 |
| `mip_chain_rgba8_1024` | 4.244 / 20.935 | 5.586 / 5.579 | 1.32× slower | 0.366 / 4 |
| `mip_chain_rg8_1024` | 2.524 / 18.191 | 5.960 / 5.958 | 2.36× slower | 0.371 / 4 |
| `mip_chain_rgba8_srgb_1024` | 4.429 / 21.490 | 5.619 / 5.620 | 1.27× slower | 0.366 / 4 |

The base mip of every generated chain was identical. Lower levels accumulate small rounding/filter differences. The current integration uses Mipple’s linear 2× box filter, matching the current byte-channel box-filter behavior; this benchmark does not switch sRGB inputs to Mipple’s separate gamma-correct sRGB filter.

## Encoding

BC2 and BC6H are fallback rows: the Mipple feature routes them through the same default Rust encoder. Their timings are not Mipple codec speedups.

| Workload | Rust wall / CPU | Mipple wall / CPU | Mipple latency | DDS payload comparison |
| --- | ---: | ---: | --- | --- |
| `encode_bc1_rgba8_opaque_1024` | 6.930 / 6.931 | 14.990 / 160.288 | 2.16× slower | different compressed payload; same DDS layout |
| `encode_bc2_rgba8_256` | 0.584 / 0.584 | 0.597 / 0.597 | fallback; no Mipple route | byte-identical fallback |
| `encode_bc3_rgba8_1024` | 6.782 / 6.781 | 13.391 / 152.631 | 1.97× slower | different compressed payload; same DDS layout |
| `encode_bc4_r8_2048` | 1.376 / 1.377 | 14.225 / 49.981 | 10.34× slower | different compressed payload; same DDS layout |
| `encode_bc5_rg8_1024` | 4.973 / 4.968 | 3.667 / 12.248 | 1.36× faster | different compressed payload; same DDS layout |
| `encode_bc6h_rgba8_256` | 2.023 / 2.024 | 0.940 / 0.940 | fallback; no Mipple route | byte-identical fallback |
| `encode_bc7_rgba8_256` | 3.767 / 3.754 | 84.816 / 1080.976 | 22.51× slower | different compressed payload; same DDS layout |
| `encode_bc7_rgba8_1024` | 59.387 / 59.384 | 1088.030 / 22380.266 | 18.32× slower | different compressed payload; same DDS layout |

### Encoder output quality

RMSE / PSNR are measured against the uncompressed source after decoding. Columns show which decoder was used; this matters because BC1/3/4/5 reconstruction differs slightly between the backends.

| Format / input | Rust output → Rust decode | Mipple output → Rust decode | Rust output → Mipple decode | Mipple output → Mipple decode |
| --- | ---: | ---: | ---: | ---: |
| BC1 / opaque RGBA8 1024² | 1.274 / 46.03 dB | 1.130 / 47.07 dB | 1.337 / 45.61 dB | 1.054 / 47.67 dB |
| BC2 / RGBA8 256² | 5.136 / 33.92 dB | 5.136 / 33.92 dB | 5.136 / 33.92 dB | 5.136 / 33.92 dB |
| BC3 / RGBA8 1024² | 1.280 / 45.99 dB | 1.148 / 46.93 dB | 1.360 / 45.46 dB | 1.053 / 47.69 dB |
| BC4 / R8 2048² | 0.136 / 65.48 dB | 0.421 / 55.65 dB | 0.430 / 55.46 dB | 0.085 / 69.54 dB |
| BC5 / RG8 1024² | 0.000 / ∞ dB | 0.730 / 50.86 dB | 0.493 / 54.28 dB | 0.000 / ∞ dB |
| BC6H / RGBA8 256² | 19.358 / 22.39 dB | 19.358 / 22.39 dB | 19.358 / 22.39 dB | 19.358 / 22.39 dB |
| BC7 / RGBA8 256² | 1.254 / 46.16 dB | 0.998 / 48.15 dB | 1.254 / 46.16 dB | 0.998 / 48.15 dB |
| BC7 / RGBA8 1024² | 0.604 / 52.51 dB | 0.539 / 53.50 dB | 0.604 / 52.51 dB | 0.539 / 53.50 dB |

For example, the 1024² BC7 output decoded by the default backend measured 52.51 dB PSNR for the Rust encoder and 53.50 dB for Mipple. Mipple took 1.088 s of wall time versus 59.4 ms for the default encoder. BC4/BC5 show why decoder identity matters: Mipple’s own decoder is much closer to its output, while the default decoder gives lower source error for the default BC4/BC5 encodes.

## Follow-up: why BC7 was slower

The BC7 rows above use a varying-alpha input and Mipple effort 5. The follow-up [BC7 diagnosis](./mipple-bc7-diagnosis.md) adds an otherwise identical opaque input, times DDS load/convert/save separately, profiles Mipple's encoder stages, and sweeps efforts 0–8. The slowdown comes from Mipple's scalar path for alpha blocks: 65,534 of 65,536 blocks in the 1024² input contain alpha below 255. At effort 5, Mipple's base-encode stage takes about 1.06 s, while DDS load plus save takes about 1.3 ms. For the same RGB image with opaque alpha, Mipple takes about 6.7 ms and is about 9× faster than the default encoder.

This changes the recommendation from “keep the default BC7 encoder” to a content- and effort-specific choice. On this alpha fixture Mipple effort 1 is faster than the default and slightly improves PSNR; effort 2 improves PSNR by about 1 dB but costs about 0.54 s, and effort 5 adds almost no quality over effort 2. On the opaque fixture Mipple is faster through effort 8, though its decoded error is slightly worse than the Rust baseline on this particular 1024² pattern. These are synthetic inputs; alpha coverage and image content should guide the production setting.

## Decoding

Each compressed input is the saved DDS from the named encoder. The pixel comparison is between the uncompressed DDS output from the default decoder and Mipple decoder.

| Workload | Rust wall / CPU | Mipple wall / CPU | Mipple latency | Decoded pixels |
| --- | ---: | ---: | --- | --- |
| `decode_bc1_from_rust-default_output` | 3.546 / 3.547 | 2.668 / 2.669 | 1.33× faster | max Δ1 (RMSE 0.454) |
| `decode_bc1_from_mipple_output` | 3.615 / 3.615 | 3.919 / 3.922 | 1.08× slower | max Δ1 (RMSE 0.471) |
| `decode_bc2_from_rust-default_output` | 0.256 / 0.256 | 0.185 / 0.186 | fallback; no Mipple route | exact |
| `decode_bc2_from_mipple_output` | 0.197 / 0.197 | 0.253 / 0.253 | fallback; no Mipple route | exact |
| `decode_bc3_from_rust-default_output` | 4.355 / 4.357 | 3.340 / 3.342 | 1.30× faster | max Δ1 (RMSE 0.504) |
| `decode_bc3_from_mipple_output` | 4.224 / 4.225 | 3.221 / 3.222 | 1.31× faster | max Δ1 (RMSE 0.516) |
| `decode_bc4_from_rust-default_output` | 14.287 / 14.288 | 9.225 / 9.220 | 1.55× faster | max Δ1 (RMSE 0.449) |
| `decode_bc4_from_mipple_output` | 15.362 / 15.364 | 9.311 / 9.314 | 1.65× faster | max Δ1 (RMSE 0.412) |
| `decode_bc5_from_rust-default_output` | 3.486 / 3.486 | 3.653 / 3.654 | near parity (0.95×) | max Δ1 (RMSE 0.493) |
| `decode_bc5_from_mipple_output` | 3.531 / 3.532 | 3.769 / 3.771 | 1.07× slower | max Δ1 (RMSE 0.730) |
| `decode_bc6_from_rust-default_output` | 0.886 / 0.886 | 0.850 / 0.851 | fallback; no Mipple route | exact |
| `decode_bc6_from_mipple_output` | 0.901 / 0.901 | 0.822 / 0.822 | fallback; no Mipple route | exact |
| `decode_bc7_256_from_rust-default_output` | 0.439 / 0.440 | 0.279 / 0.279 | 1.58× faster | exact |
| `decode_bc7_256_from_mipple_output` | 0.543 / 0.544 | 0.423 / 0.424 | 1.28× faster | exact |
| `decode_bc7_1024_from_rust-default_output` | 6.737 / 6.738 | 3.330 / 3.333 | 2.02× faster | exact |
| `decode_bc7_1024_from_mipple_output` | 8.879 / 8.874 | 4.530 / 4.533 | 1.96× faster | exact |

The BC1 decode timing has high variance: for `decode_bc1_from_mipple_output`, the pooled medians say Mipple is 8% slower, while all five recorded batch medians favor Mipple. Treat BC1 as inconclusive. The raw samples and batch medians are in the JSON.

## Scope and recommendation

The opt-in backend uses Mipple for BC1 (opaque only), BC3, BC4, BC5, and BC7 encode/decode; BC2 and BC6H fell through to the Rust backend in this run. Mipple also handles R8/RG8/RGBA8 resize and mip generation, but the resize path is selected only for an exact 2× downsize; other resize ratios use the default backend. Other unsupported formats and non-opaque BC1 encoding also fall back.

For a performance-focused hybrid, keep the current backend for resize/mip generation and BC1/BC3/BC4 encoding. Choose BC7 encoding by alpha coverage and effort: the default Mipple effort 5 is a poor latency fit for mostly non-opaque images, while its opaque SIMD path is much faster here. Mipple BC7 decoding is the clearest low-risk win in this dataset: it was 1.28–2.02× faster and produced exactly the same decoded bytes. BC3/BC4 decoding is also faster, but differs by one byte value on some pixels. Keep the default BC5 decoder. The BC5 encoder is a possible latency tradeoff only if its higher aggregate CPU use and one-level decoded-pixel differences are acceptable. Do not count BC2/BC6H timing differences as Mipple gains.

The main matrix applies to this CPU, these generated fixtures, and Mipple effort 5. The BC7 follow-up separately sweeps efforts 0–8. Both are end-to-end bethutil API measurements, but neither represents every real texture or GPU path.
