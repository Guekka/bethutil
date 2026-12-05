# Basis Universal bc7f through bethutil's API

Run: 2026-12-04T22:02:22.334545+00:00

## Method

- Host: AMD Ryzen AI 9 HX PRO 370 w/ Radeon 890M (Linux-7.0.0-44-generic-x86_64-with-glibc2.44; 24 available threads).
- Build: Release; bethutil Rust default BC7 backend vs Basis Universal 2.50.0 bc7f benchmark path; 15 measured samples and 2 warm-ups per encoder/fixture.
- Each timed sample covers in-memory DDS load, the operation, and DDS serialization. File I/O, process startup, output decoding, and quality analysis are excluded.
- The Basis path calls the same internal `bc7f` packer as Basis Universal 2.50.0's DDS exporter, uses OpenMP across blocks, and reads the level from `BTU_BASIS_BC7F_LEVEL`.
- Quality is measured by decoding every output through the current Rust backend, then comparing pixels against the original RGBA8 fixture.

## Results

| Fixture | Rust texture-compressor Fast | Basis level 0 | Basis level 1 | Basis level 2 | DDS layout |
| --- | ---: | ---: | ---: | ---: | --- |
| 256-varying-alpha | 1.07 ms / 46.22 dB | 6.01 ms / 45.79 dB | 5.96 ms / 45.88 dB | 6.00 ms / 45.90 dB | same |
| 256-opaque | 0.71 ms / 48.39 dB | 5.99 ms / 49.05 dB | 5.99 ms / 49.14 dB | 5.99 ms / 49.40 dB | same |
| 1024-varying-alpha | 9.32 ms / 52.73 dB | 10.42 ms / 52.09 dB | 18.31 ms / 52.29 dB | 17.47 ms / 52.29 dB | same |
| 1024-opaque | 8.83 ms / 53.97 dB | 10.16 ms / 52.03 dB | 14.74 ms / 52.56 dB | 26.93 ms / 53.77 dB | same |

All outputs use the same BC7 DDS layout. `bc7f` creates valid blocks and retains the input dimensions and mip count; compressed payload bytes differ as expected between encoders.

The direct codec-only measurements, including Intel, `ctt-bc7enc-rdo`, and `texture-compressor` effort settings, are in [bc7-encoder-sweep.md](./bc7-encoder-sweep.md). The Mipple effort comparison is in [bc7-backend-comparison.md](./bc7-backend-comparison.md).

Raw measurements: [bc7f-api-comparison.json](bc7f-api-comparison.json).
