use image_dds::{ddsfile::DataFormat, ImageFormat};

pub use image_dds::ddsfile::DxgiFormat as Format;

/// Helpers for DXGI formats used by the texture pipeline.
pub trait FormatExt: Sized {
    /// Keep the DXGI variants bethutil knows how to preserve or process.
    fn from_dxgi(value: Format) -> Option<Format>;
    fn from_image_format(value: ImageFormat) -> Option<Format>;
    fn image_format(self) -> Option<ImageFormat>;
    fn to_dxgi(self) -> Option<Format>;
    fn is_compressed(self) -> bool;
    fn has_alpha(self) -> bool;
}

impl FormatExt for Format {
    fn from_dxgi(value: Format) -> Option<Format> {
        is_known_format(value).then_some(value)
    }

    fn from_image_format(value: ImageFormat) -> Option<Format> {
        image_dds::dxgi_from_image_format(value)
    }

    fn image_format(self) -> Option<ImageFormat> {
        image_dds::image_format_from_dxgi(self)
            .or_else(|| default_typed_format(self).and_then(image_dds::image_format_from_dxgi))
    }

    fn to_dxgi(self) -> Option<Format> {
        is_known_format(self)
            .then_some(self)
            .filter(|format| *format != Self::Unknown)
    }

    fn is_compressed(self) -> bool {
        self.get_block_size().is_some()
    }

    fn has_alpha(self) -> bool {
        use Format as F;
        matches!(
            self,
            F::R32G32B32A32_Typeless
                | F::R32G32B32A32_Float
                | F::R16G16B16A16_Typeless
                | F::R16G16B16A16_Float
                | F::R16G16B16A16_UNorm
                | F::R16G16B16A16_SNorm
                | F::R10G10B10A2_Typeless
                | F::R10G10B10A2_UNorm
                | F::R8G8B8A8_Typeless
                | F::R8G8B8A8_UNorm
                | F::R8G8B8A8_UNorm_sRGB
                | F::R8G8B8A8_SNorm
                | F::A8_UNorm
                | F::BC1_Typeless
                | F::BC1_UNorm
                | F::BC1_UNorm_sRGB
                | F::BC2_Typeless
                | F::BC2_UNorm
                | F::BC2_UNorm_sRGB
                | F::BC3_Typeless
                | F::BC3_UNorm
                | F::BC3_UNorm_sRGB
                | F::B5G5R5A1_UNorm
                | F::B8G8R8A8_Typeless
                | F::B8G8R8A8_UNorm
                | F::B8G8R8A8_UNorm_sRGB
                | F::BC7_Typeless
                | F::BC7_UNorm
                | F::BC7_UNorm_sRGB
                | F::AYUV
                | F::Y410
                | F::Y416
                | F::B4G4R4A4_UNorm
        )
    }
}

/// Preserve bethutil's existing interpretation of DXGI typeless formats.
fn default_typed_format(format: Format) -> Option<Format> {
    use Format as F;
    Some(match format {
        F::R8_Typeless => F::R8_UNorm,
        F::R8G8_Typeless => F::R8G8_UNorm,
        F::R8G8B8A8_Typeless => F::R8G8B8A8_UNorm,
        F::R32G32B32A32_Typeless => F::R32G32B32A32_Float,
        F::R16G16B16A16_Typeless => F::R16G16B16A16_UNorm,
        F::B8G8R8A8_Typeless => F::B8G8R8A8_UNorm,
        F::BC1_Typeless => F::BC1_UNorm,
        F::BC2_Typeless => F::BC2_UNorm,
        F::BC3_Typeless => F::BC3_UNorm,
        F::BC4_Typeless => F::BC4_UNorm,
        F::BC5_Typeless => F::BC5_UNorm,
        F::BC6H_Typeless => F::BC6H_UF16,
        F::BC7_Typeless => F::BC7_UNorm,
        F::R16_Typeless => F::R16_UNorm,
        F::R16G16_Typeless => F::R16G16_UNorm,
        F::R32_Typeless => F::R32_Float,
        F::R32G32_Typeless => F::R32G32_Float,
        F::R32G32B32_Typeless => F::R32G32B32_Float,
        _ => return None,
    })
}

fn is_known_format(format: Format) -> bool {
    use Format as F;
    format == F::Unknown
        || format.image_format().is_some()
        || matches!(
            format,
            F::R10G10B10A2_Typeless
                | F::R10G10B10A2_UNorm
                | F::R11G11B10_Float
                | F::A8_UNorm
                | F::R9G9B9E5_SharedExp
                | F::R8G8_B8G8_UNorm
                | F::G8R8_G8B8_UNorm
                | F::B5G6R5_UNorm
                | F::B8G8R8X8_Typeless
                | F::B8G8R8X8_UNorm
                | F::R10G10B10_XR_Bias_A2_UNorm
                | F::B8G8R8X8_UNorm_sRGB
                | F::AYUV
                | F::Y410
                | F::Y416
                | F::YUY2
                | F::Y210
                | F::Y216
        )
}

#[cfg(test)]
mod tests {
    use super::{Format, FormatExt};
    use image_dds::ImageFormat;

    #[test]
    fn format_properties_are_typed() {
        assert!(Format::BC1_Typeless.is_compressed());
        assert!(Format::BC7_UNorm.is_compressed());
        assert!(!Format::R8G8B8A8_UNorm.is_compressed());
        assert!(Format::R8G8B8A8_UNorm.has_alpha());
        assert!(Format::AYUV.has_alpha());
        assert!(!Format::B8G8R8X8_UNorm.has_alpha());
    }

    #[test]
    fn image_dds_format_mappings_preserve_typeless_fallback() {
        assert_eq!(
            Format::from_image_format(ImageFormat::BC1RgbaUnorm),
            Some(Format::BC1_UNorm)
        );
        assert_eq!(
            Format::BC1_UNorm.image_format(),
            Some(ImageFormat::BC1RgbaUnorm)
        );
        assert_eq!(Format::from_image_format(ImageFormat::Bgr8Unorm), None);

        assert_eq!(Format::from_dxgi(Format::Unknown), Some(Format::Unknown));
        assert_eq!(Format::Unknown.to_dxgi(), None);
        assert_eq!(
            Format::from_dxgi(Format::BC1_Typeless),
            Some(Format::BC1_Typeless)
        );
        assert_eq!(
            Format::BC1_Typeless.image_format(),
            Some(ImageFormat::BC1RgbaUnorm)
        );
    }
}
