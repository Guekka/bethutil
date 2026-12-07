use image_dds::ddsfile::DataFormat;

use crate::Format;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureType {
    Diffuse,
    Normal,
    Cube,
    Specular,
    Glow,
    Parallax,
    ModelSpaceNormal,
    Backlight,
    Skin,
    EnvironmentMask,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BestFormatFor {
    pub uncompressed: Format,
    pub uncompressed_without_alpha: Format,
    pub compressed: Format,
    pub compressed_without_alpha: Format,
}

impl Default for BestFormatFor {
    fn default() -> Self {
        Self {
            uncompressed: Format::Unknown,
            uncompressed_without_alpha: Format::Unknown,
            compressed: Format::Unknown,
            compressed_without_alpha: Format::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GuessBestFormatArgs {
    pub opaque_alpha: bool,
    pub allow_compressed: bool,
    pub force_alpha: bool,
}

pub fn guess_texture_type(path: &[u8]) -> Option<TextureType> {
    if path.len() < 6 || !path.ends_with(b".dds") {
        return None;
    }
    guess_texture_type_from_stem(&path[..path.len() - 4])
}

pub(crate) fn guess_texture_type_from_path(path: &[u8]) -> Option<TextureType> {
    let filename = path
        .iter()
        .rposition(|byte| matches!(*byte, b'/' | b'\\'))
        .map_or(path, |index| &path[index + 1..]);
    let extension_start = filename.iter().rposition(|byte| *byte == b'.')?;
    guess_texture_type_from_stem(&filename[..extension_start])
}

fn guess_texture_type_from_stem(stem: &[u8]) -> Option<TextureType> {
    if stem.len() < 2 {
        return None;
    }
    let Some(separator) = stem.iter().rposition(|byte| *byte == b'_') else {
        return Some(TextureType::Diffuse);
    };
    let suffix = &stem[separator + 1..];
    if suffix.eq_ignore_ascii_case(b"n") {
        Some(TextureType::Normal)
    } else if suffix.eq_ignore_ascii_case(b"s") {
        Some(TextureType::Specular)
    } else if suffix.eq_ignore_ascii_case(b"d") {
        Some(TextureType::Diffuse)
    } else if suffix.eq_ignore_ascii_case(b"g") {
        Some(TextureType::Glow)
    } else if suffix.eq_ignore_ascii_case(b"p") {
        Some(TextureType::Parallax)
    } else if suffix.eq_ignore_ascii_case(b"e") {
        Some(TextureType::Cube)
    } else if suffix.eq_ignore_ascii_case(b"msn") {
        Some(TextureType::ModelSpaceNormal)
    } else if suffix.eq_ignore_ascii_case(b"b") {
        Some(TextureType::Backlight)
    } else if suffix.eq_ignore_ascii_case(b"sk") {
        Some(TextureType::Skin)
    } else if suffix.eq_ignore_ascii_case(b"em") || suffix.eq_ignore_ascii_case(b"m") {
        Some(TextureType::EnvironmentMask)
    } else {
        None
    }
}

pub fn format_is_compressed(format: Format) -> bool {
    format.get_block_size().is_some()
}

pub fn format_has_alpha(format: Format) -> bool {
    matches!(
        format,
        Format::R32G32B32A32_Typeless
            | Format::R32G32B32A32_Float
            | Format::R32G32B32A32_UInt
            | Format::R32G32B32A32_SInt
            | Format::R16G16B16A16_Typeless
            | Format::R16G16B16A16_Float
            | Format::R16G16B16A16_UNorm
            | Format::R16G16B16A16_UInt
            | Format::R16G16B16A16_SNorm
            | Format::R16G16B16A16_SInt
            | Format::R10G10B10A2_Typeless
            | Format::R10G10B10A2_UNorm
            | Format::R10G10B10A2_UInt
            | Format::R8G8B8A8_Typeless
            | Format::R8G8B8A8_UNorm
            | Format::R8G8B8A8_UNorm_sRGB
            | Format::R8G8B8A8_UInt
            | Format::R8G8B8A8_SNorm
            | Format::R8G8B8A8_SInt
            | Format::A8_UNorm
            | Format::B5G5R5A1_UNorm
            | Format::B8G8R8A8_UNorm
            | Format::B8G8R8A8_UNorm_sRGB
            | Format::B4G4R4A4_UNorm
            | Format::BC1_Typeless
            | Format::BC1_UNorm
            | Format::BC1_UNorm_sRGB
            | Format::BC2_Typeless
            | Format::BC2_UNorm
            | Format::BC2_UNorm_sRGB
            | Format::BC3_Typeless
            | Format::BC3_UNorm
            | Format::BC3_UNorm_sRGB
            | Format::BC7_Typeless
            | Format::BC7_UNorm
            | Format::BC7_UNorm_sRGB
            | Format::AYUV
            | Format::Y410
            | Format::Y416
    )
}

pub fn guess_best_format(
    current_format: Format,
    formats: BestFormatFor,
    guess: GuessBestFormatArgs,
) -> Format {
    let compressed = guess.allow_compressed || format_is_compressed(current_format);
    let alpha = !guess.opaque_alpha || guess.force_alpha;
    match (compressed, alpha) {
        (true, true) => formats.compressed,
        (true, false) => formats.compressed_without_alpha,
        (false, true) => formats.uncompressed,
        (false, false) => formats.uncompressed_without_alpha,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_name_suffixes_match_the_cpp_rules() {
        assert_eq!(
            guess_texture_type(b"some_name_n.dds"),
            Some(TextureType::Normal)
        );
        assert_eq!(
            guess_texture_type(b"some_name_MSN.dds"),
            Some(TextureType::ModelSpaceNormal)
        );
        assert_eq!(
            guess_texture_type(b"some_name_em.dds"),
            Some(TextureType::EnvironmentMask)
        );
        assert_eq!(guess_texture_type(b"some_name.dds"), None);
        assert_eq!(
            guess_texture_type(b"somename.dds"),
            Some(TextureType::Diffuse)
        );
        assert_eq!(guess_texture_type(b"somename.DDS"), None);
    }

    #[test]
    fn dxgi_format_flags_match_existing_classification() {
        assert!(format_is_compressed(Format::BC1_Typeless));
        assert!(format_is_compressed(Format::BC7_UNorm));
        assert!(format_is_compressed(Format::BC2_Typeless));
        assert!(format_is_compressed(Format::BC6H_Typeless));
        assert!(!format_is_compressed(Format::R8G8B8A8_UNorm));
        assert!(format_has_alpha(Format::R8G8B8A8_UNorm));
        assert!(format_has_alpha(Format::BC2_UNorm));
        assert!(format_has_alpha(Format::AYUV));
        assert!(!format_has_alpha(Format::B8G8R8X8_UNorm));
        assert!(!format_has_alpha(Format::B8G8R8A8_Typeless));
    }
}
