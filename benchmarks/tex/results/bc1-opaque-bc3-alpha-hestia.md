# Opaque BC1 and alpha BC3: Hestia end-to-end comparison

This report filters the completed Hestia corpus run to the cases relevant to the selected BC1/BC3 policy: opaque BC1 and alpha-bearing BC3. It excludes the BC1 cutout diagnostics because the optimizer does not choose BC1 for alpha-bearing textures. The linked JSON preserves the measured samples and per-mip quality data.

## Results

| Workload | Output | Quality ratio | Speed ratio |
| --- | --- | ---: | ---: |
| Opaque RGB rock, legacy RGB24 | BC1 | 1.72× | 5.84× |
| Opaque landscape/base texture | BC1 | 1.03× | 2.15× |
| Synthetic opaque 4K→2K gradient/grain | BC1 | 1.58× | 7.96× |
| Rock/normal-like texture, varied alpha | BC3 | 1.27× | 9.82× |
| Horse normal-like texture, high-entropy alpha | BC3 | 1.01× | 5.02× |
| Landscape/base texture, transparent-alpha edge case | BC3 | 1.01× | 2.36× |
| Plant/normal-like texture, mostly opaque alpha | BC3 | 1.09× | 3.57× |
| Heartlands grass/parallax texture, fractional alpha¹ | BC3 | 1.18× | 6.20× |
| Synthetic varying-alpha 4K→2K gradient/grain | BC3 | 1.24× | 9.90× |
| **Median: opaque BC1** |  | **1.58×** | **5.84×** |
| **Median: alpha BC3** |  | **1.14×** | **5.61×** |

A ratio above 1× favors Rust in both columns. Quality is the historical C++ full-chain source RMSE divided by tuned Rust full-chain source RMSE, so a higher ratio means lower reconstruction error in Rust. Speed is the DirectXTex CPU median pipeline time divided by tuned Rust median pipeline time. Rust has lower full-chain source error and is faster in all nine selected cases.

¹ The Heartlands grass/parallax asset is a forced-BC3 diagnostic workload, not a claim that the optimizer normally selects BC3 for that role.

## Method

- Full load → compute optimization steps → optimize → DDS save pipeline, including the complete mip chain. The synthetic 4K cases resize to 2K before encoding.
- 35 measured iterations per backend after 3 warmups; x86-64-v3 Release builds. Wine/process startup is excluded.
- Hestia host: Intel Core Ultra 7 265K. BC1 and BC3 are CPU-encoded by both DirectXTex and Rust; the host GPU is not used for these formats.
- Each output is compared to the same input processed to RGBA8 with matching dimensions and mip settings. Scoring uses sample-weighted RMSE over the full mip chain and a common DDS decoder. Existing compression in the source is shared by the reference and both backends.
- The Rust result uses Balanced effort for opaque BC1 and BC3, retaining Quality effort when BC1 has transparency. DirectXTex uses its CPU encoder for BC1/BC3.

This is a focused format-policy comparison, not a perceptual study of every Bethesda asset. The 4K fixtures are synthetic throughput stress cases; the archive fixtures include representative texture types but not a natural foliage diffuse texture.
