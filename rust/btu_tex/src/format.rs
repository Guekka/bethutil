use image_dds::ImageFormat;
use num_traits::{FromPrimitive, ToPrimitive};

pub use image_dds::ddsfile::DxgiFormat as Format;

/// Converts a raw DXGI value to the exact enum variant when it is known.
///
/// This is only needed at file and API boundaries, where DDS headers store the
/// format as a number. Internal format handling uses `Format` variants.
pub fn dxgi_format_from_raw(raw: i32) -> Option<Format> {
    let raw = u32::try_from(raw).ok()?;
    Format::from_u32(raw)
}

/// Converts a DXGI format value into its signed representation used in raw
/// metadata. `Force_UInt` is the only DXGI value outside `i32`'s positive
/// range, and its bit-preserving representation is `-1`.
pub fn dxgi_format_to_raw(format: Format) -> i32 {
    format
        .to_i32()
        .or_else(|| {
            format
                .to_u32()
                .map(|value| i32::from_ne_bytes(value.to_ne_bytes()))
        })
        .unwrap_or_default()
}

/// Maps recognized DXGI formats to the subset this texture processor can
/// interpret. Typeless values are normalized to their matching typed format.
pub fn processing_format(format: Format) -> Option<Format> {
    use Format as F;
    Some(match format {
        F::R32G32B32A32_Typeless | F::R32G32B32A32_Float => F::R32G32B32A32_Float,
        F::R32G32B32_Typeless | F::R32G32B32_Float => F::R32G32B32_Float,
        F::R16G16B16A16_Typeless | F::R16G16B16A16_UNorm => F::R16G16B16A16_UNorm,
        F::R16G16B16A16_Float => F::R16G16B16A16_Float,
        F::R16G16B16A16_SNorm => F::R16G16B16A16_SNorm,
        F::R32G32_Typeless | F::R32G32_Float => F::R32G32_Float,
        F::R10G10B10A2_Typeless | F::R10G10B10A2_UNorm => F::R10G10B10A2_UNorm,
        F::R11G11B10_Float => F::R11G11B10_Float,
        F::R8G8B8A8_Typeless | F::R8G8B8A8_UNorm => F::R8G8B8A8_UNorm,
        F::R8G8B8A8_UNorm_sRGB => F::R8G8B8A8_UNorm_sRGB,
        F::R8G8B8A8_SNorm => F::R8G8B8A8_SNorm,
        F::R16G16_Float => F::R16G16_Float,
        F::R16G16_Typeless | F::R16G16_UNorm => F::R16G16_UNorm,
        F::R32_Typeless | F::R32_Float => F::R32_Float,
        F::R8G8_Typeless | F::R8G8_UNorm => F::R8G8_UNorm,
        F::R8G8_SNorm => F::R8G8_SNorm,
        F::R16_Float => F::R16_Float,
        F::R16_Typeless | F::R16_UNorm => F::R16_UNorm,
        F::R16_SNorm => F::R16_SNorm,
        F::R8_Typeless | F::R8_UNorm => F::R8_UNorm,
        F::R8_SNorm => F::R8_SNorm,
        F::A8_UNorm => F::A8_UNorm,
        F::R9G9B9E5_SharedExp => F::R9G9B9E5_SharedExp,
        F::R8G8_B8G8_UNorm => F::R8G8_B8G8_UNorm,
        F::G8R8_G8B8_UNorm => F::G8R8_G8B8_UNorm,
        F::BC1_Typeless | F::BC1_UNorm => F::BC1_UNorm,
        F::BC1_UNorm_sRGB => F::BC1_UNorm_sRGB,
        F::BC3_Typeless | F::BC3_UNorm => F::BC3_UNorm,
        F::BC3_UNorm_sRGB => F::BC3_UNorm_sRGB,
        F::BC4_Typeless | F::BC4_UNorm => F::BC4_UNorm,
        F::BC4_SNorm => F::BC4_SNorm,
        F::BC5_Typeless | F::BC5_UNorm => F::BC5_UNorm,
        F::BC5_SNorm => F::BC5_SNorm,
        F::B5G6R5_UNorm => F::B5G6R5_UNorm,
        F::B5G5R5A1_UNorm => F::B5G5R5A1_UNorm,
        F::B8G8R8A8_UNorm | F::B8G8R8A8_Typeless => F::B8G8R8A8_UNorm,
        F::B8G8R8X8_UNorm => F::B8G8R8X8_UNorm,
        F::R10G10B10_XR_Bias_A2_UNorm => F::R10G10B10_XR_Bias_A2_UNorm,
        F::B8G8R8A8_UNorm_sRGB => F::B8G8R8A8_UNorm_sRGB,
        F::B8G8R8X8_UNorm_sRGB => F::B8G8R8X8_UNorm_sRGB,
        F::BC7_Typeless | F::BC7_UNorm => F::BC7_UNorm,
        F::BC7_UNorm_sRGB => F::BC7_UNorm_sRGB,
        F::AYUV => F::AYUV,
        F::Y410 => F::Y410,
        F::Y416 => F::Y416,
        F::YUY2 => F::YUY2,
        F::Y210 => F::Y210,
        F::Y216 => F::Y216,
        F::B4G4R4A4_UNorm => F::B4G4R4A4_UNorm,
        _ => return None,
    })
}

