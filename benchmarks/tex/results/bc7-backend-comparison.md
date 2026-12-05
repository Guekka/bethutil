# BC7 backend comparison: texture-compressor Fast vs Mipple

Run: 2026-12-04T21:59:18.343753+00:00

## Method

- Host: AMD Ryzen AI 9 HX PRO 370 w/ Radeon 890M (Linux-7.0.0-44-generic-x86_64-with-glibc2.44; 24 available threads).
- Build: Release; bethutil-tex-rs default BC7 backend (texture-compressor Fast) vs Mipple BC7 backend; 24 Rayon threads.
- Samples: 5 measured, 1 warmup per case.
- Each timed sample covers in-memory DDS load, the API operation, and DDS serialization; input/output file I/O and process launch are excluded.
- The harness reports load, operation, and save phase medians. Mipple additionally reports source extraction, conversion to `Surface`, `pipeline::encode`, the encoder's own base-encode timer, and output copying.
- Mipple runs CPU-only with RDO off and mip generation off, matching the existing bethutil integration. Quality is measured after decoding every BC7 output with the same default Rust decoder.

The default Rust BC7 path uses `texture-compressor` 0.2.4 with its parallel `Fast` preset. The Mipple integration defaults to effort 5; this diagnostic overrides that effort per process.

## Findings

