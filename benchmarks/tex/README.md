# Texture tests and benchmarks

`rust/btu_tex` is now the sole implementation of bethutil texture operations. It uses `texture-compressor` for BCn encoding and `image_dds` for DDS decoding. The crate dependency tree has no native C/C++ encoder or `cc` build dependency. The old C++ texture API, Crunch dependency, and C++ benchmark runners have been removed.

The other Rust crates found under Crunch-related names do not replace the encoder: `crnlib` decodes `.crn` files, while `bc-crunch` losslessly packs already-encoded BC blocks. `texture-compressor` performs the lossy BCn encoding needed here.

The Rust loader currently accepts DDS and TGA. The former Crunch loader could also read `.crn` containers and additional image types; there are no `.crn` fixtures in this repository, and that input path is not carried over. If your own assets include `.crn`, it needs a Rust importer before deleting the old C++ path from your application.

`rsm-bsa` still pulls DirectXTex transitively to parse DDS payloads stored in BTDX archives. The bethutil texture crate does not use it; removing that dependency would require changing or replacing the separate BSA library.

## Crunch quality check

The legacy Crunch BC1 and BC3 outputs are retained as golden fixtures in `data/crunch_compress_dxt1.7z` and `data/crunch_compress_dxt5.7z`. The Rust integration test decodes both the source and output with the same decoder, then compares normalized RGBA MSE against the source:

| Fixture | Rust MSE | Crunch MSE | Rust / Crunch MSE |
| --- | ---: | ---: | ---: |
| 512² BC1 (`rock.dds`) | 0.00006273 | 0.00007124 | 0.88050 |
| 512² BC3 (`rock_n.dds`) | 0.00234419 | 0.00234164 | 1.00109 |

Rust is 12.0% lower in MSE on the BC1 fixture and 0.11% higher on BC3. These two archived fixtures show close quality parity; they are not a broad image-quality study. The same test also checks that the Rust resize and mip-generation paths remain within the existing Crunch golden-output tolerance.

The Rust fixture tests are included in CTest. CMake extracts the archived data and sets `BETHUTIL_TEX_TEST_DATA_DIR`. To run them directly, point that variable at a directory containing the extracted fixture folders:

```sh
BETHUTIL_TEX_TEST_DATA_DIR=/path/to/fixtures \
  cargo test --locked --manifest-path rust/btu_tex/Cargo.toml
```

## Current Rust pipeline benchmark

The `texture_api_bench` and `texture_optimize_bench` targets build Rust examples. The latter runs `compute_texture_steps()` and `optimize_texture()` directly in the Rust crate. The DirectXTex GPU runner compares that Rust pipeline with Microsoft's `texconv` CLI under Wine; it is a separate CLI comparison, not a reproduction of bethutil's former C++ pipeline.

```sh
cmake --build build --target texture_api_bench_build texture_optimize_bench_build

python3 benchmarks/tex/compare_optimize_directxtex_gpu.py \
  --rust-bench build/benchmarks/tex/texture_optimize_bench \
  --api-bench build/benchmarks/tex/texture_api_bench \
  --texconv /path/to/texconv.exe \
  --wine wine \
  --runs 35 --warmups 3 --directx-single-runs 5 \
  --directx-batch-runs 3 --batch-files 8 --threads 24 \
  --out benchmarks/tex/results/optimize-rust-vs-directxtex-gpu.json
```

The runner creates deterministic 4096² RGBA fixtures, encodes one-mip BC7 inputs, then compares the full Rust optimization pipeline with DirectXTex GPU output. It records DirectCompute adapter confirmation and uses `texconv`'s processing time so Wine startup is excluded. Its generated PSNR compares pipeline outputs, not quality against the original uncompressed image.

The [Rust migration baseline comparison](./results/optimize-rust-vs-historical-directxtex-gpu.md) uses the C++ bethutil implementation from commit `10e9f468aae8a7e1d443d069d5ae8a4f2b6c6563` with DirectXTex GPU compression. The [early micro-stack comparison](./results/optimize-rust-micro-vs-historical-directxtex-gpu.md) is a later two-workload rerun. Both benchmark runner sources were removed with the C++ texture code; the reports and raw data remain as historical measurements.

The latest [micro-optimization evaluation](./results/optimize-micro-optimization-evaluation.md) compares the pre-optimization Rust pipeline with the current Rust code across BC7, BC5, BC4, multi-mip, and no-op workloads. It also reruns the historical C++ bethutil benchmark with DirectXTex GPU compression on three BC7 workloads. Wine startup and Direct3D device initialization are excluded from measured samples. Use that evaluation for current timings; the two reports above are earlier runs.

## Archived comparisons

The BC7/Mipple, Basis `bc7f`, and earlier C++ API comparisons in `results/` are historical measurements from before this cleanup. Their C++ benchmark runners are no longer in the repository. The raw JSON and reports are retained for context, but their performance numbers should not be read as measurements of the current Rust API.

`texture_ops_bench.py` remains a standalone comparison of external DirectXTex, Basis Universal, and Mipple command-line tools. It is not part of bethutil's Rust implementation or build.
