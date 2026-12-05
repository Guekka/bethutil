# Texture operation benchmark

`texture_ops_bench.py` compares DirectXTex, Basis Universal, and Mipple on the operations relevant to `bethutil-tex`:

- 2× downsize with a 1024-pixel minimum, using R8 height-map data.
- Full R8 mip-chain generation.
- BC4 encoding with a full mip chain.
- DDS decoding to PNG for the top mip of each supplied DDS.

The runner uses only Python's standard library and writes machine-readable JSON. It records wall time, process CPU time, and the tool's own processing time when available. It runs warm-ups and repeated, interleaved measurements.

## Requirements

- Python 3.10 or newer.
- `texconv` from DirectXTex, `basisu`, and `mipple` executables.
- On Linux, Wine is needed to run Microsoft's `texconv.exe`. Native Windows runs use `texconv.exe` directly.

Pass a BC4 DDS as `--source-dds`. The script decodes its top mip once to R8, RGBA8, and a shared PNG before timing. These preparation steps are recorded separately and excluded from resize, mip, and BC4 encode timings. The R8 and RGBA8 source values are checked before benchmarking.

## Linux example

```sh
python3 benchmarks/tex/texture_ops_bench.py \
  --source-dds "/path/to/heightmap_bc4.dds" \
  --decode-dds "/path/to/heightmap_bc4.dds" "/path/to/albedo_bc7.dds" \
  --texconv "/path/to/texconv.exe" \
  --basisu "/path/to/basisu" \
  --mipple "/path/to/mipple" \
  --wine "/usr/bin/wine" \
  --runs 5 --warmups 1 \
  --out "texture-operations.json"
```

## Windows example

```powershell
py -3 benchmarks/tex/texture_ops_bench.py `
  --source-dds "D:\textures\heightmap_bc4.dds" `
  --decode-dds "D:\textures\heightmap_bc4.dds" "D:\textures\albedo_bc7.dds" `
  --texconv "C:\tools\texconv.exe" `
  --basisu "C:\tools\basisu.exe" `
  --mipple "C:\tools\mipple.exe" `
  --runs 5 --warmups 1 `
  --out "texture-operations.json"
```

Use `--threads N` to cap Mipple and Basis. DirectXTex uses its default worker pool. The benchmark includes both DirectXTex's default filter (matching the current `bethutil-tex` call) and an explicit box filter, which matches Basis's box resampler. Mipple does not expose standalone resize or uncompressed mip-generation commands, so it appears in the complete BC4 mip-chain encode comparison only.

The Basis DDS unpack row is reported separately: `basisu -unpack` emits every input mip in multiple target variants, so that workload is not comparable to decoding one PNG. The JSON also includes output dimensions, mip counts, output sizes, R8 pixel comparisons, and BC4 level-0 quality scores.

For DirectXTex running through Wine, use its reported processing time or process CPU time to compare compute work; wall time includes Wine startup. The resize/mip/BC4 rows force the CPU path. The [BC7 DirectCompute comparison under Wine](./results/rust-fast-vs-directxtex-gpu.md) verifies the Radeon 890M adapter and compares DirectXTex's default and quick GPU search modes with Rust Fast.

## Bethutil Rust API comparison

The earlier [full Rust vs Mipple report](./results/rust-vs-mipple-api.md) predates the current BC7 encoder and should not be used for current BC7 timings. The refreshed [BC7 backend comparison](./results/bc7-backend-comparison.md) compares the current Rust `texture-compressor` Fast path against Mipple through bethutil's C++ API, and includes the per-effort quality results. Its [JSON data](./results/bc7-backend-comparison.json) retains all timings and samples. The C++ API harness is [texture_api_bench.cpp](./texture_api_bench.cpp), and [compare_rust_mipple_api.py](./compare_rust_mipple_api.py) generates fixtures and checks DDS compatibility.

This compares two Release builds through the same C++ API: load an in-memory DDS, perform one operation, and serialize a DDS to memory. It covers R8/RG8/RGBA8 resize and mip generation, BC1–BC7 encode paths, and decode of both backends’ saved DDS outputs. BC2 and BC6H are included as fallback controls. File I/O and process startup are outside the timed interval.

### Historical C++ bethutil optimize() vs Rust, DirectXTex GPU only

The [historical C++ report](./results/optimize-rust-vs-historical-directxtex-gpu.md) is the end-to-end comparison: it runs bethutil's C++ functions from commit 10e9f468aae8a7e1d443d069d5ae8a4f2b6c6563 with DirectXTex D3D11 GPU compression. The temporary historical build fails if the GPU callback is unavailable, so no CPU BC7 fallback is measured. The [JSON data](./results/optimize-rust-vs-historical-directxtex-gpu.json) contains raw samples, phase timings, hashes, adapter confirmation, and same-decoder per-mip quality.

Apply the [GPU-only guard patch](./historical-gpu-only.patch) in that checkout before compiling; it fails compression if the D3D11 callback is unavailable. The benchmark code is [historical_optimize_bench.cpp](./historical_optimize_bench.cpp).

Build historical_optimize_bench.cpp in a separate checkout of that historical revision. The comparison runner copies app-local DXVK DLLs and the benchmark's adjacent runtime DLLs into a temporary Wine program directory, checks the exact adapter string, validates all four operations, and rejects unexpected DDS layouts.

```sh
cmake --build build --target texture_optimize_bench texture_api_bench

