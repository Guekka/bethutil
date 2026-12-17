# Full-format `optimize()` pipeline: Hestia

## Scope

For each workload, both implementations process the same one-mip 4096×4096 BC7 DDS input, decompress it, resize to 2048×2048, regenerate the complete 12-mip chain, compress to the target format, and save the DDS. The recorded operation flags confirm decompression, resize, mip generation, and compression for every all-stage case.

## Results

The ratios compare Rust with the historical C++ bethutil implementation. A ratio above 1× favors Rust in both columns.

| Workload | Historical C++ encoder | Source-error ratio (C++ / Rust) | Speed ratio (C++ / Rust) |
| --- | --- | ---: | ---: |
| BC1 opaque, 4K → 2K | DirectXTex CPU | 1.58× | 7.96× |
| BC3 varying-alpha, 4K → 2K | DirectXTex CPU | 1.24× | 9.90× |
| BC7 varying-alpha, 4K → 2K | DirectXTex D3D11 GPU | 1.34× | 17.26× |
| BC7 opaque, 4K → 2K | DirectXTex D3D11 GPU | 1.32× | 16.36× |
| BC4 heightmap, 4K → 2K | DirectXTex CPU | 12.51× | 5.70× |
| BC5 normal map, 4K → 2K | DirectXTex CPU | 3.50× | 3.41× |

Source-error ratio is the historical C++ full-chain RMSE divided by Rust full-chain RMSE against the same per-workload reference; the channels scored are those represented by the target format. The BC1/BC3 rows use the tuned Rust `Balanced` settings. BC7 uses `Fast`, while BC4/BC5 use `Quality`; these code paths are unchanged by the BC1/BC3 tuning. BC5's normal-vector angular comparison also favors Rust: mean error is 1.77× lower, RMS error 2.78× lower, and 95th-percentile error 2.20× lower.

The BC1/BC3 references are produced by running the same DDS input through the Rust pipeline to RGBA8 with matching dimensions and mip settings. BC7/BC4/BC5 use an uncompressed source-derived mip reference. Each C++/Rust pair uses the same reference; quality ratios are per-workload comparisons, not a cross-format perceptual ranking. The BC7/BC4/BC5 quality scoring was performed separately, and its output hashes match the Hestia timed outputs. The larger BC4 ratio is specific to the controlled heightmap fixture and should not be generalized to arbitrary assets.

## Method

- Hestia: Intel Core Ultra 7 265K, 20 logical CPUs, AMD Radeon RX 9060 XT; Wine 11.21 Staging, DXVK, Mesa RADV 26.3.2.
- Both builds are Release and target x86-64-v3. Rust uses 20 Rayon threads.
- 35 measured runs after 3 warmups. Process startup, Wine startup, and D3D11 device initialization are excluded.
- DirectXTex D3D11 GPU BC7 compression is required by the benchmark guard. DirectXTex CPU is used for BC1/BC3/BC4/BC5. The GPU is not credited for those formats.
- Rust BC1/BC3 use the tuned `Balanced` settings in this PR; the full-format run uses `Effort::Fast` for BC7 and `Effort::Quality` for BC1/BC3/BC4/BC5.
- BC1/BC3 rows are the 4K all-stages cases from the broader tuned corpus. The corpus report covers additional archived texture types; the 4K rows are deterministic throughput stress fixtures.

Raw full-suite timing samples and operation flags for BC7/BC4/BC5 are in [the full-format benchmark JSON](./full-bcn-hestia.json); the tuned BC1/BC3 timing and quality data are in [the filtered corpus JSON](./bc1-opaque-bc3-alpha-hestia.json). Per-mip source-quality measurements for BC7/BC4/BC5 are in [the quality JSON](./full-bcn-hestia-quality.json). See also [the tuned BC1/BC3 report](./bc1-opaque-bc3-alpha-hestia.md).
