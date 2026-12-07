use crate::{
    dimension::{
        compute_resize_dimension, compute_resize_dimension_ratio, is_pow2, optimal_mip_count,
        Dimension, ResizeRatio,
    },
    formats::{
        format_has_alpha, format_is_compressed, guess_texture_type_from_path, BestFormatFor,
        TextureType,
    },
    Format, Texture, TextureError,
};

#[derive(Clone, Debug)]
pub enum ResizeSpec {
    None,
    Ratio(ResizeRatio),
    Target(Dimension),
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub game: u8,
    pub compress: bool,
    pub resize: ResizeSpec,
    pub mipmaps: bool,
    pub use_format_whitelist: bool,
    pub allowed_formats: Vec<i32>,
    pub output_format: BestFormatFor,
    pub landscape_textures: Vec<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OptimizationSteps {
    pub resize: Option<Dimension>,
    pub add_transparent_alpha: bool,
    pub mipmaps: bool,
    pub best_format: i32,
    pub convert: bool,
}

impl Settings {
    pub fn for_game(game: u8) -> Self {
        let is_sse_family = matches!(game, 4..=6);
        let actual_game = if game == 7 { 0 } else { game.min(7) };
        let mut settings = Self {
            game: actual_game,
            compress: false,
            resize: ResizeSpec::None,
            mipmaps: true,
            use_format_whitelist: true,
            allowed_formats: vec![77, 71, 28, 87, 88],
            output_format: BestFormatFor {
                uncompressed: 87,
                uncompressed_opaque: 28,
                compressed: 77,
                compressed_opaque: 71,
            },
            landscape_textures: Vec::new(),
        };

        if is_sse_family {
            settings.compress = true;
            settings.allowed_formats = vec![98, 83, 77, 71, 28, 87, 88];
            settings.output_format.compressed = 98;
            settings.output_format.compressed_opaque = 98;
            settings.game = actual_game;
        }

        settings
    }
}

pub fn compute_texture_steps(
    texture: &Texture,
    path: &[u8],
    settings: &Settings,
) -> OptimizationSteps {
    let info = texture.info();
    let texture_type = if info.is_cubemap != 0 {
        Some(TextureType::Cube)
    } else {
        guess_texture_type_from_path(path)
    };
    let mut result = OptimizationSteps::default();
    result.convert = conversion_required(texture, path, settings);

    if settings.compress && !format_is_compressed(info.format) {
        result.convert = true;
    }

    let dim = Dimension {
        w: info.width as usize,
        h: info.height as usize,
    };
    if let Some(target) = target_dimensions(dim, &settings.resize) {
        if target != dim {
            result.resize = Some(target);
        }
    }

    let landscape_texture = settings.game == 4 && is_landscape_texture(path, settings);
    let needs_alpha_for_format = output_format_depends_on_alpha(texture.raw_format, dim, settings)
        || (!landscape_texture
            && role_format_depends_on_alpha(texture_type, texture.raw_format, dim, settings));
    let opaque_alpha = if landscape_texture || needs_alpha_for_format {
        texture.alpha_all_opaque().unwrap_or(false)
    } else {
        true
    };
    result.add_transparent_alpha = landscape_texture && opaque_alpha;

    let optimal_mips = optimal_mip_count(dim) == info.mip_levels as usize;
    result.mipmaps =
        (settings.mipmaps && !optimal_mips) || (info.mip_levels > 1 && result.resize.is_some());

    result.best_format = best_output_format(
        texture.raw_format,
        opaque_alpha,
        dim,
        settings,
        texture_type,
        result.add_transparent_alpha,
    );
    result
}

pub fn optimize_texture(
    texture: &mut Texture,
    steps: OptimizationSteps,
) -> crate::texture::Result<()> {
    if steps.resize.is_none()
        && !steps.add_transparent_alpha
        && !steps.mipmaps
        && texture.raw_format == steps.best_format
    {
        return Ok(());
    }

    let must_decompress = format_is_compressed(texture.raw_format);
    let should_convert = steps.convert || must_decompress || !format_has_alpha(steps.best_format);

    if let Some(resize) = steps.resize {
        if resize.w > u32::MAX as usize || resize.h > u32::MAX as usize {
            return Err(TextureError::BadInput);
        }
        texture.resize(resize.w as u32, resize.h as u32)?;
    }
    if steps.add_transparent_alpha {
        texture.make_transparent_alpha()?;
    }
    if steps.mipmaps {
        texture.generate_mipmaps()?;
    }

    if should_convert && texture.raw_format != steps.best_format {
        if !format_has_alpha(steps.best_format) && !texture.alpha_all_opaque().unwrap_or(false) {
            return Err(TextureError::BadInput);
        }
        texture.convert(Format::from_raw(steps.best_format))?;
    }
    Ok(())
}

fn conversion_required(texture: &Texture, path: &[u8], settings: &Settings) -> bool {
    let forbidden =
        settings.use_format_whitelist && !settings.allowed_formats.contains(&texture.raw_format);
    let info = texture.info();
    let bad_cubemap = info.is_cubemap != 0
        && !format_is_compressed(info.format)
        && (info.alpha_mode == 3 || !format_has_alpha(info.format));
    forbidden || bad_cubemap || is_tga(path)
}

fn is_landscape_texture(path: &[u8], settings: &Settings) -> bool {
    settings
        .landscape_textures
        .iter()
        .any(|candidate| canonize_path(candidate) == canonize_path(path))
}

fn output_format_depends_on_alpha(
    current_format: i32,
    dim: Dimension,
    settings: &Settings,
) -> bool {
    let compressed =
        format_is_compressed(current_format) || (settings.compress && can_be_compressed(dim));
    if compressed {
        settings.output_format.compressed != settings.output_format.compressed_opaque
    } else {
        settings.output_format.uncompressed != settings.output_format.uncompressed_opaque
    }
}

fn role_format_depends_on_alpha(
    texture_type: Option<TextureType>,
    current_format: i32,
    dim: Dimension,
    settings: &Settings,
) -> bool {
    matches!(texture_type, Some(TextureType::Normal))
        && matches!(settings.game, 4..=6)
        && (format_is_compressed(current_format) || (settings.compress && can_be_compressed(dim)))
        && dim.w >= 4
        && dim.h >= 4
        && can_encode_bc5_normal(current_format)
}

fn best_output_format(
    current_format: i32,
    opaque_alpha: bool,
    dim: Dimension,
    settings: &Settings,
    texture_type: Option<TextureType>,
    force_alpha: bool,
) -> i32 {
    let compressed_output = format_is_compressed(current_format)
        || (settings.compress && can_be_compressed(dim));
    let needs_alpha = !opaque_alpha || force_alpha;
    let best_format = match (compressed_output, needs_alpha) {
        (true, true) => settings.output_format.compressed,
        (true, false) => settings.output_format.compressed_opaque,
        (false, true) => settings.output_format.uncompressed,
        (false, false) => settings.output_format.uncompressed_opaque,
    };

    // Skyrim Special Edition, Fallout 4, and Starfield use Direct3D 11/12.
    // Keep the older Direct3D 9 profiles on their existing BC1/BC3 policy.
    let modern_game = matches!(settings.game, 4..=6);
    if !modern_game || !compressed_output || dim.w < 4 || dim.h < 4 || force_alpha {
        return best_format;
    }

    match texture_type {
        // Tangent-space normals need two high quality channels. Preserve BC7
        // when alpha contains data (commonly a specular mask in Bethesda DDSes).
        Some(TextureType::Normal) if opaque_alpha && can_encode_bc5_normal(current_format) => {
            Format::Bc5Unorm as i32
        }
        // These roles can be scalar masks or height maps. Use BC4 only when
        // the source is explicitly single-channel; packed RGB/RGBA maps stay
        // on the game's normal BC7 policy.
        Some(
            TextureType::Parallax
            | TextureType::Specular
            | TextureType::Glow
            | TextureType::Backlight
            | TextureType::EnvironmentMask,
        ) if is_single_channel_unorm(current_format) => Format::Bc4Unorm as i32,
        // Diffuse and cubemap textures keep BC7; model-space normals also
        // retain all three direction channels.
        _ => best_format,
    }
}

fn can_encode_bc5_normal(current_format: i32) -> bool {
    matches!(
        Format::from_raw(current_format),
        Format::Rg8Unorm
            | Format::R16G16Unorm
            | Format::R16G16B16A16Unorm
            | Format::Rgba8Unorm
            | Format::Bc1Unorm
            | Format::Bc2Unorm
            | Format::Bc3Unorm
            | Format::Bc5Unorm
            | Format::Bgra8Unorm
            | Format::Bc7Unorm
    )
}

fn is_single_channel_unorm(current_format: i32) -> bool {
    matches!(
        Format::from_raw(current_format),
        Format::R8Unorm | Format::Bc4Unorm
    )
}

fn can_be_compressed(dim: Dimension) -> bool {
    dim.w >= 4 && dim.h >= 4 && is_pow2(dim.w) && is_pow2(dim.h)
}

fn target_dimensions(dim: Dimension, resize: &ResizeSpec) -> Option<Dimension> {
    match resize {
        ResizeSpec::None => None,
        ResizeSpec::Ratio(ratio) => Some(compute_resize_dimension_ratio(dim, *ratio)),
        ResizeSpec::Target(target) => Some(compute_resize_dimension(dim, *target)),
    }
}

fn is_tga(path: &[u8]) -> bool {
    let end = path
        .iter()
        .rposition(|byte| matches!(*byte, b'/' | b'\\'))
        .map_or(path, |index| &path[index + 1..]);
    end.rsplit(|byte| *byte == b'.')
        .next()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(b"tga"))
        && end.contains(&b'.')
}