python3 benchmarks/tex/compare_optimize_historical_gpu.py \
  --rust-bench build/benchmarks/tex/texture_optimize_bench \
  --api-bench build/benchmarks/tex/texture_api_bench \
  --historical-bench /path/to/historical_optimize_bench.exe \
  --dxvk-dir /path/to/dxvk \
  --wine wine \
  --expected-adapter "AMD Radeon 890M Graphics (RADV STRIX1)" \
  --runs 35 --warmups 3 --threads 24 \
  --out benchmarks/tex/results/optimize-rust-vs-historical-directxtex-gpu.json
```

Omit --input-dir to generate deterministic 4096x4096 fixtures and single-mip BC7 inputs before timing. Pass the exact DXGI adapter name reported by DXVK for --expected-adapter.

### DirectXTex GPU via texconv CLI

This is a separate DirectXTex command-line comparison. It is not the historical bethutil C++ end-to-end result above.

`texture_optimize_bench` calls `compute_optimization_steps()` and `optimize()` on a one-mip 4096² BC7 DDS, using SSE settings with a 2048² resize target. This forces BC7 decompression, resize, full mip-chain generation, and BC7 recompression. Each Rust sample includes DDS load, optimization, and DDS save. `compare_optimize_directxtex_gpu.py` compares the same compressed input against `texconv -gpu 0 -w 2048 -h 2048 -m 0 -f BC7_UNORM`, including default and quick search. DirectXTex processing time is read from `--timing`; external Wine process wall times are retained in JSON but excluded from the comparison. The script validates that all four operations ran, confirms DirectCompute use and output layout, and records decoded Rust-vs-DirectXTex agreement for every mip.

```sh
cmake --build build --target texture_optimize_bench texture_api_bench

python3 benchmarks/tex/compare_optimize_directxtex_gpu.py \
  --rust-bench build/benchmarks/tex/texture_optimize_bench \
  --api-bench build/benchmarks/tex/texture_api_bench \
  --texconv /path/to/texconv.exe \
  --wine wine \
  --input-dir /path/to/4096-fixtures \
  --runs 35 --warmups 3 --directx-single-runs 5 \
  --directx-batch-runs 3 --batch-files 8 --threads 24 \
  --out benchmarks/tex/results/optimize-rust-vs-directxtex-gpu.json
```

The two RGBA8 fixtures are regenerated when `--input-dir` is omitted, then encoded once to one-mip BC7 inputs before timing. Set `--resize-width` and `--resize-height` to the same value to choose another square target; both backends receive the same dimensions. See the [full-pipeline results](./results/optimize-rust-vs-directxtex-gpu.md) and [raw samples](./results/optimize-rust-vs-directxtex-gpu.json).

To reproduce on Linux, open the repository's Nix development shell and configure two separate build directories:

```sh
nix develop --impure --no-write-lock-file

cmake -S . -B /tmp/btu-api-rust -G Ninja \
  -DCMAKE_TOOLCHAIN_FILE="$VCPKG_ROOT/scripts/buildsystems/vcpkg.cmake" \
  -DVCPKG_OVERLAY_PORTS="$PWD/cmake/ports" \
  -DVCPKG_TARGET_TRIPLET=x64-linux \
  -DBUILD_TESTING=OFF \
  -DBETHUTIL_BUILD_BENCHMARKS=ON \
  -DBETHUTIL_TEX_MIPPLE_BACKEND=OFF \
  -DCMAKE_BUILD_TYPE=Release
cmake --build /tmp/btu-api-rust --target texture_api_bench

cmake -S . -B /tmp/btu-api-mipple -G Ninja \
  -DCMAKE_TOOLCHAIN_FILE="$VCPKG_ROOT/scripts/buildsystems/vcpkg.cmake" \
  -DVCPKG_OVERLAY_PORTS="$PWD/cmake/ports" \
  -DVCPKG_TARGET_TRIPLET=x64-linux \
  -DBUILD_TESTING=OFF \
  -DBETHUTIL_BUILD_BENCHMARKS=ON \
  -DBETHUTIL_TEX_MIPPLE_BACKEND=ON \
  -DCMAKE_BUILD_TYPE=Release
cmake --build /tmp/btu-api-mipple --target texture_api_bench

python3 benchmarks/tex/compare_rust_mipple_api.py \
  --rust-bench /tmp/btu-api-rust/benchmarks/tex/texture_api_bench \
  --mipple-bench /tmp/btu-api-mipple/benchmarks/tex/texture_api_bench \
  --runs 35 --batches 5 --warmups 2 --threads 24 \
  --out benchmarks/tex/results/rust-vs-mipple-api.json
