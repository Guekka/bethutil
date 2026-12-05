use crate::{
    dimension::{
        compute_resize_dimension, compute_resize_dimension_ratio, is_pow2, optimal_mip_count,
        Dimension, ResizeRatio,
    },
    formats::{
        format_has_alpha, format_is_compressed, guess_best_format, BestFormatFor,
        GuessBestFormatArgs, TextureType,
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

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct OptimizationSteps {
    pub has_resize: u8,
    pub resize_width: usize,
    pub resize_height: usize,
    pub add_transparent_alpha: u8,
    pub mipmaps: u8,
    pub best_format: i32,
    pub convert: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct StringView {
    pub data: *const u8,
    pub len: usize,
}

#[repr(C)]
pub struct SettingsView {
    pub game: u8,
    pub compress: u8,
    pub resize_kind: u8,
    pub resize_ratio: u8,
    pub resize_width: usize,
    pub resize_height: usize,
    pub resize_min_width: usize,
    pub resize_min_height: usize,
    pub mipmaps: u8,
    pub use_format_whitelist: u8,
    pub allowed_formats: *const i32,
    pub allowed_formats_len: usize,
    pub output_format: BestFormatFor,
    pub landscape_textures: *const StringView,
    pub landscape_textures_len: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SettingsOutput {
    pub game: u8,
    pub compress: u8,
    pub resize_kind: u8,
    pub resize_ratio: u8,
    pub resize_width: usize,
    pub resize_height: usize,
    pub resize_min_width: usize,
    pub resize_min_height: usize,
    pub mipmaps: u8,
    pub use_format_whitelist: u8,
    pub allowed_formats: [i32; 8],
    pub allowed_formats_len: usize,
    pub output_format: BestFormatFor,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CrunchInfo {
    pub width: usize,
    pub height: usize,
    pub mip_levels: u32,
    pub format: i32,
    pub is_packed: bool,
    pub has_alpha: bool,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrunchOperation {
    Resize = 0,
    GenerateMipmaps = 1,
    Convert = 2,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrunchPolicy {
    pub gamma: f32,
    pub srgb: u8,
    pub perceptual: u8,
    pub endpoint_caching: u8,
    pub helper_threads: u32,
}

pub fn crunch_policy(texture_type: u8) -> CrunchPolicy {
    let is_diffuse = texture_type == TextureType::Diffuse as u8;
    CrunchPolicy {
        gamma: if is_diffuse { 2.2 } else { 1.0 },
        srgb: u8::from(is_diffuse),
        perceptual: u8::from(is_diffuse),
        // Keep DXT5 deterministic across input fixtures while retaining two-worker parallelism.
        endpoint_caching: 0,
        helper_threads: 1,
    }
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
                uncompressed_without_alpha: 28,
                compressed: 77,
                compressed_without_alpha: 71,
            },
            landscape_textures: Vec::new(),
        };

        if is_sse_family {
            settings.compress = true;
            settings.allowed_formats = vec![98, 83, 77, 71, 28, 87, 88];
            settings.output_format.compressed = 98;
            settings.output_format.compressed_without_alpha = 98;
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
    let mut result = OptimizationSteps::default();
    result.convert = conversion_required(texture, path, settings);

    if settings.compress && !format_is_compressed(info.format) {
        result.convert = 1;
    }

    let dim = Dimension {
        w: info.width as usize,
        h: info.height as usize,
    };
    if let Some(target) = target_dimensions(dim, &settings.resize) {
        if target != dim {
            result.has_resize = 1;
            result.resize_width = target.w;
            result.resize_height = target.h;
        }
    }

    if settings.game == 4 && transparent_alpha_required(texture, path, settings) {
        result.add_transparent_alpha = 1;
    }

    let optimal_mips = optimal_mip_count(dim) == info.mip_levels as usize;
    if (settings.mipmaps && !optimal_mips) || (info.mip_levels > 1 && result.has_resize != 0) {
        result.mipmaps = 1;
    }

    result.best_format = best_output_format(
        texture.raw_format,
        texture.alpha_all_opaque().unwrap_or(false),
        dim,
        settings,
        result.add_transparent_alpha != 0,
    );
    result
}

pub fn compute_crunch_steps(
    info: CrunchInfo,
    path: &[u8],
    settings: &Settings,
) -> OptimizationSteps {
    let mut result = OptimizationSteps::default();
    let dim = Dimension {
        w: info.width,
        h: info.height,
    };

    if let Some(target) = target_dimensions(dim, &settings.resize) {
        if target != dim {
            result.has_resize = 1;
            result.resize_width = target.w;
            result.resize_height = target.h;
        }
    }

    if settings.mipmaps || (info.mip_levels > 1 && result.has_resize != 0) {
        result.mipmaps = 1;
    }

    result.convert = u8::from(is_tga(path) || (settings.compress && !info.is_packed));
    result.best_format = guess_best_format(
        info.format,
        settings.output_format,
        GuessBestFormatArgs {
            opaque_alpha: !info.has_alpha,
            allow_compressed: settings.compress && can_be_compressed(dim),
            force_alpha: false,
        },
    );
    result
}

pub fn optimize_texture(
    texture: &mut Texture,
    steps: OptimizationSteps,
) -> crate::texture::Result<()> {
    let must_decompress = format_is_compressed(texture.raw_format);
    let should_convert =
        steps.convert != 0 || must_decompress || !format_has_alpha(steps.best_format);

    if must_decompress {
        texture.decompress()?;
    }
    if steps.has_resize != 0 {
        if steps.resize_width > u32::MAX as usize || steps.resize_height > u32::MAX as usize {
            return Err(TextureError::BadInput);
        }
        texture.resize(steps.resize_width as u32, steps.resize_height as u32)?;
    }
    if steps.add_transparent_alpha != 0 {
        texture.make_transparent_alpha()?;
    }
    if steps.mipmaps != 0 {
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

pub fn apply_crunch_optimization(
    info: CrunchInfo,
    steps: OptimizationSteps,
    mut operation: impl FnMut(CrunchOperation, usize, usize, i32) -> crate::texture::Result<()>,
) -> crate::texture::Result<()> {
    let must_decompress = info.is_packed && (steps.has_resize != 0 || steps.mipmaps != 0);
    let should_convert = steps.convert != 0 || must_decompress;

    if steps.has_resize != 0 {
        operation(
            CrunchOperation::Resize,
            steps.resize_width,
            steps.resize_height,
            steps.best_format,
        )?;
    }
    if steps.mipmaps != 0 {
        operation(CrunchOperation::GenerateMipmaps, 0, 0, steps.best_format)?;
    }
    if should_convert {
        operation(CrunchOperation::Convert, 0, 0, steps.best_format)?;
    }
    Ok(())
}

fn conversion_required(texture: &Texture, path: &[u8], settings: &Settings) -> u8 {
    let forbidden =
        settings.use_format_whitelist && !settings.allowed_formats.contains(&texture.raw_format);
    let info = texture.info();
    let bad_cubemap = info.is_cubemap != 0
        && !format_is_compressed(info.format)
        && (info.alpha_mode == 3 || !format_has_alpha(info.format));
    u8::from(forbidden || bad_cubemap || is_tga(path))
}

fn transparent_alpha_required(texture: &Texture, path: &[u8], settings: &Settings) -> bool {
    if !settings
        .landscape_textures
        .iter()
        .any(|candidate| canonize_path(candidate) == canonize_path(path))
    {
        return false;
    }
    texture.alpha_all_opaque().unwrap_or(false)
}

fn best_output_format(
    current_format: i32,
    opaque_alpha: bool,
    dim: Dimension,
    settings: &Settings,
    force_alpha: bool,
) -> i32 {
    guess_best_format(
        current_format,
        settings.output_format,
        GuessBestFormatArgs {
            opaque_alpha,
            allow_compressed: settings.compress && can_be_compressed(dim),
            force_alpha,
        },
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

    #[test]
    fn game_defaults_match_existing_presets() {
        let sse = Settings::for_game(4);
        assert!(sse.compress);
        assert_eq!(sse.output_format.compressed, 98);
        assert_eq!(sse.output_format.compressed_without_alpha, 98);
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
    fn crunch_steps_preserve_compression_and_resize_rules() {
        let mut settings = Settings::for_game(4);
        settings.mipmaps = false;
        settings.resize = ResizeSpec::Target(Dimension { w: 128, h: 128 });
        let packed = CrunchInfo {
            width: 512,
            height: 512,
            mip_levels: 1,
            format: 98,
            is_packed: true,
            has_alpha: true,
        };

        let steps = compute_crunch_steps(packed, b"textures/test.dds", &settings);
        assert_eq!(steps.has_resize, 1);
        assert_eq!((steps.resize_width, steps.resize_height), (128, 128));
        assert_eq!(steps.mipmaps, 0);
        assert_eq!(steps.convert, 0);
        assert_eq!(steps.best_format, 98);
    }

    #[test]
    fn crunch_apply_keeps_original_operation_order() {
        let info = CrunchInfo {
            width: 512,
            height: 512,
            mip_levels: 1,
            format: 77,
            is_packed: true,
            has_alpha: true,
        };
        let steps = OptimizationSteps {
            has_resize: 1,
            resize_width: 256,
            resize_height: 256,
            add_transparent_alpha: 0,
            mipmaps: 1,
            best_format: 98,
            convert: 0,
        };
        let mut called = Vec::new();
        apply_crunch_optimization(info, steps, |operation, width, height, format| {
            called.push((operation, width, height, format));
            Ok(())
        })
        .unwrap();

        assert_eq!(
            called,
            [
                (CrunchOperation::Resize, 256, 256, 98),
                (CrunchOperation::GenerateMipmaps, 0, 0, 98),
                (CrunchOperation::Convert, 0, 0, 98),
            ]
        );
    }

    #[test]
    fn crunch_policy_preserves_diffuse_quality_settings() {
        let diffuse = crunch_policy(TextureType::Diffuse as u8);
        assert_eq!(diffuse.gamma, 2.2);
        assert_eq!(diffuse.srgb, 1);
        assert_eq!(diffuse.perceptual, 1);
        assert_eq!(diffuse.endpoint_caching, 0);
        assert_eq!(diffuse.helper_threads, 1);

        let normal = crunch_policy(TextureType::Normal as u8);
        assert_eq!(normal.gamma, 1.0);
        assert_eq!(normal.srgb, 0);
        assert_eq!(normal.perceptual, 0);
    }
}
