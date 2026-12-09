use super::Format;

/// DDS formats that the texture pipeline can decode and encode.
pub(crate) fn processable_format(format: Format) -> Option<Format> {
    use Format as F;

    matches!(
        format,
        F::R32G32B32A32_FLOAT
            | F::R32G32B32_FLOAT
            | F::R16G16B16A16_FLOAT
            | F::R16G16B16A16_UNORM
            | F::R16G16B16A16_SNORM
            | F::R32G32_FLOAT
            | F::R8G8B8A8_UNORM
            | F::R8G8B8A8_SNORM
            | F::R16G16_UNORM
            | F::R16G16_FLOAT
            | F::R16G16_SNORM
            | F::R32_FLOAT
            | F::R8G8_UNORM
            | F::R8G8_SNORM
            | F::R16_UNORM
            | F::R16_FLOAT
            | F::R16_SNORM
            | F::R8_UNORM
            | F::R8_SNORM
            | F::A8_UNORM
            | F::BC1_UNORM
            | F::BC2_UNORM
            | F::BC3_UNORM
            | F::BC4_UNORM
            | F::BC4_SNORM
            | F::BC5_UNORM
            | F::BC5_SNORM
            | F::B5G5R5A1_UNORM
            | F::B8G8R8A8_UNORM
            | F::BC6H_UF16
            | F::BC6H_SF16
            | F::BC7_UNORM
            | F::B4G4R4A4_UNORM
    )
    .then_some(format)
}
