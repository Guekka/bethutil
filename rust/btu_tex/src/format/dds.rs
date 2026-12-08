use super::Format;
use ::dds::Format as DdsFormat;

impl Format {
    /// Return the `dds` format for inputs supported by bethutil's texture pipeline.
    pub(crate) fn dds_format(self) -> Option<DdsFormat> {
        use DdsFormat as D;

        let format = self.known_dds_format()?;
        matches!(
            format,
            D::R32G32B32A32_FLOAT
                | D::R32G32B32_FLOAT
                | D::R16G16B16A16_UNORM
                | D::R16G16B16A16_SNORM
                | D::R16G16B16A16_FLOAT
                | D::R32G32_FLOAT
                | D::R8G8B8A8_UNORM
                | D::R8G8B8A8_SNORM
                | D::R16G16_UNORM
                | D::R16G16_FLOAT
                | D::R16G16_SNORM
                | D::R32_FLOAT
                | D::R8G8_UNORM
                | D::R8G8_SNORM
                | D::R16_UNORM
                | D::R16_FLOAT
                | D::R16_SNORM
                | D::R8_UNORM
                | D::R8_SNORM
                | D::A8_UNORM
                | D::BC1_UNORM
                | D::BC2_UNORM
                | D::BC3_UNORM
                | D::BC4_UNORM
                | D::BC4_SNORM
                | D::BC5_UNORM
                | D::BC5_SNORM
                | D::B5G5R5A1_UNORM
                | D::B8G8R8A8_UNORM
                | D::BC6H_UF16
                | D::BC6H_SF16
                | D::BC7_UNORM
                | D::B4G4R4A4_UNORM
        )
        .then_some(format)
    }
}