```

Set `--threads` to the CPU limit you want to compare. The runner alternates backend order between batches and records wall time, process CPU time, per-batch medians, DDS compatibility, and cross-decoder quality.

### Mipple BC7 alpha-path diagnosis

The BC7 diagnosis compares opaque and varying-alpha images whose RGB bytes are identical, sweeps Mipple efforts, and records load/convert/save phases plus internal Mipple timings. It also measures a roundtrip-only control and decodes each output with the default Rust backend for a same-decoder quality comparison. Mipple's effort can be set for benchmarking with `BTU_MIPPLE_ENCODE_EFFORT`; the backend default remains effort 5.

```sh
python3 benchmarks/tex/diagnose_mipple_bc7.py \
  --rust-bench /tmp/btu-api-rust/benchmarks/tex/texture_api_bench \
  --mipple-bench /tmp/btu-api-mipple/benchmarks/tex/texture_api_bench \
  --runs 5 --warmups 1 --threads 24 --efforts 0,1,2,3,4,5,6,7,8 \
  --out benchmarks/tex/results/mipple-bc7-diagnosis.json
```

The output includes the median end-to-end timings and a report at the same path with `.md`. `texture_api_bench` also accepts `roundtrip` to measure loading and saving without an image operation.

The recorded [BC7 backend comparison](./results/bc7-backend-comparison.md) includes the raw [JSON measurements](./results/bc7-backend-comparison.json), including the alpha-versus-opaque effort sweep and decoded output quality. The earlier [Mipple-only diagnosis](./results/mipple-bc7-diagnosis.md) used the old Intel BC7 default and is retained as a historical run.

### Basis Universal `bc7f` raw encoder sweep

The [BC7 encoder sweep](./results/bc7-encoder-sweep.md) compares Intel's encoder, `ctt-bc7enc-rdo`, `texture-compressor`, and Basis Universal `bc7f` on the same 1024² RGBA fixtures. It reports codec-only median time plus decoded PSNR using `image_dds`. The `bc7f` helper calls Basis Universal 2.50's internal `basist::bc7f::fast_pack_bc7_auto_rgba` directly and parallelizes independent 4×4 blocks with OpenMP. It times block gathering, output allocation, and encoding, with a warm-up and 15 measured samples. The official Rust `basis-universal` crate exposes supercompression/transcoding rather than this raw BC7 packer, so the `bc7f` candidate is a codec-only benchmark and would need a C++ bridge for direct integration.

To build the helper against a Basis Universal CMake build with SSE 4.1 enabled, set `BASIS_ROOT` to the source directory and `BASIS_BUILD` to the build directory containing `libbasisu_encoder.a`:

```sh
g++ -std=gnu++17 -O3 -DNDEBUG \
  -DBASISD_SUPPORT_KTX2_ZSTD=1 \
  -DBASISU_DISABLE_ANDROID_ASTC_DECOMP=0 \
  -DBASISU_SUPPORT_ASTCENC=0 \
  -DBASISU_USE_WUFFS_LDR_LOADER=1 \
  -DBASISU_SUPPORT_SSE=1 -msse4.1 -fno-strict-aliasing -fopenmp -pthread \
  -I"$BASIS_ROOT/transcoder" -I"$BASIS_ROOT/encoder" -I"$BASIS_ROOT" \
  benchmarks/tex/basis_bc7f_sweep.cpp "$BASIS_BUILD/libbasisu_encoder.a" \
  -lm -lpthread -o /tmp/bc7f_sweep
```

Each input is tightly packed RGBA8. Run the helper for each fixture and `bc7f` level (0 analytical, 1 partially analytical/default, 2 non-analytical):

```sh
/tmp/bc7f_sweep /path/to/alpha.rgba 1024 1024 24 0 /tmp/alpha-bc7f-0.bin 15
```

For a same-path end-to-end comparison through bethutil's C++ API, configure the optional `texture_api_bench_basis` target with the Basis source tree and static encoder library, then run [compare_basis_bc7f_api.py](./compare_basis_bc7f_api.py):

```sh
cmake -S . -B /tmp/btu-api-rust \
  -DBASISU_SOURCE_DIR="$BASIS_ROOT" \
  -DBASISU_ENCODER_LIBRARY="$BASIS_BUILD/libbasisu_encoder.a"
cmake --build /tmp/btu-api-rust --target texture_api_bench_basis

python3 benchmarks/tex/compare_basis_bc7f_api.py \
  --rust-bench /tmp/btu-api-rust/benchmarks/tex/texture_api_bench \
  --basis-bench /tmp/btu-api-rust/benchmarks/tex/texture_api_bench_basis \
  --runs 15 --warmups 2 --threads 24 \
  --out benchmarks/tex/results/bc7f-api-comparison.json
```

The recorded [Basis API comparison](./results/bc7f-api-comparison.md) includes all three `bc7f` levels, per-phase API timings, decoded PSNR, and DDS layout checks. This benchmark uses a small C++ adapter around Basis's internal raw encoder; it does not add that adapter to bethutil's production library.