fn canonize_path(path: &[u8]) -> Vec<u8> {
    let normalized = path
        .iter()
        .map(|byte| match byte {
            b'\\' => b'/',
            _ => byte.to_ascii_lowercase(),
        })
        .collect::<Vec<_>>();
    let trimmed = trim_ascii(&normalized);
    let prefix = b"textures/";
    let offset = find_subslice(trimmed, prefix).map_or(0, |index| index + prefix.len());
    trimmed[offset..].to_vec()
}

fn trim_ascii(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|byte| !byte.is_ascii_whitespace())
        .map_or(start, |index| index + 1);
    &bytes[start..end]
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dimension::Dimension, format::Format, formats::BestFormatFor, texture::TextureInfo,
    };

    fn make_texture(
        width: u32,
        height: u32,
        format: Format,
        array_size: u32,
        mip_levels: u32,
    ) -> Texture {
        Texture::create(TextureInfo {
            width,
            height,
            depth: 1,
            array_size,
            mip_levels,
            format: format as i32,
            ..TextureInfo::default()
        })
        .unwrap()
    }

    fn bare_settings() -> Settings {
        let mut settings = Settings::for_game(4);
        settings.compress = false;
        settings.resize = ResizeSpec::None;
        settings.mipmaps = false;
        settings.use_format_whitelist = false;
        settings.output_format = BestFormatFor {
            uncompressed: Format::Rgba8Unorm as i32,
            uncompressed_opaque: Format::Rgba8Unorm as i32,
            compressed: Format::Bc7Unorm as i32,
            compressed_opaque: Format::Bc5Unorm as i32,
        };
        settings
    }

    #[test]
    fn game_defaults_match_existing_presets() {
        let sse = Settings::for_game(4);
        assert!(sse.compress);
        assert_eq!(sse.output_format.compressed, 98);
        assert_eq!(sse.output_format.compressed_opaque, 98);
        assert_eq!(sse.allowed_formats, [98, 83, 77, 71, 28, 87, 88]);

        let tes3 = Settings::for_game(0);
        assert!(!tes3.compress);
        assert_eq!(tes3.output_format.compressed, 77);
        assert_eq!(Settings::for_game(7).game, 0);
    }

    #[test]
    fn canonical_paths_and_tga_detection_follow_existing_rules() {
        assert_eq!(
            canonize_path(b"A\\B\\Textures\\Land\\File.DDS"),
            b"land/file.dds"
        );
        assert_eq!(canonize_path(b"land/file.dds"), b"land/file.dds");
        assert!(is_tga(b"folder/IMAGE.TGA"));
        assert!(!is_tga(b"folder/image.tga.dds"));
    }

    #[test]
    fn optimization_steps_preserve_resize_mipmap_and_format_policy() {
        let mut texture = make_texture(512, 512, Format::Rgba8Unorm, 1, 1);
        texture.data.fill(255);
        let mut settings = bare_settings();
        settings.compress = true;
        settings.mipmaps = true;
        settings.resize = ResizeSpec::Ratio(ResizeRatio {
            ratio: 7,
            min: Dimension { w: 128, h: 128 },
        });

        let steps = compute_texture_steps(&texture, b"some/path.dds", &settings);
        assert_eq!(steps.resize, Some(Dimension { w: 128, h: 128 }));
        assert!(!steps.add_transparent_alpha);
        assert!(steps.mipmaps);
        assert_eq!(steps.best_format, Format::Bc5Unorm as i32);
        assert!(steps.convert);
    }

    #[test]
    fn role_aware_format_selection_uses_channel_efficient_game_formats() {
        let settings = Settings::for_game(4);

        let mut normal = make_texture(8, 8, Format::Rgba8Unorm, 1, 1);
        for pixel in normal.data.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        let normal_steps = compute_texture_steps(&normal, b"textures/test/rock_n.dds", &settings);
        assert_eq!(normal_steps.best_format, Format::Bc5Unorm as i32);

        let scalar = make_texture(8, 8, Format::R8Unorm, 1, 1);
        let scalar_steps = compute_texture_steps(&scalar, b"textures/test/rock_p.dds", &settings);
        assert_eq!(scalar_steps.best_format, Format::Bc4Unorm as i32);

        let diffuse = make_texture(8, 8, Format::Rgba8Unorm, 1, 1);
        let diffuse_steps = compute_texture_steps(&diffuse, b"textures/test/rock_d.dds", &settings);
        assert_eq!(diffuse_steps.best_format, Format::Bc7Unorm as i32);

        let cubemap = Texture::create(TextureInfo {
            width: 8,
            height: 8,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::Rgba8Unorm as i32,
            is_cubemap: 1,
            ..TextureInfo::default()
        })
        .unwrap();
        let cube_steps = compute_texture_steps(&cubemap, b"textures/test/sky_e.dds", &settings);
        assert_eq!(cube_steps.best_format, Format::Bc7Unorm as i32);
    }

    #[test]
    fn no_op_optimization_preserves_compressed_blocks() {
        let mut texture = make_texture(32, 32, Format::Rgba8Unorm, 1, 1);
        for (index, pixel) in texture.data.chunks_exact_mut(4).enumerate() {
            pixel.copy_from_slice(
                [
                    (index % 251) as u8,
                    ((index / 3) % 251) as u8,
                    ((index / 7) % 251) as u8,
                    255,
                ]
                .as_slice(),
            );
        }
        texture.convert(Format::Bc7Unorm).unwrap();
        let original_blocks = texture.data.clone();
        let steps = OptimizationSteps {
            best_format: Format::Bc7Unorm as i32,
            ..OptimizationSteps::default()
        };

        optimize_texture(&mut texture, steps).unwrap();

        assert_eq!(texture.data, original_blocks);
        assert_eq!(texture.format, Format::Bc7Unorm);
    }

    #[test]
    fn full_optimize_pipeline_resizes_mipmaps_and_compresses() {
        let mut texture = make_texture(512, 512, Format::Rgba8Unorm, 1, 1);
        for (index, pixel) in texture.data.chunks_exact_mut(4).enumerate() {
            pixel.copy_from_slice(&[
                (index % 251) as u8,
                ((index / 3) % 251) as u8,
                ((index / 7) % 251) as u8,
                255,
            ]);
        }
        let mut settings = bare_settings();
        settings.compress = true;
        settings.mipmaps = true;
        settings.resize = ResizeSpec::Ratio(ResizeRatio {
            ratio: 7,
            min: Dimension { w: 128, h: 128 },
        });

        let steps = compute_texture_steps(&texture, b"texture.dds", &settings);
        optimize_texture(&mut texture, steps).unwrap();
        assert_eq!(texture.width, 128);
        assert_eq!(texture.height, 128);
        assert_eq!(texture.mip_levels, 8);
        assert_eq!(texture.format, Format::Bc5Unorm);
    }

    #[test]
    fn tiny_odd_and_one_pixel_inputs_keep_valid_mip_chains() {
        let mut tiny = make_texture(3, 2, Format::Rgba8Unorm, 1, 1);
        let mut tiny_settings = bare_settings();
        tiny_settings.compress = true;
        tiny_settings.mipmaps = true;
        let tiny_steps = compute_texture_steps(&tiny, b"tiny.dds", &tiny_settings);
        assert_eq!(tiny_steps.best_format, Format::Rgba8Unorm as i32);
        assert!(tiny_steps.convert);
        assert!(tiny_steps.mipmaps);
        optimize_texture(&mut tiny, tiny_steps).unwrap();
        assert_eq!(tiny.mip_levels, 2);
        assert_eq!(tiny.format, Format::Rgba8Unorm);
        assert_eq!(tiny.mip_rgba8(0, 1).unwrap().len(), 4);

        let mut one_pixel = make_texture(1, 1, Format::Rgba8Unorm, 1, 1);
        let mut mip_settings = bare_settings();
        mip_settings.mipmaps = true;
        let steps = compute_texture_steps(&one_pixel, b"one.dds", &mip_settings);
        assert!(!steps.mipmaps);
        optimize_texture(&mut one_pixel, steps).unwrap();
        assert_eq!(one_pixel.mip_levels, 1);
    }

    #[test]
    fn resizing_partial_mip_chain_rebuilds_every_level() {
        let mut texture = make_texture(15, 9, Format::Rgba8Unorm, 1, 2);
        let mut settings = bare_settings();
        settings.resize = ResizeSpec::Target(Dimension { w: 8, h: 4 });
        let steps = compute_texture_steps(&texture, b"partial.dds", &settings);
        assert_eq!(steps.resize, Some(Dimension { w: 8, h: 4 }));
        assert!(steps.mipmaps);

        optimize_texture(&mut texture, steps).unwrap();
        assert_eq!((texture.width, texture.height), (8, 4));
        assert_eq!(texture.mip_levels, 4);
        assert_eq!(texture.mip_rgba8(0, 3).unwrap().len(), 4);
    }

    #[test]
    fn alpha_removal_rejects_nonopaque_pixels() {
        let mut texture = make_texture(4, 4, Format::Rgba8Unorm, 1, 1);
        texture.data.fill(255);
        texture.data[3] = 128;
        let steps = OptimizationSteps {
            best_format: Format::Bc5Unorm as i32,
            convert: true,
            ..OptimizationSteps::default()
        };
        assert_eq!(
            optimize_texture(&mut texture, steps),
            Err(TextureError::BadInput)
        );
    }

    #[test]
    fn landscape_rule_adds_transparent_alpha_only_for_matching_path() {
        let mut texture = make_texture(4, 4, Format::Rgba8Unorm, 1, 1);
        texture.data.fill(255);
        let mut settings = bare_settings();
        settings.landscape_textures = vec![b"landscape/file.dds".to_vec()];
        let steps = compute_texture_steps(&texture, b"textures/landscape/file.dds", &settings);
        assert!(steps.add_transparent_alpha);
        optimize_texture(&mut texture, steps).unwrap();
        assert!(texture
            .mip_rgba8(0, 0)
            .unwrap()
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 0));
    }
}