- **DDS roundtrip is negligible.** Mipple's 1024² roundtrip-only load plus save is 0.79 ms; the effort-5 BC7 call takes 1019.894 ms. The BC7 run's own load and save phases total 1.202 ms (0.12% of its end-to-end time).
- **Alpha dispatch explains the main gap.** The varying-alpha image has 65,534/65,536 blocks with a channel below 255. Its RGB bytes match the opaque image exactly. At effort 5 Mipple takes 1019.894 ms on the varying-alpha image and 7.327 ms on the opaque one (139× difference). On opaque input, Mipple effort 5 is 1.03× slower versus texture-compressor Fast (7.084 ms, 53.97 dB); Mipple scores 53.04 dB.
- **The Mipple base encoder does the work.** For varying-alpha effort 5, its base-encode timer is 1016.292 ms (99.6% of total); source extraction, `Surface` construction, and compressed-byte append together take 1.997 ms. Process CPU is 22.35 s for 1.020 s wall, about 21.9 cores busy on average.
- **Mipple's alpha quality/speed tradeoff does not beat the current encoder.** On this 1024² input, effort 0 takes 9.843 ms (1.25× slower) and scores 52.46 dB versus texture-compressor Fast at 7.864 ms and 52.73 dB. Effort 1 takes 18.378 ms (2.34× slower) for 52.74 dB. Effort 2 takes 524.470 ms for 53.50 dB; effort 5 takes 1019.894 ms at the same quality. Efforts 3–9 enter the same scalar effort-3 search for alpha blocks, so later effort numbers do not select Mipple's opaque fast-path search tiers for those blocks.
- **Opaque input favors Mipple's speed but not its quality here.** Effort 3 takes 5.150 ms (1.38× faster) and scores 53.03 dB; texture-compressor Fast takes 7.084 ms at 53.97 dB. Mipple efforts 0–4 are faster in this case; all tested efforts score below the current Rust output.
- **This does not contradict Mipple's published BC7 results.** Mipple's [v0.9.102 benchmark notes](https://github.com/Azazel-Labs/mipple/blob/v0.9.102/docs/BENCHMARKS.md) compare raw base-encoder quality/time on the first six Kodak images, pinned to one performance core (effort 8 reaches 46.10 dB in 9.36 s vs bc7e u6 at 46.08 dB in 11.30 s), then separately report rate-distortion results with RDO and Zstd/Deflate. Those Kodak/base-encoder results exercise Mipple's opaque SIMD path. Here, almost every block falls back to scalar alpha encoding, and bethutil sets RDO to zero, so it is not measuring the same mode or objective.
- **GPU mode is not the cause for this alpha-heavy input.** Bethutil builds Mipple with GPU features disabled and sets `GpuMode::Off`. Mipple's GPU BC7 path also sends blocks with alpha back to the CPU scalar encoder; with only two opaque blocks in this fixture, enabling that kernel could not remove the dominant work.

## Results

### 256-varying-alpha

Inputs: 256×256, 4096/4096 BC7 blocks contain alpha below 255. Opaque and varying-alpha fixtures have identical RGB bytes: True.

Roundtrip-only control, milliseconds (`wall / load / no-op / save`):

| Backend | Wall | Load | No-op | Save |
| --- | ---: | ---: | ---: | ---: |
| rust-default | 0.040 | 0.015 | 0.000 | 0.024 |
| mipple | 0.040 | 0.015 | 0.000 | 0.024 |

BC7 encode, milliseconds (`wall / load / convert / save`):

| Backend / effort | Wall | CPU | Load | Convert | Save | Mipple pipeline | Base encode | RGBA extract | Surface build | Output append | RMSE | PSNR | Mipple vs Rust Fast |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Rust texture-compressor Fast | 0.815 | 9.697 | 0.106 | 0.714 | 0.009 | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 | 1.2467 | 46.22 dB | baseline |
| Mipple 0 | 0.848 | 8.158 | 0.042 | 0.792 | 0.013 | 0.608 | 0.595 | 0.136 | 0.022 | 0.003 | 1.2697 | 46.06 dB | 1.04× slower |
| Mipple 1 | 16.740 | 203.753 | 0.058 | 16.659 | 0.017 | 16.437 | 16.409 | 0.150 | 0.023 | 0.005 | 1.2091 | 46.48 dB | 20.53× slower |
| Mipple 2 | 41.168 | 519.150 | 0.065 | 41.081 | 0.018 | 40.849 | 40.799 | 0.148 | 0.023 | 0.005 | 0.9988 | 48.14 dB | 50.49× slower |
| Mipple 3 | 88.405 | 1182.033 | 0.069 | 88.311 | 0.019 | 88.038 | 87.987 | 0.151 | 0.023 | 0.006 | 0.9988 | 48.14 dB | 108.42× slower |
| Mipple 4 | 84.715 | 1099.004 | 0.053 | 84.637 | 0.015 | 84.415 | 84.372 | 0.106 | 0.016 | 0.005 | 0.9988 | 48.14 dB | 103.89× slower |
| Mipple 5 | 85.503 | 1140.209 | 0.093 | 85.391 | 0.017 | 85.021 | 84.984 | 0.163 | 0.023 | 0.006 | 0.9988 | 48.14 dB | 104.86× slower |
| Mipple 6 | 84.978 | 1101.313 | 0.114 | 84.828 | 0.019 | 84.401 | 84.335 | 0.153 | 0.023 | 0.006 | 0.9988 | 48.14 dB | 104.22× slower |
| Mipple 7 | 87.934 | 1115.886 | 0.061 | 87.815 | 0.020 | 87.553 | 87.516 | 0.106 | 0.015 | 0.006 | 0.9988 | 48.14 dB | 107.84× slower |
| Mipple 8 | 90.400 | 1126.054 | 0.102 | 90.306 | 0.023 | 90.045 | 89.995 | 0.162 | 0.023 | 0.006 | 0.9988 | 48.14 dB | 110.87× slower |

### 256-opaque

Inputs: 256×256, 0/4096 BC7 blocks contain alpha below 255. Opaque and varying-alpha fixtures have identical RGB bytes: True.

Roundtrip-only control, milliseconds (`wall / load / no-op / save`):

| Backend | Wall | Load | No-op | Save |
| --- | ---: | ---: | ---: | ---: |
| rust-default | 0.041 | 0.015 | 0.000 | 0.024 |
| mipple | 0.040 | 0.015 | 0.000 | 0.025 |

BC7 encode, milliseconds (`wall / load / convert / save`):

| Backend / effort | Wall | CPU | Load | Convert | Save | Mipple pipeline | Base encode | RGBA extract | Surface build | Output append | RMSE | PSNR | Mipple vs Rust Fast |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Rust texture-compressor Fast | 0.599 | 8.093 | 0.067 | 0.493 | 0.007 | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 | 0.9701 | 48.39 dB | baseline |
| Mipple 0 | 0.430 | 2.658 | 0.049 | 0.371 | 0.012 | 0.141 | 0.127 | 0.137 | 0.023 | 0.004 | 1.1426 | 46.97 dB | 1.39× faster |
| Mipple 1 | 0.549 | 2.413 | 0.057 | 0.459 | 0.010 | 0.233 | 0.170 | 0.144 | 0.022 | 0.003 | 1.1426 | 46.97 dB | 1.09× faster |
| Mipple 2 | 0.515 | 3.518 | 0.040 | 0.466 | 0.009 | 0.277 | 0.259 | 0.131 | 0.023 | 0.002 | 1.0994 | 47.31 dB | 1.16× faster |
| Mipple 3 | 0.700 | 6.740 | 0.043 | 0.646 | 0.012 | 0.447 | 0.434 | 0.141 | 0.022 | 0.002 | 0.9391 | 48.68 dB | 1.17× slower |
| Mipple 4 | 1.062 | 12.534 | 0.049 | 1.015 | 0.011 | 0.836 | 0.826 | 0.130 | 0.017 | 0.002 | 0.8785 | 49.26 dB | 1.77× slower |
| Mipple 5 | 1.052 | 11.828 | 0.042 | 0.991 | 0.014 | 0.846 | 0.832 | 0.088 | 0.014 | 0.004 | 0.8781 | 49.26 dB | 1.76× slower |
| Mipple 6 | 2.571 | 28.236 | 0.046 | 2.504 | 0.011 | 2.315 | 2.284 | 0.134 | 0.022 | 0.003 | 0.7926 | 50.15 dB | 4.29× slower |
| Mipple 7 | 3.933 | 42.948 | 0.036 | 3.892 | 0.013 | 3.758 | 3.740 | 0.086 | 0.015 | 0.004 | 0.7924 | 50.15 dB | 6.57× slower |
| Mipple 8 | 8.618 | 98.091 | 0.058 | 8.514 | 0.019 | 8.271 | 8.252 | 0.114 | 0.022 | 0.004 | 0.7790 | 50.30 dB | 14.39× slower |

### 1024-varying-alpha

Inputs: 1024×1024, 65534/65536 BC7 blocks contain alpha below 255. Opaque and varying-alpha fixtures have identical RGB bytes: True.

Roundtrip-only control, milliseconds (`wall / load / no-op / save`):

| Backend | Wall | Load | No-op | Save |
| --- | ---: | ---: | ---: | ---: |
| rust-default | 0.775 | 0.300 | 0.000 | 0.470 |
| mipple | 0.792 | 0.290 | 0.000 | 0.501 |

BC7 encode, milliseconds (`wall / load / convert / save`):

| Backend / effort | Wall | CPU | Load | Convert | Save | Mipple pipeline | Base encode | RGBA extract | Surface build | Output append | RMSE | PSNR | Mipple vs Rust Fast |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Rust texture-compressor Fast | 7.864 | 107.387 | 1.917 | 5.532 | 0.304 | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 | 0.5890 | 52.73 dB | baseline |
| Mipple 0 | 9.843 | 116.888 | 1.158 | 8.539 | 0.170 | 5.599 | 5.557 | 1.781 | 0.274 | 0.056 | 0.6073 | 52.46 dB | 1.25× slower |
| Mipple 1 | 18.378 | 293.318 | 1.189 | 17.020 | 0.168 | 14.395 | 14.365 | 1.791 | 0.239 | 0.072 | 0.5881 | 52.74 dB | 2.34× slower |
| Mipple 2 | 524.470 | 11696.522 | 1.085 | 523.188 | 0.194 | 520.318 | 520.285 | 1.785 | 0.251 | 0.067 | 0.5391 | 53.50 dB | 66.69× slower |
| Mipple 3 | 1057.857 | 22344.868 | 1.223 | 1056.745 | 0.162 | 1054.011 | 1053.972 | 2.479 | 0.359 | 0.068 | 0.5389 | 53.50 dB | 134.52× slower |
| Mipple 4 | 1025.653 | 22399.045 | 1.123 | 1024.178 | 0.168 | 1020.189 | 1020.133 | 2.447 | 0.371 | 0.067 | 0.5389 | 53.50 dB | 130.42× slower |
| Mipple 5 | 1019.894 | 22353.422 | 1.005 | 1018.688 | 0.197 | 1016.350 | 1016.292 | 1.668 | 0.258 | 0.071 | 0.5389 | 53.50 dB | 129.69× slower |
| Mipple 6 | 1061.346 | 22189.602 | 1.357 | 1059.778 | 0.164 | 1055.788 | 1055.728 | 2.562 | 0.363 | 0.083 | 0.5389 | 53.50 dB | 134.96× slower |
| Mipple 7 | 1032.206 | 22396.455 | 1.027 | 1031.177 | 0.151 | 1028.683 | 1028.622 | 1.712 | 0.232 | 0.067 | 0.5389 | 53.50 dB | 131.25× slower |
| Mipple 8 | 1038.744 | 22594.495 | 1.259 | 1037.602 | 0.171 | 1035.110 | 1035.074 | 2.442 | 0.376 | 0.071 | 0.5389 | 53.50 dB | 132.09× slower |

### 1024-opaque

Inputs: 1024×1024, 0/65536 BC7 blocks contain alpha below 255. Opaque and varying-alpha fixtures have identical RGB bytes: True.

Roundtrip-only control, milliseconds (`wall / load / no-op / save`):

| Backend | Wall | Load | No-op | Save |
| --- | ---: | ---: | ---: | ---: |
| rust-default | 1.433 | 0.522 | 0.001 | 0.895 |
| mipple | 1.364 | 0.526 | 0.001 | 0.845 |

BC7 encode, milliseconds (`wall / load / convert / save`):

| Backend / effort | Wall | CPU | Load | Convert | Save | Mipple pipeline | Base encode | RGBA extract | Surface build | Output append | RMSE | PSNR | Mipple vs Rust Fast |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Rust texture-compressor Fast | 7.084 | 96.416 | 1.773 | 4.956 | 0.319 | 0.000 | 0.000 | 0.000 | 0.000 | 0.000 | 0.5104 | 53.97 dB | baseline |
| Mipple 0 | 4.238 | 10.825 | 1.069 | 2.913 | 0.214 | 0.466 | 0.447 | 1.713 | 0.254 | 0.051 | 0.5759 | 52.92 dB | 1.67× faster |
| Mipple 1 | 3.631 | 9.358 | 0.871 | 2.581 | 0.161 | 0.356 | 0.328 | 1.632 | 0.243 | 0.052 | 0.5759 | 52.92 dB | 1.95× faster |
| Mipple 2 | 4.169 | 13.653 | 1.012 | 3.006 | 0.167 | 0.546 | 0.516 | 1.643 | 0.243 | 0.040 | 0.5690 | 53.03 dB | 1.70× faster |
| Mipple 3 | 5.150 | 24.727 | 1.108 | 3.792 | 0.187 | 1.247 | 1.216 | 1.728 | 0.266 | 0.065 | 0.5689 | 53.03 dB | 1.38× faster |
| Mipple 4 | 6.301 | 36.802 | 1.093 | 5.007 | 0.175 | 1.991 | 1.967 | 1.710 | 0.256 | 0.054 | 0.5687 | 53.03 dB | 1.12× faster |
| Mipple 5 | 7.327 | 40.779 | 1.294 | 5.855 | 0.177 | 2.288 | 2.264 | 2.462 | 0.360 | 0.053 | 0.5684 | 53.04 dB | 1.03× slower |
| Mipple 6 | 8.157 | 81.289 | 1.111 | 6.893 | 0.173 | 4.115 | 4.086 | 2.004 | 0.242 | 0.070 | 0.5661 | 53.07 dB | 1.15× slower |
| Mipple 7 | 9.013 | 103.918 | 0.941 | 7.932 | 0.147 | 5.366 | 5.321 | 1.670 | 0.241 | 0.055 | 0.5661 | 53.07 dB | 1.27× slower |
| Mipple 8 | 13.198 | 176.628 | 1.075 | 11.951 | 0.175 | 9.379 | 9.337 | 1.747 | 0.253 | 0.059 | 0.5661 | 53.07 dB | 1.86× slower |

## Reading the result

The roundtrip rows show the maximum time available to attribute to DDS parsing and serialization for each input. For each BC7 row, those same load/save costs appear as separately timed phases. The Mipple internal timers identify how much of `convert` reaches its encoder and how much is spent preparing pixels or copying blocks.

Mipple's per-block profile is a wall-clock stage breakdown; `std::clock()` in the outer harness reports aggregate process CPU and can exceed wall time when Rayon uses multiple cores. The integration currently forces Mipple's GPU mode off, so these results cover CPU execution only.

Source observations for Mipple 0.9.102: `bc7::fast::encode_surface` calls the SIMD encoder across each block span, then overwrites non-opaque blocks with scalar `bc7::encode`. The scalar encoder clamps effort to 3. Mipple's GPU BC7 implementation also re-encodes alpha blocks on the CPU. The 1024² opaque effort-5 base pass takes about 2 ms, so the extra SIMD pass alone cannot explain the roughly 1.05 s alpha encode; scalar alpha search dominates. The profile does not isolate those sub-stages directly.

Fixture limits apply: these are smooth deterministic RGBA patterns with small seeded RGB noise, and the varying alpha pattern has nearly every block non-opaque. Real textures with mostly opaque blocks, binary cutouts, or different alpha coverage may land elsewhere in the speed/quality curve.
