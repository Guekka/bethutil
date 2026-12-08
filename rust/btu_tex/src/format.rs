use dds::{header::DxgiFormat, Format as DdsFormat};

/// A texture format recognized by bethutil-tex.
///
/// Typeless DXGI variants stay distinct so whitelist checks and untouched DDS
/// roundtrips preserve the format selected by the input file. Operations use
/// the corresponding typed image format where one is available.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Format {
    #[default]
    Unknown,
    R32G32B32A32Typeless,
    R32G32B32A32Float,
    R32G32B32Typeless,
    R32G32B32Float,
    R16G16B16A16Typeless,
    R16G16B16A16Float,
    R16G16B16A16Unorm,
    R16G16B16A16Snorm,
    R32G32Typeless,
    R32G32Float,
    R10G10B10A2Typeless,
    R10G10B10A2Unorm,
    R11G11B10Float,
    Rgba8Typeless,
    Rgba8Unorm,
    Rgba8UnormSrgb,
    Rgba8Snorm,
    R16G16Typeless,
    R16G16Float,
    R16G16Unorm,
    R16G16Snorm,
    R32Typeless,
    R32Float,
    Rg8Typeless,
    Rg8Unorm,
    Rg8Snorm,
    R16Typeless,
    R16Float,
    R16Unorm,
    R16Snorm,
    R8Typeless,
    R8Unorm,
    R8Snorm,
    A8Unorm,
    R9G9B9E5SharedExp,
    R8G8B8G8Unorm,
    G8R8G8B8Unorm,
    Bc1Typeless,
    Bc1Unorm,
    Bc1UnormSrgb,
    Bc2Typeless,
    Bc2Unorm,
    Bc2UnormSrgb,
    Bc3Typeless,
    Bc3Unorm,
    Bc3UnormSrgb,
    Bc4Typeless,
    Bc4Unorm,
    Bc4Snorm,
    Bc5Typeless,
    Bc5Unorm,
    Bc5Snorm,
    B5G6R5Unorm,
    B5G5R5A1Unorm,
    Bgra8Typeless,
    Bgra8Unorm,
    Bgrx8Typeless,
    Bgrx8Unorm,
    R10G10B10XrBiasA2Unorm,
    Bgra8UnormSrgb,
    Bgrx8UnormSrgb,
    Bc6hTypeless,
    Bc6hUf16,
    Bc6hSf16,
    Bc7Typeless,
    Bc7Unorm,
    Bc7UnormSrgb,
    Ayuv,
    Y410,
    Y416,
    Yuy2,
    Y210,
    Y216,
    B4G4R4A4Unorm,
}

