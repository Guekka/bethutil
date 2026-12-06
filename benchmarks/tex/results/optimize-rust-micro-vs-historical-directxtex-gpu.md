# Initial full optimize() pipeline run: Rust vs historical bethutil DirectXTex GPU

This is the initial two-workload measurement. The later [micro-optimization evaluation](./optimize-micro-optimization-evaluation.md) contains the latest current-Rust timings and adds a full-source-mip BC7 workload.

## End-to-end timings

Each sample loads a one-mip 4096x4096 BC7 DDS, runs compute_optimization_steps() and optimize() with SSE settings and a 2048x2048 resize, then saves a 12-mip BC7 DDS. The historical column is the C++ bethutil path from the recorded git commit; DirectXTex D3D11 GPU compression is required for every successful sample.

| Input | Rust total (ms) | Historical bethutil + DXTex GPU (ms) | Rust speedup | Rust wall-time reduction | Rust-vs-GPU mip0 PSNR |
| --- | ---: | ---: | ---: | ---: | ---: |
| 4096-varying-alpha | 135.69 | 920.51 | 6.78x | 85.3% | 53.48 dB |
| 4096-opaque | 148.43 | 1014.97 | 6.84x | 85.4% | 55.76 dB |

## Phase medians

The optimize phase includes BC7 decompression, resize, mip generation, and BC7 compression. C++ D3D11 device initialization is shown separately and is excluded from timed samples.

| Input | Backend | Load (ms) | compute steps + optimize (ms) | Save (ms) | D3D11 init (ms, excluded) |
| --- | --- | ---: | ---: | ---: | ---: |
| 4096-varying-alpha | Rust Fast | 2.16 | 128.91 | 2.28 | — |
| 4096-varying-alpha | Historical C++ + DirectXTex GPU | 6.21 | 907.08 | 7.31 | 95.11 |
| 4096-opaque | Rust Fast | 2.30 | 140.46 | 3.70 | — |
| 4096-opaque | Historical C++ + DirectXTex GPU | 6.43 | 1004.00 | 3.75 | 80.22 |

## Output compatibility

Both paths produced 2048x2048 BC7 DDS files with 12 mips and the same 5,592,580-byte layout. The outputs were decoded with the same Rust decoder before comparison. Top-mip PSNR is reported above; the JSON includes RMSE, maximum byte error, and PSNR for every mip. The final 1x1 mip has only four channel samples, so its score is sensitive to small absolute differences.

| Input | Top mip RMSE | Max byte error | Lowest mip PSNR |
| --- | ---: | ---: | ---: |
| 4096-varying-alpha | 0.540 | 4 | 12.20 dB at mip 11 |
| 4096-opaque | 0.416 | 4 | 12.15 dB at mip 11 |

## Method

- Historical source revision: 10e9f468aae8a7e1d443d069d5ae8a4f2b6c6563. The archived harness failed if the D3D11 compression callback was unavailable, so it could not silently use the CPU BC7 fallback.
- The historical app runs under Wine 11.0 with app-local DXVK DLLs. DXGI reported AMD Radeon 890M Graphics (RADV STRIX1); the benchmark requires this exact adapter before accepting results.
- DirectXTex GPU compression is used for BC7 encoding. Load, BC7 decode, resize, mip generation, and save are all included in the end-to-end sample.
- 35 measured samples and 3 warmups per workload and backend. Process startup is outside both timers; Wine startup and D3D11 device initialization are outside the historical sample timer.
- Rust uses texture-compressor Effort::Fast with Rayon limited to 24 threads. Both C++ and Rust use Release builds.
- Build note: The MinGW benchmark build omits _GLIBCXX_PARALLEL because this toolchain has no OpenMP support. Both fixtures have add_transparent_alpha=false, so the GNU parallel transform is not exercised.
- Inputs are deterministic single-mip BC7 fixtures. Both backends read the same bytes; input SHA-256 values are in the JSON.
- Host: AMD Ryzen AI 9 HX PRO 370 w/ Radeon 890M; 24 logical CPUs; Wine 11.0; DXVK DLL SHA-256 values are in the JSON.

The raw timing samples, input/output hashes, effective operations, and all per-mip quality measurements are in the adjacent JSON file.