pub fn format_from_image_format(value: ImageFormat) -> Option<Format> {
    use Format as F;
    Some(match value {
        ImageFormat::R8Unorm => F::R8_UNorm,
        ImageFormat::R8Snorm => F::R8_SNorm,
        ImageFormat::Rg8Unorm => F::R8G8_UNorm,
        ImageFormat::Rg8Snorm => F::R8G8_SNorm,
        ImageFormat::Rgba8Unorm => F::R8G8B8A8_UNorm,
        ImageFormat::Rgba8UnormSrgb => F::R8G8B8A8_UNorm_sRGB,
        ImageFormat::Rgba32Float => F::R32G32B32A32_Float,
        ImageFormat::Rgba16Float => F::R16G16B16A16_Float,
        ImageFormat::Bgr8Unorm => return None,
        ImageFormat::Bgra8Unorm => F::B8G8R8A8_UNorm,
        ImageFormat::Bgra8UnormSrgb => F::B8G8R8A8_UNorm_sRGB,
        ImageFormat::Bgra4Unorm => F::B4G4R4A4_UNorm,
        ImageFormat::BC1RgbaUnorm => F::BC1_UNorm,
        ImageFormat::BC1RgbaUnormSrgb => F::BC1_UNorm_sRGB,
        ImageFormat::BC3RgbaUnorm => F::BC3_UNorm,
        ImageFormat::BC3RgbaUnormSrgb => F::BC3_UNorm_sRGB,
        ImageFormat::BC4RUnorm => F::BC4_UNorm,
        ImageFormat::BC4RSnorm => F::BC4_SNorm,
        ImageFormat::BC5RgUnorm => F::BC5_UNorm,
        ImageFormat::BC5RgSnorm => F::BC5_SNorm,
        ImageFormat::BC7RgbaUnorm => F::BC7_UNorm,
        ImageFormat::BC7RgbaUnormSrgb => F::BC7_UNorm_sRGB,
        ImageFormat::Rgba8Snorm => F::R8G8B8A8_SNorm,
        ImageFormat::R16Unorm => F::R16_UNorm,
        ImageFormat::R16Snorm => F::R16_SNorm,
        ImageFormat::Rg16Unorm => F::R16G16_UNorm,
        ImageFormat::Rgba16Unorm => F::R16G16B16A16_UNorm,
        ImageFormat::Rgba16Snorm => F::R16G16B16A16_SNorm,
        ImageFormat::R16Float => F::R16_Float,
        ImageFormat::Rg16Float => F::R16G16_Float,
        ImageFormat::R32Float => F::R32_Float,
        ImageFormat::Rg32Float => F::R32G32_Float,
        ImageFormat::Rgb32Float => F::R32G32B32_Float,
        ImageFormat::Bgr5A1Unorm => F::B5G5R5A1_UNorm,
        _ => return None,
    })
}

pub fn image_format(format: Format) -> Option<ImageFormat> {
    use Format as F;
    Some(match format {
        F::R8_UNorm => ImageFormat::R8Unorm,
        F::R8_SNorm => ImageFormat::R8Snorm,
        F::R8G8_UNorm => ImageFormat::Rg8Unorm,
        F::R8G8_SNorm => ImageFormat::Rg8Snorm,
        F::R8G8B8A8_UNorm => ImageFormat::Rgba8Unorm,
        F::R8G8B8A8_UNorm_sRGB => ImageFormat::Rgba8UnormSrgb,
        F::R8G8B8A8_SNorm => ImageFormat::Rgba8Snorm,
        F::R32G32B32A32_Float => ImageFormat::Rgba32Float,
        F::R16G16B16A16_Float => ImageFormat::Rgba16Float,
        F::R16_UNorm => ImageFormat::R16Unorm,
        F::R16_SNorm => ImageFormat::R16Snorm,
        F::R16_Float => ImageFormat::R16Float,
        F::R16G16_UNorm => ImageFormat::Rg16Unorm,
        F::R16G16_Float => ImageFormat::Rg16Float,
        F::R16G16B16A16_UNorm => ImageFormat::Rgba16Unorm,
        F::R16G16B16A16_SNorm => ImageFormat::Rgba16Snorm,
        F::R32_Float => ImageFormat::R32Float,
        F::R32G32_Float => ImageFormat::Rg32Float,
        F::R32G32B32_Float => ImageFormat::Rgb32Float,
        F::B8G8R8A8_UNorm => ImageFormat::Bgra8Unorm,
        F::B8G8R8A8_UNorm_sRGB => ImageFormat::Bgra8UnormSrgb,
        F::B4G4R4A4_UNorm => ImageFormat::Bgra4Unorm,
        F::B5G5R5A1_UNorm => ImageFormat::Bgr5A1Unorm,
        F::BC1_UNorm => ImageFormat::BC1RgbaUnorm,
        F::BC1_UNorm_sRGB => ImageFormat::BC1RgbaUnormSrgb,
        F::BC3_UNorm => ImageFormat::BC3RgbaUnorm,
        F::BC3_UNorm_sRGB => ImageFormat::BC3RgbaUnormSrgb,
        F::BC4_UNorm => ImageFormat::BC4RUnorm,
        F::BC4_SNorm => ImageFormat::BC4RSnorm,
        F::BC5_UNorm => ImageFormat::BC5RgUnorm,
        F::BC5_SNorm => ImageFormat::BC5RgSnorm,
        F::BC7_UNorm => ImageFormat::BC7RgbaUnorm,
        F::BC7_UNorm_sRGB => ImageFormat::BC7RgbaUnormSrgb,
        _ => return None,
    })
}