impl Format {
    /// Convert a DXGI format to the subset of formats represented here.
    ///
    /// `None` means the DXGI value is valid but unsupported by this processor.
    /// Callers can still preserve such DDS files by retaining their header and
    /// payload as opaque data.
    pub fn from_dxgi(value: DxgiFormat) -> Option<Self> {
        use DxgiFormat as D;

        Some(match value {
            D::UNKNOWN => Self::Unknown,
            D::R32G32B32A32_TYPELESS => Self::R32G32B32A32Typeless,
            D::R32G32B32A32_FLOAT => Self::R32G32B32A32Float,
            D::R32G32B32_TYPELESS => Self::R32G32B32Typeless,
            D::R32G32B32_FLOAT => Self::R32G32B32Float,
            D::R16G16B16A16_TYPELESS => Self::R16G16B16A16Typeless,
            D::R16G16B16A16_FLOAT => Self::R16G16B16A16Float,
            D::R16G16B16A16_UNORM => Self::R16G16B16A16Unorm,
            D::R16G16B16A16_SNORM => Self::R16G16B16A16Snorm,
            D::R32G32_TYPELESS => Self::R32G32Typeless,
            D::R32G32_FLOAT => Self::R32G32Float,
            D::R10G10B10A2_TYPELESS => Self::R10G10B10A2Typeless,
            D::R10G10B10A2_UNORM => Self::R10G10B10A2Unorm,
            D::R11G11B10_FLOAT => Self::R11G11B10Float,
            D::R8G8B8A8_TYPELESS => Self::Rgba8Typeless,
            D::R8G8B8A8_UNORM => Self::Rgba8Unorm,
            D::R8G8B8A8_UNORM_SRGB => Self::Rgba8UnormSrgb,
            D::R8G8B8A8_SNORM => Self::Rgba8Snorm,
            D::R16G16_TYPELESS => Self::R16G16Typeless,
            D::R16G16_FLOAT => Self::R16G16Float,
            D::R16G16_UNORM => Self::R16G16Unorm,
            D::R16G16_SNORM => Self::R16G16Snorm,
            D::R32_TYPELESS => Self::R32Typeless,
            D::R32_FLOAT => Self::R32Float,
            D::R8G8_TYPELESS => Self::Rg8Typeless,
            D::R8G8_UNORM => Self::Rg8Unorm,
            D::R8G8_SNORM => Self::Rg8Snorm,
            D::R16_TYPELESS => Self::R16Typeless,
            D::R16_FLOAT => Self::R16Float,
            D::R16_UNORM => Self::R16Unorm,
            D::R16_SNORM => Self::R16Snorm,
            D::R8_TYPELESS => Self::R8Typeless,
            D::R8_UNORM => Self::R8Unorm,
            D::R8_SNORM => Self::R8Snorm,
            D::A8_UNORM => Self::A8Unorm,
            D::R9G9B9E5_SHAREDEXP => Self::R9G9B9E5SharedExp,
            D::R8G8_B8G8_UNORM => Self::R8G8B8G8Unorm,
            D::G8R8_G8B8_UNORM => Self::G8R8G8B8Unorm,
            D::BC1_TYPELESS => Self::Bc1Typeless,
            D::BC1_UNORM => Self::Bc1Unorm,
            D::BC1_UNORM_SRGB => Self::Bc1UnormSrgb,
            D::BC2_TYPELESS => Self::Bc2Typeless,
            D::BC2_UNORM => Self::Bc2Unorm,
            D::BC2_UNORM_SRGB => Self::Bc2UnormSrgb,
            D::BC3_TYPELESS => Self::Bc3Typeless,
            D::BC3_UNORM => Self::Bc3Unorm,
            D::BC3_UNORM_SRGB => Self::Bc3UnormSrgb,
            D::BC4_TYPELESS => Self::Bc4Typeless,
            D::BC4_UNORM => Self::Bc4Unorm,
            D::BC4_SNORM => Self::Bc4Snorm,
            D::BC5_TYPELESS => Self::Bc5Typeless,
            D::BC5_UNORM => Self::Bc5Unorm,
            D::BC5_SNORM => Self::Bc5Snorm,
            D::B5G6R5_UNORM => Self::B5G6R5Unorm,
            D::B5G5R5A1_UNORM => Self::B5G5R5A1Unorm,
            D::B8G8R8A8_TYPELESS => Self::Bgra8Typeless,
            D::B8G8R8A8_UNORM => Self::Bgra8Unorm,
            D::B8G8R8X8_TYPELESS => Self::Bgrx8Typeless,
            D::B8G8R8X8_UNORM => Self::Bgrx8Unorm,
            D::R10G10B10_XR_BIAS_A2_UNORM => Self::R10G10B10XrBiasA2Unorm,
            D::B8G8R8A8_UNORM_SRGB => Self::Bgra8UnormSrgb,
            D::B8G8R8X8_UNORM_SRGB => Self::Bgrx8UnormSrgb,
            D::BC6H_TYPELESS => Self::Bc6hTypeless,
            D::BC6H_UF16 => Self::Bc6hUf16,
            D::BC6H_SF16 => Self::Bc6hSf16,
            D::BC7_TYPELESS => Self::Bc7Typeless,
            D::BC7_UNORM => Self::Bc7Unorm,
            D::BC7_UNORM_SRGB => Self::Bc7UnormSrgb,
            D::AYUV => Self::Ayuv,
            D::Y410 => Self::Y410,
            D::Y416 => Self::Y416,
            D::YUY2 => Self::Yuy2,
            D::Y210 => Self::Y210,
            D::Y216 => Self::Y216,
            D::B4G4R4A4_UNORM => Self::B4G4R4A4Unorm,
            _ => return None,
        })
    }

