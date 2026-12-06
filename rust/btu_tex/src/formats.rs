#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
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

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BestFormatFor {
    pub uncompressed: i32,
    pub uncompressed_without_alpha: i32,
    pub compressed: i32,
    pub compressed_without_alpha: i32,
}

#[repr(C)]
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

pub fn format_is_compressed(raw: i32) -> bool {
    matches!(raw, 70..=84 | 94..=99)
}

pub fn format_has_alpha(raw: i32) -> bool {
    matches!(
        raw,
        1..=4
            | 9..=14
            | 23..=25
            | 27..=32
            | 65
            | 86
            | 87
            | 91
            | 115
            | 70..=78
            | 97..=102
    )
}

pub fn guess_best_format(
    current_format: i32,
    formats: BestFormatFor,
    guess: GuessBestFormatArgs,
) -> i32 {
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
        assert!(format_is_compressed(70));
        assert!(format_is_compressed(98));
        assert!(!format_is_compressed(28));
        assert!(format_has_alpha(28));
        assert!(format_has_alpha(100));
        assert!(!format_has_alpha(88));
    }
}
