use super::Format;
use ::dds::{header::DxgiFormat, Format as DdsFormat};

impl Format {
    /// Return the `dds` decoder format for the formats handled by the texture
    /// pipeline. `dds` performs the DXGI mapping; this filter preserves the
    /// processor's existing supported-format boundary.
    pub(crate) fn dds_format(self) -> Option<DdsFormat> {
        use DdsFormat as D;

        let dxgi = self.to_dxgi()?;
        let format = if dxgi == DxgiFormat::R8G8_TYPELESS {
            D::R8G8_UNORM
        } else {
            D::from_dxgi(dxgi)?
        };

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

    pub const fn is_compressed(self) -> bool {
        use DdsFormat as D;

        matches!(
            D::from_dxgi(self.dxgi_format()),
            Some(
                D::BC1_UNORM
                    | D::BC2_UNORM
                    | D::BC3_UNORM
                    | D::BC4_UNORM
                    | D::BC4_SNORM
                    | D::BC5_UNORM
                    | D::BC5_SNORM
                    | D::BC6H_UF16
                    | D::BC6H_SF16
                    | D::BC7_UNORM
                    | D::ASTC_4X4_UNORM
                    | D::ASTC_5X4_UNORM
                    | D::ASTC_5X5_UNORM
                    | D::ASTC_6X5_UNORM
                    | D::ASTC_6X6_UNORM
                    | D::ASTC_8X5_UNORM
                    | D::ASTC_8X6_UNORM
                    | D::ASTC_8X8_UNORM
                    | D::ASTC_10X5_UNORM
                    | D::ASTC_10X6_UNORM
                    | D::ASTC_10X8_UNORM
                    | D::ASTC_10X10_UNORM
                    | D::ASTC_12X10_UNORM
                    | D::ASTC_12X12_UNORM
            )
        )
    }
}
