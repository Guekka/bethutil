use image_dds::{ddsfile::DxgiFormat, ImageFormat};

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
            D::Unknown => Self::Unknown,
            D::R32G32B32A32_Typeless => Self::R32G32B32A32Typeless,
            D::R32G32B32A32_Float => Self::R32G32B32A32Float,
            D::R32G32B32_Typeless => Self::R32G32B32Typeless,
            D::R32G32B32_Float => Self::R32G32B32Float,
            D::R16G16B16A16_Typeless => Self::R16G16B16A16Typeless,
            D::R16G16B16A16_Float => Self::R16G16B16A16Float,
            D::R16G16B16A16_UNorm => Self::R16G16B16A16Unorm,
            D::R16G16B16A16_SNorm => Self::R16G16B16A16Snorm,
            D::R32G32_Typeless => Self::R32G32Typeless,
            D::R32G32_Float => Self::R32G32Float,
            D::R10G10B10A2_Typeless => Self::R10G10B10A2Typeless,
            D::R10G10B10A2_UNorm => Self::R10G10B10A2Unorm,
            D::R11G11B10_Float => Self::R11G11B10Float,
            D::R8G8B8A8_Typeless => Self::Rgba8Typeless,
            D::R8G8B8A8_UNorm => Self::Rgba8Unorm,
            D::R8G8B8A8_UNorm_sRGB => Self::Rgba8UnormSrgb,
            D::R8G8B8A8_SNorm => Self::Rgba8Snorm,
            D::R16G16_Typeless => Self::R16G16Typeless,
            D::R16G16_Float => Self::R16G16Float,
            D::R16G16_UNorm => Self::R16G16Unorm,
            D::R16G16_SNorm => Self::R16G16Snorm,
            D::R32_Typeless => Self::R32Typeless,
            D::R32_Float => Self::R32Float,
            D::R8G8_Typeless => Self::Rg8Typeless,
            D::R8G8_UNorm => Self::Rg8Unorm,
            D::R8G8_SNorm => Self::Rg8Snorm,
            D::R16_Typeless => Self::R16Typeless,
            D::R16_Float => Self::R16Float,
            D::R16_UNorm => Self::R16Unorm,
            D::R16_SNorm => Self::R16Snorm,
            D::R8_Typeless => Self::R8Typeless,
            D::R8_UNorm => Self::R8Unorm,
            D::R8_SNorm => Self::R8Snorm,
            D::A8_UNorm => Self::A8Unorm,
            D::R9G9B9E5_SharedExp => Self::R9G9B9E5SharedExp,
            D::R8G8_B8G8_UNorm => Self::R8G8B8G8Unorm,
            D::G8R8_G8B8_UNorm => Self::G8R8G8B8Unorm,
            D::BC1_Typeless => Self::Bc1Typeless,
            D::BC1_UNorm => Self::Bc1Unorm,
            D::BC1_UNorm_sRGB => Self::Bc1UnormSrgb,
            D::BC2_Typeless => Self::Bc2Typeless,
            D::BC2_UNorm => Self::Bc2Unorm,
            D::BC2_UNorm_sRGB => Self::Bc2UnormSrgb,
            D::BC3_Typeless => Self::Bc3Typeless,
            D::BC3_UNorm => Self::Bc3Unorm,
            D::BC3_UNorm_sRGB => Self::Bc3UnormSrgb,
            D::BC4_Typeless => Self::Bc4Typeless,
            D::BC4_UNorm => Self::Bc4Unorm,
            D::BC4_SNorm => Self::Bc4Snorm,
            D::BC5_Typeless => Self::Bc5Typeless,
            D::BC5_UNorm => Self::Bc5Unorm,
            D::BC5_SNorm => Self::Bc5Snorm,
            D::B5G6R5_UNorm => Self::B5G6R5Unorm,
            D::B5G5R5A1_UNorm => Self::B5G5R5A1Unorm,
            D::B8G8R8A8_Typeless => Self::Bgra8Typeless,
            D::B8G8R8A8_UNorm => Self::Bgra8Unorm,
            D::B8G8R8X8_Typeless => Self::Bgrx8Typeless,
            D::B8G8R8X8_UNorm => Self::Bgrx8Unorm,
            D::R10G10B10_XR_Bias_A2_UNorm => Self::R10G10B10XrBiasA2Unorm,
            D::B8G8R8A8_UNorm_sRGB => Self::Bgra8UnormSrgb,
            D::B8G8R8X8_UNorm_sRGB => Self::Bgrx8UnormSrgb,
            D::BC6H_Typeless => Self::Bc6hTypeless,
            D::BC6H_UF16 => Self::Bc6hUf16,
            D::BC6H_SF16 => Self::Bc6hSf16,
            D::BC7_Typeless => Self::Bc7Typeless,
            D::BC7_UNorm => Self::Bc7Unorm,
            D::BC7_UNorm_sRGB => Self::Bc7UnormSrgb,
            D::AYUV => Self::Ayuv,
            D::Y410 => Self::Y410,
            D::Y416 => Self::Y416,
            D::YUY2 => Self::Yuy2,
            D::Y210 => Self::Y210,
            D::Y216 => Self::Y216,
            D::B4G4R4A4_UNorm => Self::B4G4R4A4Unorm,
            _ => return None,
        })
    }

    /// Convert this format to its exact DXGI enum variant for DDS output.
    pub fn to_dxgi(self) -> Option<DxgiFormat> {
        use DxgiFormat as D;

        Some(match self {
            Self::Unknown => return None,
            Self::R32G32B32A32Typeless => D::R32G32B32A32_Typeless,
            Self::R32G32B32A32Float => D::R32G32B32A32_Float,
            Self::R32G32B32Typeless => D::R32G32B32_Typeless,
            Self::R32G32B32Float => D::R32G32B32_Float,
            Self::R16G16B16A16Typeless => D::R16G16B16A16_Typeless,
            Self::R16G16B16A16Float => D::R16G16B16A16_Float,
            Self::R16G16B16A16Unorm => D::R16G16B16A16_UNorm,
            Self::R16G16B16A16Snorm => D::R16G16B16A16_SNorm,
            Self::R32G32Typeless => D::R32G32_Typeless,
            Self::R32G32Float => D::R32G32_Float,
            Self::R10G10B10A2Typeless => D::R10G10B10A2_Typeless,
            Self::R10G10B10A2Unorm => D::R10G10B10A2_UNorm,
            Self::R11G11B10Float => D::R11G11B10_Float,
            Self::Rgba8Typeless => D::R8G8B8A8_Typeless,
            Self::Rgba8Unorm => D::R8G8B8A8_UNorm,
            Self::Rgba8UnormSrgb => D::R8G8B8A8_UNorm_sRGB,
            Self::Rgba8Snorm => D::R8G8B8A8_SNorm,
            Self::R16G16Typeless => D::R16G16_Typeless,
            Self::R16G16Float => D::R16G16_Float,
            Self::R16G16Unorm => D::R16G16_UNorm,
            Self::R16G16Snorm => D::R16G16_SNorm,
            Self::R32Typeless => D::R32_Typeless,
            Self::R32Float => D::R32_Float,
            Self::Rg8Typeless => D::R8G8_Typeless,
            Self::Rg8Unorm => D::R8G8_UNorm,
            Self::Rg8Snorm => D::R8G8_SNorm,
            Self::R16Typeless => D::R16_Typeless,
            Self::R16Float => D::R16_Float,
            Self::R16Unorm => D::R16_UNorm,
            Self::R16Snorm => D::R16_SNorm,
            Self::R8Typeless => D::R8_Typeless,
            Self::R8Unorm => D::R8_UNorm,
            Self::R8Snorm => D::R8_SNorm,
            Self::A8Unorm => D::A8_UNorm,
            Self::R9G9B9E5SharedExp => D::R9G9B9E5_SharedExp,
            Self::R8G8B8G8Unorm => D::R8G8_B8G8_UNorm,
            Self::G8R8G8B8Unorm => D::G8R8_G8B8_UNorm,
            Self::Bc1Typeless => D::BC1_Typeless,
            Self::Bc1Unorm => D::BC1_UNorm,
            Self::Bc1UnormSrgb => D::BC1_UNorm_sRGB,
            Self::Bc2Typeless => D::BC2_Typeless,
            Self::Bc2Unorm => D::BC2_UNorm,
            Self::Bc2UnormSrgb => D::BC2_UNorm_sRGB,
            Self::Bc3Typeless => D::BC3_Typeless,
            Self::Bc3Unorm => D::BC3_UNorm,
            Self::Bc3UnormSrgb => D::BC3_UNorm_sRGB,
            Self::Bc4Typeless => D::BC4_Typeless,
            Self::Bc4Unorm => D::BC4_UNorm,
            Self::Bc4Snorm => D::BC4_SNorm,
            Self::Bc5Typeless => D::BC5_Typeless,
            Self::Bc5Unorm => D::BC5_UNorm,
            Self::Bc5Snorm => D::BC5_SNorm,
            Self::B5G6R5Unorm => D::B5G6R5_UNorm,
            Self::B5G5R5A1Unorm => D::B5G5R5A1_UNorm,
            Self::Bgra8Typeless => D::B8G8R8A8_Typeless,
            Self::Bgra8Unorm => D::B8G8R8A8_UNorm,
            Self::Bgrx8Typeless => D::B8G8R8X8_Typeless,
            Self::Bgrx8Unorm => D::B8G8R8X8_UNorm,
            Self::R10G10B10XrBiasA2Unorm => D::R10G10B10_XR_Bias_A2_UNorm,
            Self::Bgra8UnormSrgb => D::B8G8R8A8_UNorm_sRGB,
            Self::Bgrx8UnormSrgb => D::B8G8R8X8_UNorm_sRGB,
            Self::Bc6hTypeless => D::BC6H_Typeless,
            Self::Bc6hUf16 => D::BC6H_UF16,
            Self::Bc6hSf16 => D::BC6H_SF16,
            Self::Bc7Typeless => D::BC7_Typeless,
            Self::Bc7Unorm => D::BC7_UNorm,
            Self::Bc7UnormSrgb => D::BC7_UNorm_sRGB,
            Self::Ayuv => D::AYUV,
            Self::Y410 => D::Y410,
            Self::Y416 => D::Y416,
            Self::Yuy2 => D::YUY2,
            Self::Y210 => D::Y210,
            Self::Y216 => D::Y216,
            Self::B4G4R4A4Unorm => D::B4G4R4A4_UNorm,
        })
    }

    pub fn from_image_format(value: ImageFormat) -> Option<Self> {
        use ImageFormat as I;

        Some(match value {
            I::R8Unorm => Self::R8Unorm,
            I::R8Snorm => Self::R8Snorm,
            I::Rg8Unorm => Self::Rg8Unorm,
            I::Rg8Snorm => Self::Rg8Snorm,
            I::Rgba8Unorm => Self::Rgba8Unorm,
            I::Rgba8UnormSrgb => Self::Rgba8UnormSrgb,
            I::Rgba32Float => Self::R32G32B32A32Float,
            I::Rgba16Float => Self::R16G16B16A16Float,
            I::Bgr8Unorm => return None,
            I::Bgra8Unorm => Self::Bgra8Unorm,
            I::Bgra8UnormSrgb => Self::Bgra8UnormSrgb,
            I::Bgra4Unorm => Self::B4G4R4A4Unorm,
            I::BC1RgbaUnorm => Self::Bc1Unorm,
            I::BC1RgbaUnormSrgb => Self::Bc1UnormSrgb,
            I::BC2RgbaUnorm => Self::Bc2Unorm,
            I::BC2RgbaUnormSrgb => Self::Bc2UnormSrgb,
            I::BC3RgbaUnorm => Self::Bc3Unorm,
            I::BC3RgbaUnormSrgb => Self::Bc3UnormSrgb,
            I::BC4RUnorm => Self::Bc4Unorm,
            I::BC4RSnorm => Self::Bc4Snorm,
            I::BC5RgUnorm => Self::Bc5Unorm,
            I::BC5RgSnorm => Self::Bc5Snorm,
            I::BC6hRgbUfloat => Self::Bc6hUf16,
            I::BC6hRgbSfloat => Self::Bc6hSf16,
            I::BC7RgbaUnorm => Self::Bc7Unorm,
            I::BC7RgbaUnormSrgb => Self::Bc7UnormSrgb,
            I::Rgba8Snorm => Self::Rgba8Snorm,
            I::R16Unorm => Self::R16Unorm,
            I::R16Snorm => Self::R16Snorm,
            I::Rg16Unorm => Self::R16G16Unorm,
            I::Rg16Snorm => Self::R16G16Snorm,
            I::Rgba16Unorm => Self::R16G16B16A16Unorm,
            I::Rgba16Snorm => Self::R16G16B16A16Snorm,
            I::R16Float => Self::R16Float,
            I::Rg16Float => Self::R16G16Float,
            I::R32Float => Self::R32Float,
            I::Rg32Float => Self::R32G32Float,
            I::Rgb32Float => Self::R32G32B32Float,
            I::Bgr5A1Unorm => Self::B5G5R5A1Unorm,
            _ => return None,
        })
    }

    pub fn image_format(self) -> Option<ImageFormat> {
        use Format as F;

        Some(match self {
            F::R8Unorm | F::R8Typeless => ImageFormat::R8Unorm,
            F::R8Snorm => ImageFormat::R8Snorm,
            F::Rg8Unorm | F::Rg8Typeless => ImageFormat::Rg8Unorm,
            F::Rg8Snorm => ImageFormat::Rg8Snorm,
            F::Rgba8Unorm | F::Rgba8Typeless => ImageFormat::Rgba8Unorm,
            F::Rgba8UnormSrgb => ImageFormat::Rgba8UnormSrgb,
            F::Rgba8Snorm => ImageFormat::Rgba8Snorm,
            F::R32G32B32A32Float | F::R32G32B32A32Typeless => ImageFormat::Rgba32Float,
            F::R16G16B16A16Float => ImageFormat::Rgba16Float,
            F::R16Unorm | F::R16Typeless => ImageFormat::R16Unorm,
            F::R16Snorm => ImageFormat::R16Snorm,
            F::R16Float => ImageFormat::R16Float,
            F::R16G16Unorm | F::R16G16Typeless => ImageFormat::Rg16Unorm,
            F::R16G16Snorm => ImageFormat::Rg16Snorm,
            F::R16G16Float => ImageFormat::Rg16Float,
            F::R16G16B16A16Unorm | F::R16G16B16A16Typeless => ImageFormat::Rgba16Unorm,
            F::R16G16B16A16Snorm => ImageFormat::Rgba16Snorm,
            F::R32Float | F::R32Typeless => ImageFormat::R32Float,
            F::R32G32Float | F::R32G32Typeless => ImageFormat::Rg32Float,
            F::R32G32B32Float | F::R32G32B32Typeless => ImageFormat::Rgb32Float,
            F::Bgra8Unorm | F::Bgra8Typeless => ImageFormat::Bgra8Unorm,
            F::Bgra8UnormSrgb => ImageFormat::Bgra8UnormSrgb,
            F::B4G4R4A4Unorm => ImageFormat::Bgra4Unorm,
            F::B5G5R5A1Unorm => ImageFormat::Bgr5A1Unorm,
            F::Bc1Unorm | F::Bc1Typeless => ImageFormat::BC1RgbaUnorm,
            F::Bc1UnormSrgb => ImageFormat::BC1RgbaUnormSrgb,
            F::Bc2Unorm | F::Bc2Typeless => ImageFormat::BC2RgbaUnorm,
            F::Bc2UnormSrgb => ImageFormat::BC2RgbaUnormSrgb,
            F::Bc3Unorm | F::Bc3Typeless => ImageFormat::BC3RgbaUnorm,
            F::Bc3UnormSrgb => ImageFormat::BC3RgbaUnormSrgb,
            F::Bc4Unorm | F::Bc4Typeless => ImageFormat::BC4RUnorm,
            F::Bc4Snorm => ImageFormat::BC4RSnorm,
            F::Bc5Unorm | F::Bc5Typeless => ImageFormat::BC5RgUnorm,
            F::Bc5Snorm => ImageFormat::BC5RgSnorm,
            F::Bc6hUf16 | F::Bc6hTypeless => ImageFormat::BC6hRgbUfloat,
            F::Bc6hSf16 => ImageFormat::BC6hRgbSfloat,
            F::Bc7Unorm | F::Bc7Typeless => ImageFormat::BC7RgbaUnorm,
            F::Bc7UnormSrgb => ImageFormat::BC7RgbaUnormSrgb,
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
}

#[cfg(test)]
mod tests {
    use super::Format;
    use image_dds::ddsfile::DxgiFormat;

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
            Format::from_dxgi(DxgiFormat::BC1_Typeless),
            Some(Format::Bc1Typeless)
        );
        assert_eq!(
            Format::Bc1Typeless.to_dxgi(),
            Some(DxgiFormat::BC1_Typeless)
        );
        assert_eq!(
            Format::Bc1Typeless.image_format(),
            Some(image_dds::ImageFormat::BC1RgbaUnorm)
        );
    }
}
