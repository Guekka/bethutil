# Mipple BC7 performance diagnosis

Run: 2026-12-04T20:26:05.369511+00:00

## Method

- Host: AMD Ryzen AI 9 HX PRO 370 w/ Radeon 890M (Linux-7.0.0-44-generic-x86_64-with-glibc2.44; 24 available threads).
- Build: Release; bethutil-tex-rs default backend vs Mipple backend; 24 Rayon threads.
- Samples: 5 measured, 1 warmup per case.
- Each timed sample covers in-memory DDS load, the API operation, and DDS serialization; input/output file I/O and process launch are excluded.
- The harness reports load, operation, and save phase medians. Mipple additionally reports source extraction, conversion to `Surface`, `pipeline::encode`, the encoder's own base-encode timer, and output copying.
- Mipple runs CPU-only with RDO off and mip generation off, matching the existing bethutil integration. Quality is measured after decoding every BC7 output with the same default Rust decoder.

The integration defaults to effort 5. This diagnostic overrides the Mipple effort per process and leaves the default Rust encoder unchanged.

## Findings

- **DDS roundtrip is negligible.** Mipple's 1024² roundtrip-only load plus save is 1.16 ms; the effort-5 BC7 call takes 1060.791 ms. The BC7 run's own load and save phases total 1.333 ms (0.13% of its end-to-end time).
- **Alpha dispatch explains the main gap.** The varying-alpha image has 65,534/65,536 blocks with a channel below 255. Its RGB bytes match the opaque image exactly. At effort 5 Mipple takes 1060.791 ms on the varying-alpha image and 6.684 ms on the opaque one (159× difference); on the opaque image, Mipple is 9.3× faster than Rust's 62.128 ms.
- **The Mipple base encoder does the work.** For varying-alpha effort 5, its base-encode timer is 1055.477 ms (99.5% of total); source extraction, `Surface` construction, and compressed-byte append together take 2.814 ms. Process CPU is 22.30 s for 1.061 s wall, about 21.0 cores busy on average.
- **A lower Mipple effort changes the tradeoff sharply.** On this 1024² alpha input, effort 1 takes 17.873 ms, 3.5× faster than Rust, and scores 52.74 dB vs Rust's 52.51 dB. Effort 2 takes 537.807 ms at 53.50 dB; effort 5 takes 1060.791 ms at 53.50 dB. Efforts 3–9 enter the same scalar effort-3 search for alpha blocks, so later effort numbers do not select Mipple's opaque fast-path search tiers for those blocks.
- **This does not contradict Mipple's published BC7 results.** Mipple's [v0.9.102 benchmark notes](https://github.com/Azazel-Labs/mipple/blob/v0.9.102/docs/BENCHMARKS.md) compare raw base-encoder quality/time on the first six Kodak images, pinned to one performance core (effort 8 reaches 46.10 dB in 9.36 s vs bc7e u6 at 46.08 dB in 11.30 s), then separately report rate-distortion results with RDO and Zstd/Deflate. Those Kodak/base-encoder results exercise Mipple's opaque SIMD path. Here, almost every block falls back to scalar alpha encoding, and bethutil sets RDO to zero, so it is not measuring the same mode or objective.
- **GPU mode is not the cause for this alpha-heavy input.** Bethutil builds Mipple with GPU features disabled and sets `GpuMode::Off`. Mipple's GPU BC7 path also sends blocks with alpha back to the CPU scalar encoder; with only two opaque blocks in this fixture, enabling that kernel could not remove the dominant work.

## Results

### 256-varying-alpha

Inputs: 256×256, 4096/4096 BC7 blocks contain alpha below 255. Opaque and varying-alpha fixtures have identical RGB bytes: True.

Roundtrip-only control, milliseconds (`wall / load / no-op / save`):

| Backend | Wall | Load | No-op | Save |
| --- | ---: | ---: | ---: | ---: |
| rust-default | 0.042 | 0.017 | 0.000 | 0.025 |
| mipple | 0.043 | 0.016 | 0.000 | 0.027 |

BC7 encode, milliseconds (`wall / load / convert / save`):

| Backend / effort | Wall | CPU | Load | Convert | Save | Mipple pipeline | Base encode | RGBA extract | Surface build | Output append | RMSE | PSNR | Mipple vs Rust |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Rust default | 5.591 | 5.592 | 0.067 | 5.490 | 0.012 | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 | 1.2554 | 46.16 dB | baseline |
| Mipple 0 | 0.810 | 8.433 | 0.040 | 0.740 | 0.012 | 0.543 | 0.526 | 0.128 | 0.022 | 0.004 | 1.2697 | 46.06 dB | 6.90× faster |
| Mipple 1 | 16.525 | 210.428 | 0.061 | 16.437 | 0.017 | 16.212 | 16.182 | 0.146 | 0.022 | 0.005 | 1.2091 | 46.48 dB | 2.96× slower |
| Mipple 2 | 42.322 | 551.923 | 0.061 | 42.237 | 0.019 | 42.008 | 41.980 | 0.150 | 0.022 | 0.005 | 0.9988 | 48.14 dB | 7.57× slower |
| Mipple 3 | 88.047 | 1116.711 | 0.071 | 87.947 | 0.022 | 87.662 | 87.615 | 0.149 | 0.016 | 0.007 | 0.9988 | 48.14 dB | 15.75× slower |
| Mipple 4 | 87.979 | 1133.578 | 0.059 | 87.872 | 0.021 | 87.470 | 87.437 | 0.109 | 0.016 | 0.006 | 0.9988 | 48.14 dB | 15.74× slower |
| Mipple 5 | 86.593 | 1149.763 | 0.070 | 86.497 | 0.020 | 86.221 | 86.180 | 0.173 | 0.022 | 0.006 | 0.9988 | 48.14 dB | 15.49× slower |
| Mipple 6 | 87.159 | 1096.375 | 0.076 | 87.083 | 0.019 | 86.881 | 86.843 | 0.149 | 0.022 | 0.005 | 0.9988 | 48.14 dB | 15.59× slower |
| Mipple 7 | 86.559 | 1112.029 | 0.070 | 86.460 | 0.022 | 86.216 | 86.181 | 0.147 | 0.024 | 0.006 | 0.9988 | 48.14 dB | 15.48× slower |
| Mipple 8 | 89.913 | 1204.058 | 0.093 | 89.785 | 0.018 | 89.425 | 89.369 | 0.273 | 0.044 | 0.005 | 0.9988 | 48.14 dB | 16.08× slower |

### 256-opaque

Inputs: 256×256, 0/4096 BC7 blocks contain alpha below 255. Opaque and varying-alpha fixtures have identical RGB bytes: True.

Roundtrip-only control, milliseconds (`wall / load / no-op / save`):

| Backend | Wall | Load | No-op | Save |
| --- | ---: | ---: | ---: | ---: |
| rust-default | 0.040 | 0.015 | 0.000 | 0.024 |
| mipple | 0.041 | 0.015 | 0.000 | 0.025 |

BC7 encode, milliseconds (`wall / load / convert / save`):

| Backend / effort | Wall | CPU | Load | Convert | Save | Mipple pipeline | Base encode | RGBA extract | Surface build | Output append | RMSE | PSNR | Mipple vs Rust |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Rust default | 3.642 | 3.643 | 0.048 | 3.591 | 0.007 | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 | 1.1375 | 47.01 dB | baseline |
| Mipple 0 | 0.491 | 2.706 | 0.041 | 0.415 | 0.010 | 0.198 | 0.184 | 0.136 | 0.022 | 0.003 | 1.1426 | 46.97 dB | 7.42× faster |
| Mipple 1 | 0.447 | 2.533 | 0.042 | 0.389 | 0.012 | 0.201 | 0.184 | 0.128 | 0.022 | 0.003 | 1.1426 | 46.97 dB | 8.15× faster |
| Mipple 2 | 0.484 | 3.382 | 0.051 | 0.426 | 0.013 | 0.243 | 0.223 | 0.138 | 0.022 | 0.004 | 1.0994 | 47.31 dB | 7.52× faster |
| Mipple 3 | 0.704 | 6.150 | 0.043 | 0.622 | 0.011 | 0.456 | 0.416 | 0.127 | 0.022 | 0.003 | 0.9391 | 48.68 dB | 5.17× faster |
| Mipple 4 | 1.083 | 12.996 | 0.049 | 1.029 | 0.013 | 0.841 | 0.817 | 0.135 | 0.022 | 0.003 | 0.8785 | 49.26 dB | 3.36× faster |
| Mipple 5 | 1.187 | 11.717 | 0.050 | 1.138 | 0.009 | 0.956 | 0.945 | 0.135 | 0.022 | 0.003 | 0.8781 | 49.26 dB | 3.07× faster |
| Mipple 6 | 3.478 | 34.487 | 0.059 | 3.391 | 0.017 | 3.122 | 3.099 | 0.144 | 0.022 | 0.004 | 0.7926 | 50.15 dB | 1.05× faster |
| Mipple 7 | 3.359 | 39.788 | 0.047 | 3.298 | 0.013 | 3.107 | 3.094 | 0.141 | 0.022 | 0.003 | 0.7924 | 50.15 dB | 1.08× faster |
| Mipple 8 | 8.536 | 99.465 | 0.037 | 8.457 | 0.008 | 8.228 | 8.202 | 0.098 | 0.016 | 0.003 | 0.7790 | 50.30 dB | 2.34× slower |

### 1024-varying-alpha

Inputs: 1024×1024, 65534/65536 BC7 blocks contain alpha below 255. Opaque and varying-alpha fixtures have identical RGB bytes: True.

Roundtrip-only control, milliseconds (`wall / load / no-op / save`):

| Backend | Wall | Load | No-op | Save |
| --- | ---: | ---: | ---: | ---: |
| rust-default | 1.206 | 0.441 | 0.000 | 0.758 |
| mipple | 1.184 | 0.433 | 0.000 | 0.731 |

BC7 encode, milliseconds (`wall / load / convert / save`):

| Backend / effort | Wall | CPU | Load | Convert | Save | Mipple pipeline | Base encode | RGBA extract | Surface build | Output append | RMSE | PSNR | Mipple vs Rust |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Rust default | 62.128 | 62.126 | 1.399 | 60.420 | 0.240 | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 | 0.6037 | 52.51 dB | baseline |
| Mipple 0 | 9.267 | 117.229 | 1.079 | 7.965 | 0.161 | 5.379 | 5.355 | 1.750 | 0.260 | 0.058 | 0.6073 | 52.46 dB | 6.70× faster |
| Mipple 1 | 17.873 | 298.773 | 0.990 | 16.731 | 0.158 | 14.252 | 14.218 | 1.709 | 0.255 | 0.064 | 0.5881 | 52.74 dB | 3.48× faster |
| Mipple 2 | 537.807 | 11768.540 | 0.994 | 536.343 | 0.153 | 533.448 | 533.406 | 1.803 | 0.255 | 0.061 | 0.5391 | 53.50 dB | 8.66× slower |
| Mipple 3 | 1020.381 | 22131.836 | 1.014 | 1019.242 | 0.158 | 1016.688 | 1016.660 | 1.707 | 0.257 | 0.076 | 0.5389 | 53.50 dB | 16.42× slower |
| Mipple 4 | 1038.793 | 22350.035 | 0.998 | 1037.679 | 0.148 | 1034.897 | 1034.852 | 1.802 | 0.238 | 0.071 | 0.5389 | 53.50 dB | 16.72× slower |
| Mipple 5 | 1060.791 | 22303.383 | 1.145 | 1059.448 | 0.188 | 1055.520 | 1055.477 | 2.402 | 0.348 | 0.064 | 0.5389 | 53.50 dB | 17.07× slower |
| Mipple 6 | 1053.154 | 22035.580 | 1.085 | 1051.942 | 0.183 | 1048.162 | 1048.115 | 2.426 | 0.349 | 0.066 | 0.5389 | 53.50 dB | 16.95× slower |
| Mipple 7 | 1026.574 | 21803.253 | 1.197 | 1025.242 | 0.145 | 1021.287 | 1021.234 | 2.481 | 0.358 | 0.061 | 0.5389 | 53.50 dB | 16.52× slower |
| Mipple 8 | 1026.580 | 22506.811 | 1.074 | 1025.418 | 0.154 | 1022.986 | 1022.924 | 1.730 | 0.246 | 0.057 | 0.5389 | 53.50 dB | 16.52× slower |

### 1024-opaque

Inputs: 1024×1024, 0/65536 BC7 blocks contain alpha below 255. Opaque and varying-alpha fixtures have identical RGB bytes: True.

Roundtrip-only control, milliseconds (`wall / load / no-op / save`):

| Backend | Wall | Load | No-op | Save |
| --- | ---: | ---: | ---: | ---: |
| rust-default | 1.166 | 0.430 | 0.000 | 0.715 |
| mipple | 1.263 | 0.453 | 0.000 | 0.824 |

BC7 encode, milliseconds (`wall / load / convert / save`):

| Backend / effort | Wall | CPU | Load | Convert | Save | Mipple pipeline | Base encode | RGBA extract | Surface build | Output append | RMSE | PSNR | Mipple vs Rust |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Rust default | 61.494 | 61.497 | 1.405 | 60.015 | 0.246 | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 | 0.5582 | 53.20 dB | baseline |
| Mipple 0 | 4.186 | 12.360 | 0.872 | 3.092 | 0.208 | 0.548 | 0.514 | 1.661 | 0.271 | 0.058 | 0.5759 | 52.92 dB | 14.69× faster |
| Mipple 1 | 4.266 | 11.543 | 0.894 | 2.926 | 0.167 | 0.435 | 0.399 | 1.682 | 0.251 | 0.070 | 0.5759 | 52.92 dB | 14.42× faster |
| Mipple 2 | 3.843 | 11.883 | 0.851 | 2.674 | 0.188 | 0.440 | 0.420 | 1.657 | 0.246 | 0.047 | 0.5690 | 53.03 dB | 16.00× faster |
| Mipple 3 | 6.330 | 25.685 | 1.105 | 4.772 | 0.160 | 1.239 | 1.193 | 2.425 | 0.372 | 0.055 | 0.5689 | 53.03 dB | 9.72× faster |
| Mipple 4 | 6.826 | 37.097 | 1.264 | 5.251 | 0.177 | 1.786 | 1.765 | 2.495 | 0.345 | 0.058 | 0.5687 | 53.03 dB | 9.01× faster |
| Mipple 5 | 6.684 | 36.963 | 1.200 | 5.140 | 0.170 | 1.927 | 1.885 | 2.000 | 0.253 | 0.061 | 0.5684 | 53.04 dB | 9.20× faster |
| Mipple 6 | 8.511 | 82.937 | 1.308 | 6.987 | 0.183 | 4.299 | 4.222 | 1.756 | 0.249 | 0.066 | 0.5661 | 53.07 dB | 7.23× faster |
| Mipple 7 | 9.315 | 105.511 | 1.014 | 8.068 | 0.180 | 5.279 | 5.239 | 1.840 | 0.250 | 0.070 | 0.5661 | 53.07 dB | 6.60× faster |
| Mipple 8 | 13.554 | 176.496 | 1.007 | 12.298 | 0.154 | 9.842 | 9.809 | 1.732 | 0.246 | 0.067 | 0.5661 | 53.07 dB | 4.54× faster |

## Reading the result

The roundtrip rows show the maximum time available to attribute to DDS parsing and serialization for each input. For each BC7 row, those same load/save costs appear as separately timed phases. The Mipple internal timers identify how much of `convert` reaches its encoder and how much is spent preparing pixels or copying blocks.

Mipple's per-block profile is a wall-clock stage breakdown; `std::clock()` in the outer harness reports aggregate process CPU and can exceed wall time when Rayon uses multiple cores. The integration currently forces Mipple's GPU mode off, so these results cover CPU execution only.

Source observations for Mipple 0.9.102: `bc7::fast::encode_surface` calls the SIMD encoder across each block span, then overwrites non-opaque blocks with scalar `bc7::encode`. The scalar encoder clamps effort to 3. Mipple's GPU BC7 implementation also re-encodes alpha blocks on the CPU. The 1024² opaque effort-5 base pass takes about 2 ms, so the extra SIMD pass alone cannot explain the roughly 1.05 s alpha encode; scalar alpha search dominates. The profile does not isolate those sub-stages directly.

Fixture limits apply: these are smooth deterministic RGBA patterns with small seeded RGB noise, and the varying alpha pattern has nearly every block non-opaque. Real textures with mostly opaque blocks, binary cutouts, or different alpha coverage may land elsewhere in the speed/quality curve.