    /// Convert this format to its exact DXGI enum variant for DDS output.
    pub fn to_dxgi(self) -> Option<DxgiFormat> {
        use DxgiFormat as D;

        Some(match self {
            Self::Unknown => return None,
            Self::R32G32B32A32Typeless => D::R32G32B32A32_TYPELESS,
            Self::R32G32B32A32Float => D::R32G32B32A32_FLOAT,
            Self::R32G32B32Typeless => D::R32G32B32_TYPELESS,
            Self::R32G32B32Float => D::R32G32B32_FLOAT,
            Self::R16G16B16A16Typeless => D::R16G16B16A16_TYPELESS,
            Self::R16G16B16A16Float => D::R16G16B16A16_FLOAT,
            Self::R16G16B16A16Unorm => D::R16G16B16A16_UNORM,
            Self::R16G16B16A16Snorm => D::R16G16B16A16_SNORM,
            Self::R32G32Typeless => D::R32G32_TYPELESS,
            Self::R32G32Float => D::R32G32_FLOAT,
            Self::R10G10B10A2Typeless => D::R10G10B10A2_TYPELESS,
            Self::R10G10B10A2Unorm => D::R10G10B10A2_UNORM,
            Self::R11G11B10Float => D::R11G11B10_FLOAT,
            Self::Rgba8Typeless => D::R8G8B8A8_TYPELESS,
            Self::Rgba8Unorm => D::R8G8B8A8_UNORM,
            Self::Rgba8UnormSrgb => D::R8G8B8A8_UNORM_SRGB,
            Self::Rgba8Snorm => D::R8G8B8A8_SNORM,
            Self::R16G16Typeless => D::R16G16_TYPELESS,
            Self::R16G16Float => D::R16G16_FLOAT,
            Self::R16G16Unorm => D::R16G16_UNORM,
            Self::R16G16Snorm => D::R16G16_SNORM,
            Self::R32Typeless => D::R32_TYPELESS,
            Self::R32Float => D::R32_FLOAT,
            Self::Rg8Typeless => D::R8G8_TYPELESS,
            Self::Rg8Unorm => D::R8G8_UNORM,
            Self::Rg8Snorm => D::R8G8_SNORM,
            Self::R16Typeless => D::R16_TYPELESS,
            Self::R16Float => D::R16_FLOAT,
            Self::R16Unorm => D::R16_UNORM,
            Self::R16Snorm => D::R16_SNORM,
            Self::R8Typeless => D::R8_TYPELESS,
            Self::R8Unorm => D::R8_UNORM,
            Self::R8Snorm => D::R8_SNORM,
            Self::A8Unorm => D::A8_UNORM,
            Self::R9G9B9E5SharedExp => D::R9G9B9E5_SHAREDEXP,
            Self::R8G8B8G8Unorm => D::R8G8_B8G8_UNORM,
            Self::G8R8G8B8Unorm => D::G8R8_G8B8_UNORM,
            Self::Bc1Typeless => D::BC1_TYPELESS,
            Self::Bc1Unorm => D::BC1_UNORM,
            Self::Bc1UnormSrgb => D::BC1_UNORM_SRGB,
            Self::Bc2Typeless => D::BC2_TYPELESS,
            Self::Bc2Unorm => D::BC2_UNORM,
            Self::Bc2UnormSrgb => D::BC2_UNORM_SRGB,
            Self::Bc3Typeless => D::BC3_TYPELESS,
            Self::Bc3Unorm => D::BC3_UNORM,
            Self::Bc3UnormSrgb => D::BC3_UNORM_SRGB,
            Self::Bc4Typeless => D::BC4_TYPELESS,
            Self::Bc4Unorm => D::BC4_UNORM,
            Self::Bc4Snorm => D::BC4_SNORM,
            Self::Bc5Typeless => D::BC5_TYPELESS,
            Self::Bc5Unorm => D::BC5_UNORM,
            Self::Bc5Snorm => D::BC5_SNORM,
            Self::B5G6R5Unorm => D::B5G6R5_UNORM,
            Self::B5G5R5A1Unorm => D::B5G5R5A1_UNORM,
            Self::Bgra8Typeless => D::B8G8R8A8_TYPELESS,
            Self::Bgra8Unorm => D::B8G8R8A8_UNORM,
            Self::Bgrx8Typeless => D::B8G8R8X8_TYPELESS,
            Self::Bgrx8Unorm => D::B8G8R8X8_UNORM,
            Self::R10G10B10XrBiasA2Unorm => D::R10G10B10_XR_BIAS_A2_UNORM,
            Self::Bgra8UnormSrgb => D::B8G8R8A8_UNORM_SRGB,
            Self::Bgrx8UnormSrgb => D::B8G8R8X8_UNORM_SRGB,
            Self::Bc6hTypeless => D::BC6H_TYPELESS,
            Self::Bc6hUf16 => D::BC6H_UF16,
            Self::Bc6hSf16 => D::BC6H_SF16,
            Self::Bc7Typeless => D::BC7_TYPELESS,
            Self::Bc7Unorm => D::BC7_UNORM,
            Self::Bc7UnormSrgb => D::BC7_UNORM_SRGB,
            Self::Ayuv => D::AYUV,
            Self::Y410 => D::Y410,
            Self::Y416 => D::Y416,
            Self::Yuy2 => D::YUY2,
            Self::Y210 => D::Y210,
            Self::Y216 => D::Y216,
            Self::B4G4R4A4Unorm => D::B4G4R4A4_UNORM,
        })
    }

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

