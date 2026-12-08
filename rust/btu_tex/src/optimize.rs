use image_dds::ddsfile::AlphaMode;

use crate::{
    dimension::{
        compute_resize_dimension, compute_resize_dimension_ratio, is_pow2, optimal_mip_count,
        Dimension, ResizeRatio,
    },
    format::dxgi_format_from_raw,
    formats::{
        format_has_alpha, format_is_compressed, guess_best_format, guess_texture_type_from_path,
        BestFormatFor, GuessBestFormatArgs, TextureType,
    },
    Format, Game, Texture, TextureError,
};

#[derive(Clone, Debug)]
pub enum ResizeSpec {
    None,
    Ratio(ResizeRatio),
    Target(Dimension),
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub game: Game,
    pub compress: bool,
    pub resize: ResizeSpec,
    pub mipmaps: bool,
    pub use_format_whitelist: bool,
    pub allowed_formats: Vec<Format>,
    pub output_format: BestFormatFor,
    pub landscape_textures: Vec<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptimizationSteps {
    pub resize: Option<Dimension>,
    pub add_transparent_alpha: bool,
    /// Use alpha-weighted color filtering for straight-alpha diffuse and skin maps.
    pub filter_alpha: bool,
    pub mipmaps: bool,
    pub best_format: Format,
    pub convert: bool,
}

impl Default for OptimizationSteps {
    fn default() -> Self {
        Self {
            resize: None,
            add_transparent_alpha: false,
            filter_alpha: false,
            mipmaps: false,
            best_format: Format::Unknown,
            convert: false,
        }
    }
}

impl Settings {
    pub fn for_game(game: Game) -> Self {
        let is_modern_game = matches!(game, Game::Sse | Game::Fo4 | Game::Starfield);
        let mut settings = Self {
            game,
            compress: false,
            resize: ResizeSpec::None,
            mipmaps: true,
            use_format_whitelist: true,
            allowed_formats: vec![
                Format::BC3_UNorm,
                Format::BC1_UNorm,
                Format::R8G8B8A8_UNorm,
                Format::B8G8R8A8_UNorm,
                Format::B8G8R8X8_UNorm,
            ],
            output_format: BestFormatFor {
                uncompressed: Format::B8G8R8A8_UNorm,
                uncompressed_without_alpha: Format::R8G8B8A8_UNorm,
                compressed: Format::BC3_UNorm,
                compressed_without_alpha: Format::BC1_UNorm,
            },
            landscape_textures: Vec::new(),
        };

        if is_modern_game {
            settings.compress = true;
            settings.allowed_formats = vec![
                Format::BC7_UNorm,
                Format::BC5_UNorm,
                Format::BC3_UNorm,
                Format::BC1_UNorm,
                Format::R8G8B8A8_UNorm,
                Format::B8G8R8A8_UNorm,
                Format::B8G8R8X8_UNorm,
            ];
            settings.output_format.compressed = Format::BC7_UNorm;
            settings.output_format.compressed_without_alpha = Format::BC7_UNorm;
        }

        settings
    }
}

pub fn compute_texture_steps(
    texture: &Texture,
    path: &[u8],
    settings: &Settings,
) -> crate::texture::Result<OptimizationSteps> {
    let info = texture.info();
    let texture_type = if info.is_cubemap {
        Some(TextureType::Cube)
    } else {
        guess_texture_type_from_path(path)
    };
    let mut result = OptimizationSteps::default();
    result.convert = conversion_required(texture, path, settings)
        || (settings.compress && !format_is_compressed(info.format));

    let dim = Dimension {
        w: info.width as usize,
        h: info.height as usize,
    };
    result.resize = target_dimensions(dim, &settings.resize).filter(|target| *target != dim);

    let optimal_mips = optimal_mip_count(dim) == info.mip_levels as usize;
    result.mipmaps =
        (settings.mipmaps && !optimal_mips) || (info.mip_levels > 1 && result.resize.is_some());

    let landscape_texture = settings.game == Game::Sse && is_landscape_texture(path, settings);
    let needs_alpha_for_format = output_format_depends_on_alpha(info.format, dim, settings)
        || (!landscape_texture
            && role_format_depends_on_alpha(texture_type, info.format, dim, settings));
    // Resizing or rebuilding mips discards every source level except mip zero.
    let opaque_alpha = if landscape_texture || needs_alpha_for_format {
        if result.mipmaps || result.resize.is_some() {
            texture.alpha_all_opaque_top_mip()?
        } else {
            texture.alpha_all_opaque()?
        }
    } else {
        true
    };
    result.add_transparent_alpha = landscape_texture && opaque_alpha;
    result.filter_alpha = !result.add_transparent_alpha
        && matches!(texture_type, Some(TextureType::Diffuse | TextureType::Skin))
        && format_has_alpha(info.format)
        && matches!(texture.alpha_mode, AlphaMode::Unknown | AlphaMode::Straight);

    result.best_format = best_output_format(
        info.format,
        opaque_alpha,
        dim,
        settings,
        texture_type,
        result.add_transparent_alpha,
    );
    if result.convert || result.resize.is_some() || result.add_transparent_alpha || result.mipmaps {
        texture.ensure_processing_format("prepare optimization")?;
    }
    Ok(result)
}

pub fn optimize_texture(
    texture: &mut Texture,
    steps: OptimizationSteps,
) -> crate::texture::Result<()> {
    if texture.format == Format::Unknown {
        return Err(texture.unsupported_format_error("optimize"));
    }

    if steps.resize.is_none()
        && !steps.add_transparent_alpha
        && !steps.mipmaps
        && dxgi_format_from_raw(texture.raw_format) == Some(steps.best_format)
    {
        return Ok(());
    }

    let must_decompress = format_is_compressed(texture.info().format);
    let should_convert = steps.convert || must_decompress || !format_has_alpha(steps.best_format);

    if let Some(resize) = steps.resize {
        if resize.w > u32::MAX as usize || resize.h > u32::MAX as usize {
            return Err(TextureError::invalid_data(
                "resize dimensions exceed the supported u32 range",
            ));
        }
        texture.resize_with_alpha(resize.w as u32, resize.h as u32, steps.filter_alpha)?;
    }
    if steps.add_transparent_alpha {
        texture.make_transparent_alpha()?;
    }
    if steps.mipmaps {
        texture.generate_mipmaps_with_alpha(steps.filter_alpha)?;
    }

    if should_convert && texture.info().format != steps.best_format {
        if !format_has_alpha(steps.best_format) && !texture.alpha_all_opaque()? {
            return Err(TextureError::AlphaWouldBeDiscarded {
                target: steps.best_format,
            });
        }
        texture.convert(steps.best_format)?;
    }
    Ok(())
}

fn conversion_required(texture: &Texture, path: &[u8], settings: &Settings) -> bool {
    let info = texture.info();
    let forbidden =
        settings.use_format_whitelist && !settings.allowed_formats.contains(&info.format);
    let bad_cubemap = info.is_cubemap
        && !format_is_compressed(info.format)
        && (info.alpha_mode == AlphaMode::Opaque || !format_has_alpha(info.format));
    forbidden || bad_cubemap || is_tga(path)
}

fn is_landscape_texture(path: &[u8], settings: &Settings) -> bool {
    settings
        .landscape_textures
        .iter()
        .any(|candidate| canonize_path(candidate) == canonize_path(path))
}

fn output_format_depends_on_alpha(
    current_format: Format,
    dim: Dimension,
    settings: &Settings,
) -> bool {
    let compressed =
        format_is_compressed(current_format) || (settings.compress && can_be_compressed(dim));
    if compressed {
        settings.output_format.compressed != settings.output_format.compressed_without_alpha
    } else {
        settings.output_format.uncompressed != settings.output_format.uncompressed_without_alpha
    }
}

fn role_format_depends_on_alpha(
    texture_type: Option<TextureType>,
    current_format: Format,
    dim: Dimension,
    settings: &Settings,
) -> bool {
    matches!(texture_type, Some(TextureType::Normal))
        && matches!(settings.game, Game::Sse | Game::Fo4 | Game::Starfield)
        && (format_is_compressed(current_format) || (settings.compress && can_be_compressed(dim)))
        && dim.w >= 4
        && dim.h >= 4
        && can_encode_bc5_normal(current_format)
}

fn best_output_format(
    current_format: Format,
    opaque_alpha: bool,
    dim: Dimension,
    settings: &Settings,
    texture_type: Option<TextureType>,
    force_alpha: bool,
) -> Format {
    let best_format = guess_best_format(
        current_format,
        settings.output_format,
        GuessBestFormatArgs {
            opaque_alpha,
            allow_compressed: settings.compress && can_be_compressed(dim),
            force_alpha,
        },
    );

    // Skyrim Special Edition, Fallout 4, and Starfield use Direct3D 11/12.
    // Keep the older Direct3D 9 profiles on their existing BC1/BC3 policy.
    let modern_game = matches!(settings.game, Game::Sse | Game::Fo4 | Game::Starfield);
    let compressed_output =
        format_is_compressed(current_format) || (settings.compress && can_be_compressed(dim));
    if !modern_game || !compressed_output || dim.w < 4 || dim.h < 4 || force_alpha {
        return best_format;
    }

    match texture_type {
        // Tangent-space normals need two high quality channels. Preserve BC7
        // when alpha contains data (commonly a specular mask in Bethesda DDSes).
        Some(TextureType::Normal) if opaque_alpha && can_encode_bc5_normal(current_format) => {
            Format::BC5_UNorm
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
        ) if is_single_channel_unorm(current_format) => Format::BC4_UNorm,
        // Diffuse and cubemap textures keep BC7; model-space normals also
        // retain all three direction channels.
        _ => best_format,
    }
}

fn can_encode_bc5_normal(current_format: Format) -> bool {
    matches!(
        current_format,
        Format::R8G8_UNorm
            | Format::R16G16_UNorm
            | Format::R16G16B16A16_UNorm
            | Format::R8G8B8A8_UNorm
            | Format::BC1_UNorm
            | Format::BC3_UNorm
            | Format::BC5_UNorm
            | Format::B8G8R8A8_UNorm
            | Format::BC7_UNorm
    )
}

fn is_single_channel_unorm(current_format: Format) -> bool {
    matches!(current_format, Format::R8_UNorm | Format::BC4_UNorm)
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
    use image_dds::ddsfile::{D3D10ResourceDimension, Dds, NewDxgiParams};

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
            format,
            ..TextureInfo::default()
        })
        .unwrap()
    }

    fn bare_settings() -> Settings {
        let mut settings = Settings::for_game(Game::Sse);
        settings.compress = false;
        settings.resize = ResizeSpec::None;
        settings.mipmaps = false;
        settings.use_format_whitelist = false;
        settings.output_format = BestFormatFor {
            uncompressed: Format::R8G8B8A8_UNorm,
            uncompressed_without_alpha: Format::R8G8B8A8_UNorm,
            compressed: Format::BC7_UNorm,
            compressed_without_alpha: Format::BC5_UNorm,
        };
        settings
    }

    #[test]
    fn game_defaults_match_existing_presets() {
        let sse = Settings::for_game(Game::Sse);
        assert!(sse.compress);
        assert_eq!(sse.output_format.compressed, Format::BC7_UNorm);
        assert_eq!(
            sse.output_format.compressed_without_alpha,
            Format::BC7_UNorm
        );
        assert_eq!(
            sse.allowed_formats,
            [
                Format::BC7_UNorm,
                Format::BC5_UNorm,
                Format::BC3_UNorm,
                Format::BC1_UNorm,
                Format::R8G8B8A8_UNorm,
                Format::B8G8R8A8_UNorm,
                Format::B8G8R8X8_UNorm,
            ]
        );

        for game in [Game::Fo4, Game::Starfield] {
            let modern = Settings::for_game(game);
            assert!(modern.compress);
            assert_eq!(modern.output_format.compressed, Format::BC7_UNorm);
        }

        let tes3 = Settings::for_game(Game::Tes3);
        assert!(!tes3.compress);
        assert_eq!(tes3.output_format.compressed, Format::BC3_UNorm);

        let custom = Settings::for_game(Game::Custom);
        assert!(!custom.compress);
        assert_eq!(custom.game, Game::Custom);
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
        let mut texture = make_texture(512, 512, Format::R8G8B8A8_UNorm, 1, 1);
        texture.data.fill(255);
        let mut settings = bare_settings();
        settings.compress = true;
        settings.mipmaps = true;
        settings.resize = ResizeSpec::Ratio(ResizeRatio {
            ratio: 7,
            min: Dimension { w: 128, h: 128 },
        });

        let steps = compute_texture_steps(&texture, b"some/path.dds", &settings).unwrap();
        assert_eq!(steps.resize, Some(Dimension { w: 128, h: 128 }));
        assert!(!steps.add_transparent_alpha);
        assert!(steps.mipmaps);
        assert_eq!(steps.best_format, Format::BC5_UNorm);
        assert!(steps.convert);
    }

    #[test]
    fn optimization_planning_reports_alpha_scan_failures() {
        let dds = Dds::new_dxgi(NewDxgiParams {
            height: 4,
            width: 4,
            depth: None,
            format: Format::R8G8B8A8_UInt,
            mipmap_levels: None,
            array_layers: None,
            caps2: None,
            is_cubemap: false,
            resource_dimension: D3D10ResourceDimension::Texture2D,
            alpha_mode: AlphaMode::Unknown,
        })
        .unwrap();
        let mut bytes = Vec::new();
        dds.write(&mut bytes).unwrap();
        let texture = Texture::from_bytes(&bytes).unwrap();

        let mut settings = Settings::for_game(Game::Sse);
        settings.output_format.compressed_without_alpha = Format::BC1_UNorm;
        let error =
            compute_texture_steps(&texture, b"textures/test/rock_d.dds", &settings).unwrap_err();

        assert!(matches!(
            error,
            TextureError::UnsupportedFormat {
                format: Format::R8G8B8A8_UInt,
                operation: "inspect alpha in",
                ..
            }
        ));
        assert!(error.to_string().contains("R8G8B8A8_UInt"));

        let error = compute_texture_steps(
            &texture,
            b"textures/test/rock_d.dds",
            &Settings::for_game(Game::Sse),
        )
        .unwrap_err();
        assert!(matches!(
            error,
            TextureError::UnsupportedFormat {
                format: Format::R8G8B8A8_UInt,
                operation: "prepare optimization",
                ..
            }
        ));

        let mut opaque_texture = texture;
        let original = opaque_texture.to_bytes().unwrap();
        let optimization_error =
            optimize_texture(&mut opaque_texture, OptimizationSteps::default()).unwrap_err();
        assert!(matches!(
            optimization_error,
            TextureError::UnsupportedFormat {
                format: Format::R8G8B8A8_UInt,
                operation: "optimize",
                ..
            }
        ));
        assert_eq!(opaque_texture.to_bytes().unwrap(), original);
    }

    #[test]
    fn role_aware_format_selection_uses_channel_efficient_game_formats() {
        let settings = Settings::for_game(Game::Sse);

        let mut normal = make_texture(8, 8, Format::R8G8B8A8_UNorm, 1, 1);
        for pixel in normal.data.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        let normal_steps =
            compute_texture_steps(&normal, b"textures/test/rock_n.dds", &settings).unwrap();
        assert_eq!(normal_steps.best_format, Format::BC5_UNorm);

        let scalar = make_texture(8, 8, Format::R8_UNorm, 1, 1);
        let scalar_steps =
            compute_texture_steps(&scalar, b"textures/test/rock_p.dds", &settings).unwrap();
        assert_eq!(scalar_steps.best_format, Format::BC4_UNorm);

        let diffuse = make_texture(8, 8, Format::R8G8B8A8_UNorm, 1, 1);
        let diffuse_steps =
            compute_texture_steps(&diffuse, b"textures/test/rock_d.dds", &settings).unwrap();
        assert_eq!(diffuse_steps.best_format, Format::BC7_UNorm);

        let cubemap = Texture::create(TextureInfo {
            width: 8,
            height: 8,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            is_cubemap: true,
            ..TextureInfo::default()
        })
        .unwrap();
        let cube_steps =
            compute_texture_steps(&cubemap, b"textures/test/sky_e.dds", &settings).unwrap();
        assert_eq!(cube_steps.best_format, Format::BC7_UNorm);
    }

    #[test]
    fn normal_format_selection_checks_only_mips_that_will_be_kept() {
        let make_bc7_texture = || {
            let mut texture = make_texture(4, 4, Format::R8G8B8A8_UNorm, 1, 2);
            for pixel in texture.data[..64].chunks_exact_mut(4) {
                pixel.copy_from_slice(&[128, 128, 255, 255]);
            }
            for pixel in texture.data[64..].chunks_exact_mut(4) {
                pixel.copy_from_slice(&[128, 128, 255, 0]);
            }
            texture.convert(Format::BC7_UNorm).unwrap();
            texture
        };

        let mut regenerated = make_bc7_texture();
        assert!(regenerated
            .mip_rgba8(0, 0)
            .unwrap()
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 255));
        assert!(regenerated
            .mip_rgba8(0, 1)
            .unwrap()
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 0));

        let settings = Settings::for_game(Game::Sse);
        let steps =
            compute_texture_steps(&regenerated, b"textures/test/rock_n.dds", &settings).unwrap();
        assert!(steps.mipmaps);
        assert_eq!(steps.best_format, Format::BC5_UNorm);
        optimize_texture(&mut regenerated, steps).unwrap();
        assert_eq!(regenerated.format, Format::BC5_UNorm);
        assert_eq!(regenerated.mip_levels, 3);

        let mut retained = make_bc7_texture();
        let mut settings = Settings::for_game(Game::Sse);
        settings.mipmaps = false;
        let steps =
            compute_texture_steps(&retained, b"textures/test/rock_n.dds", &settings).unwrap();
        assert!(!steps.mipmaps);
        assert_eq!(steps.best_format, Format::BC7_UNorm);
        optimize_texture(&mut retained, steps).unwrap();
        assert_eq!(retained.format, Format::BC7_UNorm);
        assert_eq!(retained.mip_levels, 2);
    }

    #[test]
    fn alpha_filter_is_scoped_to_straight_alpha_diffuse_and_skin_maps() {
        let settings = Settings::for_game(Game::Sse);
        let texture = make_texture(8, 8, Format::R8G8B8A8_UNorm, 1, 1);

        assert!(
            compute_texture_steps(&texture, b"textures/test/rock_d.dds", &settings)
                .unwrap()
                .filter_alpha
        );
        assert!(
            compute_texture_steps(&texture, b"textures/test/skin_sk.dds", &settings)
                .unwrap()
                .filter_alpha
        );
        assert!(
            !compute_texture_steps(&texture, b"textures/test/rock_n.dds", &settings)
                .unwrap()
                .filter_alpha
        );
        assert!(
            !compute_texture_steps(&texture, b"textures/test/rock_p.dds", &settings)
                .unwrap()
                .filter_alpha
        );

        let mut premultiplied = texture;
        premultiplied.alpha_mode = AlphaMode::PreMultiplied;
        assert!(
            !compute_texture_steps(&premultiplied, b"textures/test/rock_d.dds", &settings)
                .unwrap()
                .filter_alpha
        );
    }

    #[test]
    fn optimize_builds_diffuse_mips_without_transparent_rgb_bleed() {
        let mut texture = make_texture(2, 2, Format::R8G8B8A8_UNorm, 1, 1);
        texture.data.copy_from_slice(&[
            255, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255, 0, 0, 255, 0, 255,
        ]);
        let mut settings = bare_settings();
        settings.mipmaps = true;

        let steps =
            compute_texture_steps(&texture, b"textures/test/leaf_d.dds", &settings).unwrap();
        assert!(steps.filter_alpha);
        assert!(steps.mipmaps);
        optimize_texture(&mut texture, steps).unwrap();

        assert_eq!(texture.mip_rgba8(0, 1).unwrap(), [0, 255, 0, 64]);
    }

    #[test]
    fn alpha_filter_improves_compressed_diffuse_mip_compositing_error() {
        let make_leaf = || {
            let mut texture = make_texture(8, 8, Format::R8G8B8A8_UNorm, 1, 1);
            for block_y in 0..4 {
                for block_x in 0..4 {
                    for y in 0..2 {
                        for x in 0..2 {
                            let pixel = (((block_y * 2 + y) * 8 + block_x * 2 + x) as usize) * 4;
                            let rgba = if x == 0 && y == 0 {
                                [0, 255, 0, 255]
                            } else {
                                [255, 0, 255, 0]
                            };
                            texture.data[pixel..pixel + 4].copy_from_slice(&rgba);
                        }
                    }
                }
            }
            texture
        };
        let mut settings = Settings::for_game(Game::Sse);
        settings.mipmaps = true;
        let mut filtered = make_leaf();
        let mut unfiltered = make_leaf();
        let filtered_steps =
            compute_texture_steps(&filtered, b"textures/test/leaf_d.dds", &settings).unwrap();
        let mut unfiltered_steps = filtered_steps;
        unfiltered_steps.filter_alpha = false;

        optimize_texture(&mut filtered, filtered_steps).unwrap();
        optimize_texture(&mut unfiltered, unfiltered_steps).unwrap();
        assert_eq!(filtered.format, Format::BC7_UNorm);
        assert_eq!(unfiltered.format, Format::BC7_UNorm);

        let filtered_mip = filtered.mip_rgba8(0, 1).unwrap();
        let unfiltered_mip = unfiltered.mip_rgba8(0, 1).unwrap();
        let compositing_error = |pixels: &[u8]| {
            pixels
                .chunks_exact(4)
                .map(|pixel| {
                    let mut error = 0i64;
                    for (channel, target) in [0u32, 64, 0].into_iter().enumerate() {
                        let visible = (u32::from(pixel[channel]) * u32::from(pixel[3]) + 127) / 255;
                        let delta = i64::from(visible) - i64::from(target);
                        error += delta * delta;
                    }
                    error
                })
                .sum::<i64>()
        };
        assert!(
            compositing_error(&filtered_mip) < compositing_error(&unfiltered_mip),
            "filtered={}, unfiltered={}",
            compositing_error(&filtered_mip),
            compositing_error(&unfiltered_mip)
        );
    }

    #[test]
    fn no_op_optimization_preserves_compressed_blocks() {
        let mut texture = make_texture(32, 32, Format::R8G8B8A8_UNorm, 1, 1);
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
        texture.convert(Format::BC7_UNorm).unwrap();
        let original_blocks = texture.data.clone();
        let steps = OptimizationSteps {
            best_format: Format::BC7_UNorm,
            ..OptimizationSteps::default()
        };

        optimize_texture(&mut texture, steps).unwrap();

        assert_eq!(texture.data, original_blocks);
        assert_eq!(texture.format, Format::BC7_UNorm);
    }

    #[test]
    fn full_optimize_pipeline_resizes_mipmaps_and_compresses() {
        let mut texture = make_texture(512, 512, Format::R8G8B8A8_UNorm, 1, 1);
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

        let steps = compute_texture_steps(&texture, b"texture.dds", &settings).unwrap();
        optimize_texture(&mut texture, steps).unwrap();
        assert_eq!(texture.width, 128);
        assert_eq!(texture.height, 128);
        assert_eq!(texture.mip_levels, 8);
        assert_eq!(texture.format, Format::BC5_UNorm);
    }

    #[test]
    fn tiny_odd_and_one_pixel_inputs_keep_valid_mip_chains() {
        let mut tiny = make_texture(3, 2, Format::R8G8B8A8_UNorm, 1, 1);
        let mut tiny_settings = bare_settings();
        tiny_settings.compress = true;
        tiny_settings.mipmaps = true;
        let tiny_steps = compute_texture_steps(&tiny, b"tiny.dds", &tiny_settings).unwrap();
        assert_eq!(tiny_steps.best_format, Format::R8G8B8A8_UNorm);
        assert!(tiny_steps.convert);
        assert!(tiny_steps.mipmaps);
        optimize_texture(&mut tiny, tiny_steps).unwrap();
        assert_eq!(tiny.mip_levels, 2);
        assert_eq!(tiny.format, Format::R8G8B8A8_UNorm);
        assert_eq!(tiny.mip_rgba8(0, 1).unwrap().len(), 4);

        let mut one_pixel = make_texture(1, 1, Format::R8G8B8A8_UNorm, 1, 1);
        let mut mip_settings = bare_settings();
        mip_settings.mipmaps = true;
        let steps = compute_texture_steps(&one_pixel, b"one.dds", &mip_settings).unwrap();
        assert!(!steps.mipmaps);
        optimize_texture(&mut one_pixel, steps).unwrap();
        assert_eq!(one_pixel.mip_levels, 1);
    }

    #[test]
    fn resizing_partial_mip_chain_rebuilds_every_level() {
        let mut texture = make_texture(15, 9, Format::R8G8B8A8_UNorm, 1, 2);
        let mut settings = bare_settings();
        settings.resize = ResizeSpec::Target(Dimension { w: 8, h: 4 });
        let steps = compute_texture_steps(&texture, b"partial.dds", &settings).unwrap();
        assert_eq!(steps.resize, Some(Dimension { w: 8, h: 4 }));
        assert!(steps.mipmaps);

        optimize_texture(&mut texture, steps).unwrap();
        assert_eq!((texture.width, texture.height), (8, 4));
        assert_eq!(texture.mip_levels, 4);
        assert_eq!(texture.mip_rgba8(0, 3).unwrap().len(), 4);
    }

    #[test]
    fn alpha_removal_rejects_nonopaque_pixels() {
        let mut texture = make_texture(4, 4, Format::R8G8B8A8_UNorm, 1, 1);
        texture.data.fill(255);
        texture.data[3] = 128;
        let steps = OptimizationSteps {
            best_format: Format::BC5_UNorm,
            convert: true,
            ..OptimizationSteps::default()
        };
        let error = optimize_texture(&mut texture, steps).unwrap_err();
        assert!(matches!(
            &error,
            TextureError::AlphaWouldBeDiscarded {
                target: Format::BC5_UNorm,
            }
        ));
        assert!(error.to_string().contains("lose transparency"));
    }

    #[test]
    fn landscape_rule_adds_transparent_alpha_only_for_matching_path() {
        let mut texture = make_texture(4, 4, Format::R8G8B8A8_UNorm, 1, 1);
        texture.data.fill(255);
        let mut settings = bare_settings();
        settings.landscape_textures = vec![b"landscape/file.dds".to_vec()];
        let steps =
            compute_texture_steps(&texture, b"textures/landscape/file.dds", &settings).unwrap();
        assert!(steps.add_transparent_alpha);
        assert!(!steps.filter_alpha);
        optimize_texture(&mut texture, steps).unwrap();
        assert!(texture
            .mip_rgba8(0, 0)
            .unwrap()
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 0));
    }
}
