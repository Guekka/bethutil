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

macro_rules! dxgi_format_conversions {
    ($($dxgi:ident => $format:ident,)*) => {
        /// Convert a DXGI format to the subset represented here. Unknown maps
        /// to `Format::Unknown`; valid but unsupported DXGI formats return `None`.
        pub fn from_dxgi(value: DxgiFormat) -> Option<Self> {
            use DxgiFormat as D;

            Some(match value {
                D::Unknown => Self::Unknown,
                $(D::$dxgi => Self::$format,)*
                _ => return None,
            })
        }

        /// Convert this format to its exact DXGI variant for DDS output.
        pub fn to_dxgi(self) -> Option<DxgiFormat> {
            use DxgiFormat as D;

            match self {
                Self::Unknown => None,
                $(Self::$format => Some(D::$dxgi),)*
            }
        }
    };
}

impl Format {
    dxgi_format_conversions! {
        R32G32B32A32_Typeless => R32G32B32A32Typeless,
        R32G32B32A32_Float => R32G32B32A32Float,
        R32G32B32_Typeless => R32G32B32Typeless,
        R32G32B32_Float => R32G32B32Float,
        R16G16B16A16_Typeless => R16G16B16A16Typeless,
        R16G16B16A16_Float => R16G16B16A16Float,
        R16G16B16A16_UNorm => R16G16B16A16Unorm,
        R16G16B16A16_SNorm => R16G16B16A16Snorm,
        R32G32_Typeless => R32G32Typeless,
        R32G32_Float => R32G32Float,
        R10G10B10A2_Typeless => R10G10B10A2Typeless,
        R10G10B10A2_UNorm => R10G10B10A2Unorm,
        R11G11B10_Float => R11G11B10Float,
        R8G8B8A8_Typeless => Rgba8Typeless,
        R8G8B8A8_UNorm => Rgba8Unorm,
        R8G8B8A8_UNorm_sRGB => Rgba8UnormSrgb,
        R8G8B8A8_SNorm => Rgba8Snorm,
        R16G16_Typeless => R16G16Typeless,
        R16G16_Float => R16G16Float,
        R16G16_UNorm => R16G16Unorm,
        R16G16_SNorm => R16G16Snorm,
        R32_Typeless => R32Typeless,
        R32_Float => R32Float,
        R8G8_Typeless => Rg8Typeless,
        R8G8_UNorm => Rg8Unorm,
        R8G8_SNorm => Rg8Snorm,
        R16_Typeless => R16Typeless,
        R16_Float => R16Float,
        R16_UNorm => R16Unorm,
        R16_SNorm => R16Snorm,
        R8_Typeless => R8Typeless,
        R8_UNorm => R8Unorm,
        R8_SNorm => R8Snorm,
        A8_UNorm => A8Unorm,
        R9G9B9E5_SharedExp => R9G9B9E5SharedExp,
        R8G8_B8G8_UNorm => R8G8B8G8Unorm,
        G8R8_G8B8_UNorm => G8R8G8B8Unorm,
        BC1_Typeless => Bc1Typeless,
        BC1_UNorm => Bc1Unorm,
        BC1_UNorm_sRGB => Bc1UnormSrgb,
        BC2_Typeless => Bc2Typeless,
        BC2_UNorm => Bc2Unorm,
        BC2_UNorm_sRGB => Bc2UnormSrgb,
        BC3_Typeless => Bc3Typeless,
        BC3_UNorm => Bc3Unorm,
        BC3_UNorm_sRGB => Bc3UnormSrgb,
        BC4_Typeless => Bc4Typeless,
        BC4_UNorm => Bc4Unorm,
        BC4_SNorm => Bc4Snorm,
        BC5_Typeless => Bc5Typeless,
        BC5_UNorm => Bc5Unorm,
        BC5_SNorm => Bc5Snorm,
        B5G6R5_UNorm => B5G6R5Unorm,
        B5G5R5A1_UNorm => B5G5R5A1Unorm,
        B8G8R8A8_Typeless => Bgra8Typeless,
        B8G8R8A8_UNorm => Bgra8Unorm,
        B8G8R8X8_Typeless => Bgrx8Typeless,
        B8G8R8X8_UNorm => Bgrx8Unorm,
        R10G10B10_XR_Bias_A2_UNorm => R10G10B10XrBiasA2Unorm,
        B8G8R8A8_UNorm_sRGB => Bgra8UnormSrgb,
        B8G8R8X8_UNorm_sRGB => Bgrx8UnormSrgb,
        BC6H_Typeless => Bc6hTypeless,
        BC6H_UF16 => Bc6hUf16,
        BC6H_SF16 => Bc6hSf16,
        BC7_Typeless => Bc7Typeless,
        BC7_UNorm => Bc7Unorm,
        BC7_UNorm_sRGB => Bc7UnormSrgb,
        AYUV => Ayuv,
        Y410 => Y410,
        Y416 => Y416,
        YUY2 => Yuy2,
        Y210 => Y210,
        Y216 => Y216,
        B4G4R4A4_UNorm => B4G4R4A4Unorm,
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
            Format::from_dxgi(DxgiFormat::Unknown),
            Some(Format::Unknown)
        );
        assert_eq!(Format::Unknown.to_dxgi(), None);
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
