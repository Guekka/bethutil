use std::path::Path;

use crate::{
    common::{NormalizedPath, TEXTURES_PREFIX},
    dimension::{
        compute_resize_dimension, compute_resize_dimension_ratio, is_pow2, optimal_mip_count,
        Dimension, ResizeRatio,
    },
    Format, FormatExt, Game, Texture, TextureError,
};
use image_dds::ddsfile::AlphaMode;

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
    pub uncompressed_opaque: Format,
    pub compressed: Format,
    pub compressed_opaque: Format,
}

impl Default for BestFormatFor {
    fn default() -> Self {
        Self {
            uncompressed: Format::Unknown,
            uncompressed_opaque: Format::Unknown,
            compressed: Format::Unknown,
            compressed_opaque: Format::Unknown,
        }
    }
}

/// Infers a Bethesda texture role from a `.dds` filename suffix.
pub fn guess_texture_type(path: &Path) -> Option<TextureType> {
    let filename = path.file_name()?.to_string_lossy();
    let extension = path.extension()?.to_string_lossy();
    if filename.len() < 6 || !extension.eq_ignore_ascii_case("dds") {
        return None;
    }
    let stem = path.file_stem()?.to_string_lossy();
    guess_texture_type_from_stem(&stem)
}

fn guess_texture_type_from_stem(stem: &str) -> Option<TextureType> {
    if stem.len() < 2 {
        return None;
    }
    let Some((_, suffix)) = stem.rsplit_once('_') else {
        return Some(TextureType::Diffuse);
    };
    if suffix.eq_ignore_ascii_case("n") {
        Some(TextureType::Normal)
    } else if suffix.eq_ignore_ascii_case("s") {
        Some(TextureType::Specular)
    } else if suffix.eq_ignore_ascii_case("d") {
        Some(TextureType::Diffuse)
    } else if suffix.eq_ignore_ascii_case("g") {
        Some(TextureType::Glow)
    } else if suffix.eq_ignore_ascii_case("p") {
        Some(TextureType::Parallax)
    } else if suffix.eq_ignore_ascii_case("e") {
        Some(TextureType::Cube)
    } else if suffix.eq_ignore_ascii_case("msn") {
        Some(TextureType::ModelSpaceNormal)
    } else if suffix.eq_ignore_ascii_case("b") {
        Some(TextureType::Backlight)
    } else if suffix.eq_ignore_ascii_case("sk") {
        Some(TextureType::Skin)
    } else if suffix.eq_ignore_ascii_case("em") || suffix.eq_ignore_ascii_case("m") {
        Some(TextureType::EnvironmentMask)
    } else {
        None
    }
}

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
    /// DDS formats that can be kept as-is.
    pub allowed_formats: Vec<Format>,
    pub output_format: BestFormatFor,
    /// Normalized paths of landscape textures, relative to `textures/`.
    pub landscape_textures: Vec<NormalizedPath>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptimizationSteps {
    pub resize: Option<Dimension>,
    pub add_transparent_alpha: bool,
    pub mipmaps: bool,
    /// Recommended output format. The final texture may retain its current
    /// format when conversion is not requested and no operation requires it.
    pub best_format: Format,
    pub convert: bool,
}

impl Default for OptimizationSteps {
    fn default() -> Self {
        Self {
            resize: None,
            add_transparent_alpha: false,
            mipmaps: false,
            best_format: Format::Unknown,
            convert: false,
        }
    }
}

impl Settings {
    pub fn for_game(game: Game) -> Self {
        let is_modern_game = game.uses_modern_texture_formats();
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
                uncompressed_opaque: Format::R8G8B8A8_UNorm,
                compressed: Format::BC3_UNorm,
                compressed_opaque: Format::BC1_UNorm,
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
            settings.output_format.compressed_opaque = Format::BC7_UNorm;
        }

        settings
    }
}

