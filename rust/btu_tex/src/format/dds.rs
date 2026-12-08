use super::Format;
use ::dds::Format as DdsFormat;

impl Format {
    /// Return the decoder format used by `dds` for formats supported by the
    /// previous `image_dds` processing path.
    pub(crate) fn dds_format(self) -> Option<DdsFormat> {
        use DdsFormat as D;

        Some(match self {
            // `dds` decodes typed pixel formats, so typeless formats need the
            // same typed interpretation used by the former image_dds path.
            Self::R32G32B32A32Typeless | Self::R32G32B32A32Float => D::R32G32B32A32_FLOAT,
            Self::R32G32B32Typeless | Self::R32G32B32Float => D::R32G32B32_FLOAT,
            Self::R16G16B16A16Typeless | Self::R16G16B16A16Unorm => D::R16G16B16A16_UNORM,
            Self::R16G16B16A16Float => D::R16G16B16A16_FLOAT,
            Self::R16G16B16A16Snorm => D::R16G16B16A16_SNORM,
            Self::R32G32Typeless | Self::R32G32Float => D::R32G32_FLOAT,
            Self::Rgba8Typeless | Self::Rgba8Unorm => D::R8G8B8A8_UNORM,
            Self::Rgba8UnormSrgb => D::R8G8B8A8_UNORM,
            Self::Rgba8Snorm => D::R8G8B8A8_SNORM,
            Self::R16G16Typeless | Self::R16G16Unorm => D::R16G16_UNORM,
            Self::R16G16Float => D::R16G16_FLOAT,
            Self::R16G16Snorm => D::R16G16_SNORM,
            Self::R32Typeless | Self::R32Float => D::R32_FLOAT,
            Self::Rg8Typeless | Self::Rg8Unorm => D::R8G8_UNORM,
            Self::Rg8Snorm => D::R8G8_SNORM,
            Self::R16Typeless | Self::R16Unorm => D::R16_UNORM,
            Self::R16Float => D::R16_FLOAT,
            Self::R16Snorm => D::R16_SNORM,
            Self::R8Typeless | Self::R8Unorm => D::R8_UNORM,
            Self::R8Snorm => D::R8_SNORM,
            Self::A8Unorm => D::A8_UNORM,
            Self::Bc1Typeless | Self::Bc1Unorm => D::BC1_UNORM,
            Self::Bc1UnormSrgb => D::BC1_UNORM,
            Self::Bc2Typeless | Self::Bc2Unorm => D::BC2_UNORM,
            Self::Bc2UnormSrgb => D::BC2_UNORM,
            Self::Bc3Typeless | Self::Bc3Unorm => D::BC3_UNORM,
            Self::Bc3UnormSrgb => D::BC3_UNORM,
            Self::Bc4Typeless | Self::Bc4Unorm => D::BC4_UNORM,
            Self::Bc4Snorm => D::BC4_SNORM,
            Self::Bc5Typeless | Self::Bc5Unorm => D::BC5_UNORM,
            Self::Bc5Snorm => D::BC5_SNORM,
            Self::B5G5R5A1Unorm => D::B5G5R5A1_UNORM,
            Self::Bgra8Typeless | Self::Bgra8Unorm => D::B8G8R8A8_UNORM,
            Self::Bgra8UnormSrgb => D::B8G8R8A8_UNORM,
            Self::Bc6hTypeless | Self::Bc6hUf16 => D::BC6H_UF16,
            Self::Bc6hSf16 => D::BC6H_SF16,
            Self::Bc7Typeless | Self::Bc7Unorm => D::BC7_UNORM,
            Self::Bc7UnormSrgb => D::BC7_UNORM,
            Self::B4G4R4A4Unorm => D::B4G4R4A4_UNORM,
            _ => return None,
        })
    }
}