    pub const fn is_compressed(self) -> bool {
        matches!(
            self,
            Self::Bc1Typeless
                | Self::Bc1Unorm
                | Self::Bc1UnormSrgb
                | Self::Bc2Typeless
                | Self::Bc2Unorm
                | Self::Bc2UnormSrgb
                | Self::Bc3Typeless
                | Self::Bc3Unorm
                | Self::Bc3UnormSrgb
                | Self::Bc4Typeless
                | Self::Bc4Unorm
                | Self::Bc4Snorm
                | Self::Bc5Typeless
                | Self::Bc5Unorm
                | Self::Bc5Snorm
                | Self::Bc6hTypeless
                | Self::Bc6hUf16
                | Self::Bc6hSf16
                | Self::Bc7Typeless
                | Self::Bc7Unorm
                | Self::Bc7UnormSrgb
        )
    }

    pub const fn has_alpha(self) -> bool {
        matches!(
            self,
            Self::R32G32B32A32Typeless
                | Self::R32G32B32A32Float
                | Self::R16G16B16A16Typeless
                | Self::R16G16B16A16Float
                | Self::R16G16B16A16Unorm
                | Self::R16G16B16A16Snorm
                | Self::R10G10B10A2Typeless
                | Self::R10G10B10A2Unorm
                | Self::Rgba8Typeless
                | Self::Rgba8Unorm
                | Self::Rgba8UnormSrgb
                | Self::Rgba8Snorm
                | Self::A8Unorm
                | Self::Bc1Typeless
                | Self::Bc1Unorm
                | Self::Bc1UnormSrgb
                | Self::Bc2Typeless
                | Self::Bc2Unorm
                | Self::Bc2UnormSrgb
                | Self::Bc3Typeless
                | Self::Bc3Unorm
                | Self::Bc3UnormSrgb
                | Self::B5G5R5A1Unorm
                | Self::Bgra8Typeless
                | Self::Bgra8Unorm
                | Self::Bgra8UnormSrgb
                | Self::Bc7Typeless
                | Self::Bc7Unorm
                | Self::Bc7UnormSrgb
                | Self::Ayuv
                | Self::Y410
                | Self::Y416
                | Self::B4G4R4A4Unorm
        )
    }

    pub const fn is_bc4(self) -> bool {
        matches!(self, Self::Bc4Typeless | Self::Bc4Unorm | Self::Bc4Snorm)
    }

    pub const fn is_bc5(self) -> bool {
        matches!(self, Self::Bc5Typeless | Self::Bc5Unorm | Self::Bc5Snorm)
    }

    pub const fn is_bc6(self) -> bool {
        matches!(self, Self::Bc6hTypeless | Self::Bc6hUf16 | Self::Bc6hSf16)
    }
}

#[cfg(test)]
mod tests {
    use super::Format;
    use dds::{header::DxgiFormat, Format as DdsFormat};

    #[test]
    fn format_properties_are_typed() {
        assert!(Format::Bc1Typeless.is_compressed());
        assert!(Format::Bc7Unorm.is_compressed());
        assert!(!Format::Rgba8Unorm.is_compressed());
        assert!(Format::Rgba8Unorm.has_alpha());
        assert!(Format::Ayuv.has_alpha());
        assert!(!Format::Bgrx8Unorm.has_alpha());
    }

    #[test]
    fn typeless_dxgi_formats_remain_typed_and_convertible() {
        assert_eq!(
            Format::from_dxgi(DxgiFormat::BC1_TYPELESS),
            Some(Format::Bc1Typeless)
        );
        assert_eq!(
            Format::Bc1Typeless.to_dxgi(),
            Some(DxgiFormat::BC1_TYPELESS)
        );
        assert_eq!(Format::Bc1Typeless.dds_format(), Some(DdsFormat::BC1_UNORM));
        assert_eq!(Format::R8Typeless.dds_format(), Some(DdsFormat::R8_UNORM));
        assert_eq!(Format::Bgrx8Unorm.dds_format(), None);
    }
}