pub fn compute_texture_steps(
    texture: &Texture,
    path: &Path,
    settings: &Settings,
) -> crate::texture::Result<OptimizationSteps> {
    let info = texture.info();
    let mut result = OptimizationSteps::default();
    result.convert = conversion_required(texture, path, settings);

    if settings.compress && !info.format.is_compressed() {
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

    let optimal_mips = optimal_mip_count(dim) == info.mip_levels as usize;
    result.mipmaps =
        (settings.mipmaps && !optimal_mips) || (info.mip_levels > 1 && result.resize.is_some());
    let landscape_texture = settings.game == Game::Sse && is_landscape_texture(path, settings);
    if info.format.image_format().is_none()
        && !info.format.is_compressed()
        && !result.convert
        && result.resize.is_none()
        && !result.mipmaps
        && !landscape_texture
    {
        result.best_format = info.format;
        return Ok(result);
    }

    let rebuild_mips = result.resize.is_some() || result.mipmaps;
    let opaque_alpha = if rebuild_mips {
        texture.alpha_all_opaque_at_mip(0)?
    } else {
        texture.alpha_all_opaque()?
    };

    result.add_transparent_alpha = landscape_texture && opaque_alpha;
    result.best_format = best_output_format(
        info.format,
        opaque_alpha,
        dim,
        settings,
        result.add_transparent_alpha,
    );
    Ok(result)
}

pub fn optimize_texture(
    texture: &mut Texture,
    steps: OptimizationSteps,
) -> crate::texture::Result<()> {
    let must_decompress = texture.format.is_compressed();
    let should_convert = steps.convert || must_decompress || !steps.best_format.has_alpha();

    if must_decompress {
        texture.decompress()?;
    }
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

    if should_convert && texture.format != steps.best_format {
        if !steps.best_format.has_alpha() && !texture.alpha_all_opaque()? {
            return Err(TextureError::BadInput);
        }
        texture.convert(steps.best_format)?;
    }
    Ok(())
}

fn conversion_required(texture: &Texture, path: &Path, settings: &Settings) -> bool {
    let forbidden =
        settings.use_format_whitelist && !settings.allowed_formats.contains(&texture.format);
    let info = texture.info();
    let bad_cubemap = info.is_cubemap != 0
        && !info.format.is_compressed()
        && (info.alpha_mode == AlphaMode::Opaque || !info.format.has_alpha());
    forbidden || bad_cubemap || is_tga(path)
}

fn is_landscape_texture(path: &Path, settings: &Settings) -> bool {
    let path = NormalizedPath::new(path, TEXTURES_PREFIX);
    settings.landscape_textures.contains(&path)
}

fn best_output_format(
    current_format: Format,
    opaque_alpha: bool,
    dim: Dimension,
    settings: &Settings,
    force_alpha: bool,
) -> Format {
    let compressed_output =
        current_format.is_compressed() || (settings.compress && can_be_compressed(dim));
    let needs_alpha = !opaque_alpha || force_alpha;
    match (compressed_output, needs_alpha) {
        (true, true) => settings.output_format.compressed,
        (true, false) => settings.output_format.compressed_opaque,
        (false, true) => settings.output_format.uncompressed,
        (false, false) => settings.output_format.uncompressed_opaque,
    }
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

fn is_tga(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("tga"))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::{dimension::Dimension, texture::TextureInfo};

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
            uncompressed_opaque: Format::R8G8B8A8_UNorm,
            compressed: Format::BC7_UNorm,
            compressed_opaque: Format::BC5_UNorm,
        };
        settings
    }

    #[test]
    fn game_defaults_match_existing_presets() {
        let sse = Settings::for_game(Game::Sse);
        assert!(sse.compress);
        assert_eq!(sse.output_format.compressed, Format::BC7_UNorm);
        assert_eq!(sse.output_format.compressed_opaque, Format::BC7_UNorm);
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

        let tes3 = Settings::for_game(Game::Tes3);
        assert!(!tes3.compress);
        assert_eq!(tes3.output_format.compressed, Format::BC3_UNorm);
        assert_eq!(Settings::for_game(Game::Custom).game, Game::Custom);
    }

    #[test]
    fn texture_name_suffixes_match_the_cpp_rules() {
        assert_eq!(
            guess_texture_type(Path::new("some_name_n.dds")),
            Some(TextureType::Normal)
        );
        assert_eq!(
            guess_texture_type(Path::new("some_name_MSN.dds")),
            Some(TextureType::ModelSpaceNormal)
        );
        assert_eq!(
            guess_texture_type(Path::new("some_name_em.dds")),
            Some(TextureType::EnvironmentMask)
        );
        assert_eq!(guess_texture_type(Path::new("some_name.dds")), None);
        assert_eq!(
            guess_texture_type(Path::new("somename.dds")),
            Some(TextureType::Diffuse)
        );
        assert_eq!(
            guess_texture_type(Path::new("somename.DDS")),
            Some(TextureType::Diffuse)
        );
    }

    #[test]
    fn canonical_paths_and_tga_detection_follow_existing_rules() {
        let texture_path = Path::new(r" A\B\Textures\Land\File.DDS ");
        assert_eq!(
            NormalizedPath::new(texture_path, TEXTURES_PREFIX),
            NormalizedPath::new("land/file.dds", TEXTURES_PREFIX)
        );
        assert!(is_tga(Path::new("folder/IMAGE.TGA")));
        assert!(!is_tga(Path::new("folder/image.tga.dds")));
    }

    #[test]
    fn no_op_optimization_preserves_unsupported_dds() {
        use std::io::Cursor;

        use image_dds::ddsfile::{D3D10ResourceDimension, Dds, DxgiFormat, NewDxgiParams};

        let mut settings = Settings::for_game(Game::Custom);
        settings.mipmaps = false;
        settings.use_format_whitelist = false;

        for (dxgi_format, expected_format) in [
            (DxgiFormat::R8G8B8A8_UInt, Format::Unknown),
            (DxgiFormat::AYUV, Format::AYUV),
        ] {
            let dds = Dds::new_dxgi(NewDxgiParams {
                height: 4,
                width: 4,
                depth: None,
                format: dxgi_format,
                mipmap_levels: None,
                array_layers: None,
                caps2: None,
                is_cubemap: false,
                resource_dimension: D3D10ResourceDimension::Texture2D,
                alpha_mode: AlphaMode::Unknown,
            })
            .unwrap();
            let mut input = Cursor::new(Vec::new());
            dds.write(&mut input).unwrap();
            let original = input.into_inner();
            let mut texture = Texture::from_bytes(&original).unwrap();
            assert_eq!(texture.format, expected_format);

            let steps =
                compute_texture_steps(&texture, Path::new("unsupported.dds"), &settings).unwrap();
            assert_eq!(steps.best_format, expected_format);
            assert!(!steps.convert);
            assert_eq!(steps.resize, None);
            assert!(!steps.mipmaps);

            optimize_texture(&mut texture, steps).unwrap();
            assert_eq!(texture.to_bytes().unwrap(), original);
        }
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

        let steps = compute_texture_steps(&texture, Path::new("some/path.dds"), &settings).unwrap();
        assert_eq!(steps.resize, Some(Dimension { w: 128, h: 128 }));
        assert!(!steps.add_transparent_alpha);
        assert!(steps.mipmaps);
        assert_eq!(steps.best_format, Format::BC5_UNorm);
        assert!(steps.convert);
    }

    #[test]
    fn discarded_mips_do_not_affect_alpha_format_selection() {
        let mut texture = make_texture(8, 8, Format::R8G8B8A8_UNorm, 2, 2);
        texture.data.fill(255);
        let layer_size = 8 * 8 * 4 + 4 * 4 * 4;
        let first_layer_lower_mip = layer_size - 4 * 4 * 4;
        for pixel in texture.data[first_layer_lower_mip..layer_size].chunks_exact_mut(4) {
            pixel[3] = 0;
        }
        let mut settings = bare_settings();
        settings.compress = true;

        let retained_steps =
            compute_texture_steps(&texture, Path::new("textures/test/rock_d.dds"), &settings)
                .unwrap();
        assert_eq!(retained_steps.best_format, Format::BC7_UNorm);

        settings.resize = ResizeSpec::Target(Dimension { w: 4, h: 4 });
        let resized_steps =
            compute_texture_steps(&texture, Path::new("textures/test/rock_d.dds"), &settings)
                .unwrap();
        assert_eq!(resized_steps.resize, Some(Dimension { w: 4, h: 4 }));
        assert!(resized_steps.mipmaps);
        assert_eq!(resized_steps.best_format, Format::BC5_UNorm);

        texture.data[layer_size + 3] = 0;
        let transparent_layer_steps =
            compute_texture_steps(&texture, Path::new("textures/test/rock_d.dds"), &settings)
                .unwrap();
        assert_eq!(transparent_layer_steps.best_format, Format::BC7_UNorm);
    }

    #[test]
    fn best_format_does_not_force_conversion_when_policy_keeps_source_format() {
        let mut texture = make_texture(8, 8, Format::R8G8B8A8_UNorm, 1, 1);
        texture.data.fill(255);
        let mut settings = bare_settings();
        settings.output_format.uncompressed = Format::B8G8R8A8_UNorm;
        settings.output_format.uncompressed_opaque = Format::B8G8R8A8_UNorm;

        let steps = compute_texture_steps(&texture, Path::new("texture.dds"), &settings).unwrap();
        assert_eq!(steps.best_format, Format::B8G8R8A8_UNorm);
        assert!(!steps.convert);

        optimize_texture(&mut texture, steps).unwrap();
        assert_eq!(texture.format, Format::R8G8B8A8_UNorm);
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

        let steps = compute_texture_steps(&texture, Path::new("texture.dds"), &settings).unwrap();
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
        let tiny_steps =
            compute_texture_steps(&tiny, Path::new("tiny.dds"), &tiny_settings).unwrap();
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
        let steps = compute_texture_steps(&one_pixel, Path::new("one.dds"), &mip_settings).unwrap();
        assert!(!steps.mipmaps);
        optimize_texture(&mut one_pixel, steps).unwrap();
        assert_eq!(one_pixel.mip_levels, 1);
    }

    #[test]
    fn resizing_partial_mip_chain_rebuilds_every_level() {
        let mut texture = make_texture(15, 9, Format::R8G8B8A8_UNorm, 1, 2);
        let mut settings = bare_settings();
        settings.resize = ResizeSpec::Target(Dimension { w: 8, h: 4 });
        let steps = compute_texture_steps(&texture, Path::new("partial.dds"), &settings).unwrap();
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
        assert_eq!(
            optimize_texture(&mut texture, steps),
            Err(TextureError::BadInput)
        );
    }

    #[test]
    fn landscape_rule_adds_transparent_alpha_only_for_matching_path() {
        let mut texture = make_texture(4, 4, Format::R8G8B8A8_UNorm, 1, 1);
        texture.data.fill(255);
        let mut settings = bare_settings();
        settings.landscape_textures =
            vec![NormalizedPath::new("landscape/file.dds", TEXTURES_PREFIX)];
        let unmatched_steps = compute_texture_steps(
            &texture,
            Path::new("textures/landscape/other.dds"),
            &settings,
        )
        .unwrap();
        assert!(!unmatched_steps.add_transparent_alpha);

        let steps = compute_texture_steps(
            &texture,
            Path::new("textures/landscape/file.dds"),
            &settings,
        )
        .unwrap();
        assert!(steps.add_transparent_alpha);
        optimize_texture(&mut texture, steps).unwrap();
        assert!(texture
            .mip_rgba8(0, 0)
            .unwrap()
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 0));
    }

    #[test]
    fn landscape_rule_does_not_match_a_prefix_inside_another_component() {
        let texture = make_texture(4, 4, Format::R8G8B8A8_UNorm, 1, 1);
        let mut settings = bare_settings();
        settings.landscape_textures =
            vec![NormalizedPath::new("landscape/file.dds", TEXTURES_PREFIX)];

        let steps = compute_texture_steps(
            &texture,
            Path::new("mods/nottextures/landscape/file.dds"),
            &settings,
        )
        .unwrap();
        assert!(!steps.add_transparent_alpha);
    }
}
