# Texture optimize pipeline: micro-optimization evaluation

## Decision

Keep the measured hot-path changes. The complete Rust stack is about 49% faster than the pre-micro baseline on the two one-mip 4K BC7 workloads, 56% faster when the 4K BC7 source contains all 13 mips, and 8–15% faster for 4K BC5/BC4 inputs. An already optimized 2K BC7 texture now takes 3.56 ms instead of 95.61 ms because the pipeline preserves the texture rather than decoding and re-encoding it. The small-mip serial path also helps 64² textures without changing output bytes.

The alpha-aware filter is retained as a quality fix, not counted as a speed optimization. It affects diffuse and skin textures with straight or unspecified alpha. The benchmark does not show a measurable speed gain from that filter.

## End-to-end results

All active workloads load a DDS, compute the SSE optimization steps, run `optimize()`, and save a DDS. The first five workloads execute decompression, resize, mip generation, and compression. The no-op case is listed separately because it intentionally executes no transform.

| Workload | Pre-micro Rust | Current Rust | Change | Historical bethutil + DXTex GPU | Current Rust vs GPU | Output check |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| BC7 diffuse, 4K one-mip, varying alpha → 2K/12 mips | 269.54 ms | 137.69 ms | 48.9% faster | 920.51 ms | 6.7× | 5,592,580-byte BC7 DDS; top-mip PSNR 53.48 dB vs GPU |
| BC7 diffuse, 4K one-mip, opaque → 2K/12 mips | 279.45 ms | 141.39 ms | 49.4% faster | 1,014.97 ms | 7.2× | Byte-identical to pre-micro Rust; top-mip PSNR 55.76 dB vs GPU |
| BC7 diffuse, 4K/13 source mips → 2K/12 mips | 333.20 ms | 145.95 ms | 56.2% faster | 967.46 ms | 6.6× | 5,592,580-byte BC7 DDS; top-mip PSNR 53.48 dB vs GPU |
| BC4 parallax, 4K one-mip → 2K/12 mips | 384.73 ms | 328.98 ms | 14.5% faster | — | — | Byte-identical to pre-micro Rust |
| BC5 normal, 4K one-mip → 2K/12 mips | 711.39 ms | 657.63 ms | 7.6% faster | — | — | Byte-identical to pre-micro Rust |
| BC7 no-op, 2K/12 mips | 95.61 ms | 3.56 ms | 96.3% faster | — | — | Current Rust preserves the input bytes exactly |

The historical rows use the actual C++ bethutil implementation from `10e9f468aae8a7e1d443d069d5ae8a4f2b6c6563`. The runner reported **DirectXTex D3D11 GPU** and confirmed the AMD Radeon 890M adapter for every accepted sample. The benchmark guard rejects CPU BC7 fallback. The DirectXTex GPU comparison is limited to BC7 workloads; BC4/BC5 are not compared against a CPU implementation.

The no-op pre-micro measurement still decoded and recompressed the BC7 input even though the computed steps required no transform. Its benchmark operation flags predate the later correction and over-report work for this case; the output hash confirms that it re-encoded. Current Rust reports no effective operations and returns before decoding.

## Small-mip serial path

I compared the `resize_box_2x` code immediately before and after the 64 KiB parallel threshold. Each measurement ran `optimize()` 1,000 times with 20 warmups. Outputs were byte-identical.

| Input | Before | After | End-to-end change |
| --- | ---: | ---: | ---: |
| R8 parallax, 64² with mip generation | 1.104 ms | 0.868 ms | 21.4% faster; 0.236 ms saved |
| R8 parallax, 128² with mip generation | 2.332 ms | 2.293 ms | 1.7% faster |
| R8 parallax, 256² with mip generation | 6.811 ms | 6.664 ms | 2.2% faster |

I kept this small branch: it is most useful for tiny textures, where the Rayon launch overhead is a meaningful fraction of the work. Output bytes are unchanged, and the gain tapers above 64².

## Individual optimization evidence

These focused measurements isolate the relevant stage; they are not additive and should not be summed with the end-to-end table.

