use crate::{
    format::Format,
    texture::{mip_dimension, Result, Texture, TextureError},
};
use mipple::{
    alpha::AlphaMode,
    mips::{self, MipAlpha, MipFilter},
    pipeline::{self, EncodeOptions, GpuMode},
    surface::Surface,
    Format as MippleFormat,
};
use std::{
    sync::{Mutex, OnceLock},
    time::Instant,
};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct EncodeProfile {
    pub(crate) source_extract_seconds: f64,
    pub(crate) surface_build_seconds: f64,
    pub(crate) pipeline_encode_seconds: f64,
    pub(crate) pipeline_base_seconds: f64,
    pub(crate) output_append_seconds: f64,
}

fn profile_slot() -> &'static Mutex<Option<EncodeProfile>> {
    static PROFILE: OnceLock<Mutex<Option<EncodeProfile>>> = OnceLock::new();
    PROFILE.get_or_init(|| Mutex::new(None))
}

pub(crate) fn reset_encode_profile() {
    *profile_slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

pub(crate) fn last_encode_profile() -> Option<EncodeProfile> {
    *profile_slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn set_encode_profile(profile: EncodeProfile) {
    *profile_slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(profile);
}

fn profile_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("BTU_MIPPLE_PROFILE").is_some())
}

fn encode_effort() -> u8 {
    static EFFORT: OnceLock<u8> = OnceLock::new();
    *EFFORT.get_or_init(|| {
        std::env::var("BTU_MIPPLE_ENCODE_EFFORT")
            .ok()
            .and_then(|value| value.parse::<u8>().ok())
            .filter(|&effort| effort <= 9)
            .unwrap_or(5)
    })
}

fn encode_pool() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .stack_size(16 * 1024 * 1024)
            .build()
            .expect("Mipple's Rayon pool should initialize")
    })
}

fn pixel_size(format: Format) -> Option<usize> {
    use Format as F;
    Some(match format {
        F::R8Unorm | F::R8Snorm => 1,
        F::Rg8Unorm | F::Rg8Snorm => 2,
        F::Rgba8Unorm | F::Rgba8UnormSrgb | F::Rgba8Snorm | F::Bgra8Unorm | F::Bgra8UnormSrgb => {
            4
        }
        _ => return None,
    })
}

fn expected_len(width: u32, height: u32, pixel_size: usize) -> Option<usize> {
    usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(pixel_size)
}

pub(crate) fn supports_uncompressed(format: Format) -> bool {
    pixel_size(format).is_some()
}

fn surface_from_bytes(format: Format, width: u32, height: u32, bytes: &[u8]) -> Option<Surface> {
    let bpp = pixel_size(format)?;
    if bytes.len() != expected_len(width, height, bpp)? {
        return None;
    }

    use Format as F;
    let pixels = bytes
        .chunks_exact(bpp)
        .map(|pixel| match format {
            F::R8Unorm | F::R8Snorm => [pixel[0], 0, 0, 255],
            F::Rg8Unorm | F::Rg8Snorm => [pixel[0], pixel[1], 0, 255],
            F::Rgba8Unorm | F::Rgba8UnormSrgb | F::Rgba8Snorm => {
                [pixel[0], pixel[1], pixel[2], pixel[3]]
            }
            F::Bgra8Unorm | F::Bgra8UnormSrgb => {
                [pixel[2], pixel[1], pixel[0], pixel[3]]
            }
            _ => unreachable!(),
        })
        .collect();
    Some(Surface {
        width,
        height,
        pixels,
    })
}

fn surface_from_rgba8(width: u32, height: u32, bytes: &[u8]) -> Option<Surface> {
    if bytes.len() != expected_len(width, height, 4)? {
        return None;
    }
    let pixels = bytes
        .chunks_exact(4)
        .map(|pixel| [pixel[0], pixel[1], pixel[2], pixel[3]])
        .collect();
    Some(Surface {
        width,
        height,
        pixels,
    })
}

fn surface_to_bytes(format: Format, surface: &Surface) -> Option<Vec<u8>> {
    let bpp = pixel_size(format)?;
    let capacity = expected_len(surface.width, surface.height, bpp)?;
    if surface.pixels.len() != expected_len(surface.width, surface.height, 1)? {
        return None;
    }

    use Format as F;
    let mut bytes = Vec::with_capacity(capacity);
    for pixel in &surface.pixels {
        match format {
            F::R8Unorm | F::R8Snorm => bytes.push(pixel[0]),
            F::Rg8Unorm | F::Rg8Snorm => bytes.extend_from_slice(&pixel[..2]),
            F::Rgba8Unorm | F::Rgba8UnormSrgb | F::Rgba8Snorm => {
                bytes.extend_from_slice(pixel)
            }
            F::Bgra8Unorm | F::Bgra8UnormSrgb => {
                bytes.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]])
            }
            _ => return None,
        }
    }
    Some(bytes)
}

pub(crate) fn downsample_2x(
    format: Format,
    width: u32,
    height: u32,
    source: &[u8],
) -> Option<Vec<u8>> {
    let surface = surface_from_bytes(format, width, height, source)?;
    let output = mips::downsample(&surface, MipFilter::Linear, false);
    surface_to_bytes(format, &output)
}