| Change | Focused result | Decision |
| --- | --- | --- |
| Return early when optimization steps are empty | Full no-op pipeline: 95.61 → 3.56 ms | Keep; removes needless BC7 decode/encode |
| Encode BC4/BC5 from native R/RG channels | BC4: 21.2 → 15.1 ms; BC5: 60.6 → 46.3 ms | Keep; full-pipeline gains are 14.5% and 7.6%, with byte-identical outputs |
| Decode only source mips that survive resize | Full 4K/13-mip BC7 pipeline: 333.20 → 145.95 ms across the completed stack | Keep; avoids work on levels discarded by resize |
| Transfer DDS payload ownership and remove redundant copies | 89 MB uncompressed roundtrip: 100 → 47 ms; 22 MB BC7: 4.2 → 2.5 ms | Keep; the 4K BC7 load median fell from 9.22 to 2.16 ms in the end-to-end run |
| Preallocate the mip chain | 4K mip-generation phase: 58.7 → 29.0 ms | Keep; halves a large pipeline phase |
| Avoid Rayon for tiny 2× downsample rows | 64² full optimize: 1.104 → 0.868 ms; output unchanged | Keep; modest absolute gain, useful for batches of small textures |
| Weight diffuse/skin filtering by alpha | No consistent speed gain; suppresses hidden-color bleed in the transparent-edge fixture | Keep as a quality fix, separate from speed claims |
| Resize array layers into the final buffer | Six-face 2048² resize: 13.32 → 11.11 ms; byte-identical | Keep; 16.6% faster for cubemap resizing |
| Scan alpha only on retained mips | 4K BC7 normal-map optimize: 287.96 → 253.14 ms (12.1% faster); byte-identical on that all-opaque mip chain | Keep; it avoids decoding irrelevant source mips. On a fixture with alpha confined to discarded mips, it also selects BC1, which halves output bytes but reduces decoded RGB quality versus BC7; see the compatibility note below. |
| Save DDS payload without building a duplicate `Dds::data` buffer | 4K BC7 save: 12.21 → 9.10 ms; total: 22.48 → 19.20 ms; byte-identical | Keep; saves a payload copy on file output |
| Decode BC4/BC5 directly to native channels | BC4: 56.9 → 18.2 ms; BC5: 68.9 → 29.9 ms | Keep; full-pipeline runs also improved while retaining exact DDS bytes |

The benchmark-operation flag correction is retained for measurement correctness; it is not a performance change. The output-format role policy is also separate from these micro-optimizations.

## Quality and compatibility

- The BC4 and BC5 Rust outputs match the pre-micro DDS files byte for byte. Opaque BC7 also matches byte for byte.
- For the varying-alpha BC7 workload, alpha-aware filtering intentionally changes the output. After decoding both DDS files with the same Rust decoder, the top-mip difference from pre-micro Rust is RMSE 0.009, maximum channel error 3, or 89.14 dB PSNR. The lowest PSNR is 37.69 dB at mip 7.
- The `optimize` fixture `textures/random/large.dds` has opaque mip 0 and alpha only in source mips 5–7. Resizing rebuilds the mip chain from mip 0, so the pre-micro Rust output already had opaque alpha in every output mip. The retained-mip alpha check now chooses BC1 instead of BC7: the DDS shrinks from 21,872 to 10,936 bytes. Against the legacy expected DDS, pixel-weighted PSNR is 46.14 dB (51.94 dB for pre-micro Rust); the compatibility test's equal-weight-per-mip MSE is 0.00011268, under its 0.002 limit. Alpha differences are confined to 46 pixels in output mips 4–6, where the expected DDS has sparse alpha; pre-micro Rust also emitted opaque alpha there. This is a size and speed tradeoff with lower RGB quality than BC7, and it is recorded explicitly rather than treated as byte-identical behavior.
- The current Rust BC7 output and historical GPU output have the same dimensions, format, mip count, and file size. The one-mip workloads measure 53.48 dB and 55.76 dB top-mip PSNR. The full-source-mip workload measures 53.48 dB. The 1×1 mip score is sensitive to small absolute differences because it contains only four channel samples.
- The full-source-mip Rust output is the same as processing only its top mip. This confirms that lower source levels do not leak into the resized result.

## Method

- Pre-micro baseline: `d8d56bb` (`tex: select compression by texture role`). Current Rust: `8fa4bf9` (`perf(tex): decode BC4 and BC5 into native channels`).
- Historical C++ bethutil: `10e9f468aae8a7e1d443d069d5ae8a4f2b6c6563`, built Release as a Windows benchmark and run under Wine 11.0 with app-local DXVK.
- 35 measured runs and 3 warmups for the main workloads; 24 Rayon threads. The tiny-mip comparison uses 1,000 measured runs and 20 warmups.
- Timings include DDS load, step computation, `optimize()`, and DDS save. Wine startup and D3D11 device initialization are outside the sample timer. Initialization is recorded separately in the raw results.
- Inputs are deterministic DDS fixtures. BC7 fixtures use the same hashes as the earlier historical GPU report. BC4/BC5 inputs use seeded channel data; the full-mip BC7 fixture is built from the same 4K varying-alpha source by generating and compressing its full mip chain.
- The raw sample arrays, input/output hashes, phase medians, adapter identity, and per-mip quality results are in [the JSON data](./optimize-micro-optimization-evaluation.json). An earlier two-workload Rust versus historical GPU run is available in [the early comparison report](./optimize-rust-micro-vs-historical-directxtex-gpu.md).