pub(crate) fn mip_chain(
    format: Format,
    width: u32,
    height: u32,
    source: &[u8],
) -> Option<Vec<Vec<u8>>> {
    let surface = surface_from_bytes(format, width, height, source)?;
    mips::chain_with(&surface, MipFilter::Linear, MipAlpha::default())
        .iter()
        .map(|level| surface_to_bytes(format, level))
        .collect()
}

fn encode_format(format: Format) -> Option<(MippleFormat, bool)> {
    use Format as F;
    Some(match format {
        F::Bc1Unorm => (MippleFormat::Bc1, false),
        F::Bc1UnormSrgb => (MippleFormat::Bc1, true),
        F::Bc3Unorm => (MippleFormat::Bc3, false),
        F::Bc3UnormSrgb => (MippleFormat::Bc3, true),
        F::Bc4Unorm => (MippleFormat::Bc4, false),
        F::Bc5Unorm => (MippleFormat::Bc5, false),
        F::Bc7Unorm => (MippleFormat::Bc7, false),
        F::Bc7UnormSrgb => (MippleFormat::Bc7, true),
        _ => return None,
    })
}

fn decode_format(format: Format) -> Option<(MippleFormat, Format, bool)> {
    use Format as F;
    Some(match format {
        F::Bc1Unorm => (MippleFormat::Bc1, F::Rgba8Unorm, false),
        F::Bc1UnormSrgb => (MippleFormat::Bc1, F::Rgba8Unorm, true),
        F::Bc3Unorm => (MippleFormat::Bc3, F::Rgba8Unorm, false),
        F::Bc3UnormSrgb => (MippleFormat::Bc3, F::Rgba8Unorm, true),
        F::Bc4Unorm => (MippleFormat::Bc4, F::R8Unorm, false),
        F::Bc5Unorm => (MippleFormat::Bc5, F::Rg8Unorm, false),
        F::Bc7Unorm => (MippleFormat::Bc7, F::Rgba8Unorm, false),
        F::Bc7UnormSrgb => (MippleFormat::Bc7, F::Rgba8Unorm, true),
        _ => return None,
    })
}

pub(crate) fn encode_texture(
    source: &Texture,
    target: Format,
) -> Result<Option<Vec<u8>>> {
    let Some((format, srgb)) = encode_format(target) else {
        return Ok(None);
    };
    if source.depth != 1 {
        return Ok(None);
    }
    if format == MippleFormat::Bc1 && !source.alpha_all_opaque()? {
        return Ok(None);
    }

    let mut options = EncodeOptions::new(format);
    options.effort = encode_effort();
    options.srgb = srgb;
    options.mips = false;
    options.alpha = AlphaMode::Data;
    options.gpu = GpuMode::Off;
    options.rdo.lambda = 0.0;
    options.rdo.reduce_entropy = false;

    let mut data = Vec::new();
    let mut profile = EncodeProfile::default();
    let profile_enabled = profile_enabled();
    for layer in 0..source.layers {
        for mip in 0..source.mip_levels {
            let width = mip_dimension(source.width, mip);
            let height = mip_dimension(source.height, mip);
            let started = profile_enabled.then(Instant::now);
            let rgba = source.mip_rgba8(layer, mip)?;
            if let Some(started) = started {
                profile.source_extract_seconds += started.elapsed().as_secs_f64();
            }

            let started = profile_enabled.then(Instant::now);
            let surface = surface_from_rgba8(width, height, &rgba)
                .ok_or(TextureError::BadInput)?;
            if let Some(started) = started {
                profile.surface_build_seconds += started.elapsed().as_secs_f64();
            }

            let started = profile_enabled.then(Instant::now);
            let (encoded, report) = encode_pool().install(|| pipeline::encode(&surface, &options));
            if let Some(started) = started {
                profile.pipeline_encode_seconds += started.elapsed().as_secs_f64();
                profile.pipeline_base_seconds += report.base_secs;
            }
            let Some(level) = encoded.levels.first() else {
                return Err(TextureError::BadInput);
            };
            let started = profile_enabled.then(Instant::now);
            data.extend_from_slice(&level.data);
            if let Some(started) = started {
                profile.output_append_seconds += started.elapsed().as_secs_f64();
            }
        }
    }
    if profile_enabled {
        set_encode_profile(profile);
    }
    Ok(Some(data))
}

pub(crate) fn decode_texture(
    source: &Texture,
) -> Result<Option<(Format, Vec<u8>)>> {
    let Some((format, output_format, srgb)) = decode_format(source.format) else {
        return Ok(None);
    };
    if source.depth != 1 {
        return Ok(None);
    }

    let mut data = Vec::new();
    for layer in 0..source.layers {
        for mip in 0..source.mip_levels {
            let width = mip_dimension(source.width, mip);
            let height = mip_dimension(source.height, mip);
            let blocks = source.mip_data(layer, mip)?;
            let surface = pipeline::decode_blocks(format, blocks, width, height, srgb, false);
            let pixels = surface_to_bytes(output_format, &surface).ok_or(TextureError::BadInput)?;
            data.extend_from_slice(&pixels);
        }
    }
    Ok(Some((output_format, data)))
}
