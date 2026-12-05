use std::{
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
    slice,
};

use crate::{
    dimension::{self, Dimension, ResizeRatio},
    formats::{self, BestFormatFor, GuessBestFormatArgs},
    optimize::{self, OptimizationSteps, ResizeSpec, Settings, SettingsOutput, SettingsView},
    texture, Format, Texture, TextureError, TextureInfo,
};

#[repr(C)]
pub struct BtuTexTexture {
    inner: Texture,
}

#[repr(C)]
#[derive(Default)]
pub struct BtuTexBuffer {
    data: *mut u8,
    len: usize,
    capacity: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CrunchInfoView {
    width: usize,
    height: usize,
    mip_levels: u32,
    format: i32,
    is_packed: u8,
    has_alpha: u8,
}

type CrunchOperation = unsafe extern "C" fn(*mut c_void, u8, usize, usize, i32) -> i32;

const STATUS_OK: i32 = 0;
const STATUS_UNKNOWN: i32 = 1;
const STATUS_BAD_INPUT: i32 = 2;
const STATUS_MEMORY: i32 = 3;
const STATUS_WRITE: i32 = 4;
const STATUS_READ: i32 = 5;

#[cfg(feature = "mipple-backend")]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BtuTexMippleProfile {
    source_extract_seconds: f64,
    surface_build_seconds: f64,
    pipeline_encode_seconds: f64,
    pipeline_base_seconds: f64,
    output_append_seconds: f64,
}

fn status(error: TextureError) -> i32 {
    match error {
        TextureError::Unknown => STATUS_UNKNOWN,
        TextureError::BadInput => STATUS_BAD_INPUT,
        TextureError::MemoryAllocation => STATUS_MEMORY,
        TextureError::WriteFailure => STATUS_WRITE,
        TextureError::ReadFailure => STATUS_READ,
    }
}

fn run(operation: impl FnOnce() -> texture::Result<()>) -> i32 {
    match catch_unwind(AssertUnwindSafe(operation)) {
        Ok(Ok(())) => STATUS_OK,
        Ok(Err(error)) => status(error),
        Err(_) => STATUS_UNKNOWN,
    }
}

fn into_buffer(mut data: Vec<u8>, output: *mut BtuTexBuffer) -> texture::Result<()> {
    if output.is_null() {
        return Err(TextureError::BadInput);
    }
    let buffer = BtuTexBuffer {
        data: data.as_mut_ptr(),
        len: data.len(),
        capacity: data.capacity(),
    };
    std::mem::forget(data);
    unsafe { *output = buffer };
    Ok(())
}

unsafe fn input_slice<'a>(data: *const u8, len: usize) -> texture::Result<&'a [u8]> {
    if len == 0 {
        return Ok(&[]);
    }
    if data.is_null() {
        return Err(TextureError::BadInput);
    }
    Ok(slice::from_raw_parts(data, len))
}

unsafe fn texture_ref<'a>(texture: *const BtuTexTexture) -> texture::Result<&'a Texture> {
    texture
        .as_ref()
        .map(|texture| &texture.inner)
        .ok_or(TextureError::BadInput)
}

unsafe fn texture_mut<'a>(texture: *mut BtuTexTexture) -> texture::Result<&'a mut Texture> {
    texture
        .as_mut()
        .map(|texture| &mut texture.inner)
        .ok_or(TextureError::BadInput)
}

unsafe fn settings_from_view(view: *const SettingsView) -> texture::Result<Settings> {
    let view = view.as_ref().ok_or(TextureError::BadInput)?;
    let resize = match view.resize_kind {
        0 => ResizeSpec::None,
        1 => ResizeSpec::Ratio(ResizeRatio {
            ratio: view.resize_ratio,
            min: Dimension {
                w: view.resize_min_width,
                h: view.resize_min_height,
            },
        }),
        2 => ResizeSpec::Target(Dimension {
            w: view.resize_width,
            h: view.resize_height,
        }),
        _ => return Err(TextureError::BadInput),
    };

    if view.allowed_formats_len > 0 && view.allowed_formats.is_null() {
        return Err(TextureError::BadInput);
    }
    let allowed_formats = if view.allowed_formats_len == 0 {
        Vec::new()
    } else {
        slice::from_raw_parts(view.allowed_formats, view.allowed_formats_len).to_vec()
    };
    if view.landscape_textures_len > 0 && view.landscape_textures.is_null() {
        return Err(TextureError::BadInput);
    }
    let text_views = if view.landscape_textures_len == 0 {
        &[][..]
    } else {
        slice::from_raw_parts(view.landscape_textures, view.landscape_textures_len)
    };
    let mut landscape_textures = Vec::with_capacity(text_views.len());
    for text in text_views {
        landscape_textures.push(input_slice(text.data, text.len)?.to_vec());
    }

    Ok(Settings {
        game: view.game,
        compress: view.compress != 0,
        resize,
        mipmaps: view.mipmaps != 0,
        use_format_whitelist: view.use_format_whitelist != 0,
        allowed_formats,
        output_format: view.output_format,
        landscape_textures,
    })
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_load(
    data: *const u8,
    len: usize,
    output: *mut *mut BtuTexTexture,
) -> i32 {
    if output.is_null() {
        return STATUS_BAD_INPUT;
    }
    *output = std::ptr::null_mut();
    run(|| {
        let bytes = input_slice(data, len)?;
        let texture = Texture::from_bytes(bytes)?;
        *output = Box::into_raw(Box::new(BtuTexTexture { inner: texture }));
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_create(info: TextureInfo, output: *mut *mut BtuTexTexture) -> i32 {
    if output.is_null() {
        return STATUS_BAD_INPUT;
    }
    *output = std::ptr::null_mut();
    run(|| {
        let texture = Texture::create(info)?;
        *output = Box::into_raw(Box::new(BtuTexTexture { inner: texture }));
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_settings_default(game: u8, output: *mut SettingsOutput) -> i32 {
    if output.is_null() {
        return STATUS_BAD_INPUT;
    }
    run(|| {
        let settings = Settings::for_game(game);
        let (
            resize_kind,
            resize_ratio,
            resize_width,
            resize_height,
            resize_min_width,
            resize_min_height,
        ) = match settings.resize {
            ResizeSpec::None => (0, 0, 0, 0, 0, 0),
            ResizeSpec::Ratio(ratio) => (1, ratio.ratio, 0, 0, ratio.min.w, ratio.min.h),
            ResizeSpec::Target(dim) => (2, 0, dim.w, dim.h, 0, 0),
        };
        if settings.allowed_formats.len() > SettingsOutput::default().allowed_formats.len() {
            return Err(TextureError::BadInput);
        }
        let mut output_value = SettingsOutput {
            game: settings.game,
            compress: u8::from(settings.compress),
            resize_kind,
            resize_ratio,
            resize_width,
            resize_height,
            resize_min_width,
            resize_min_height,
            mipmaps: u8::from(settings.mipmaps),
            use_format_whitelist: u8::from(settings.use_format_whitelist),
            output_format: settings.output_format,
            ..SettingsOutput::default()
        };
        output_value.allowed_formats_len = settings.allowed_formats.len();
        output_value.allowed_formats[..settings.allowed_formats.len()]
            .copy_from_slice(&settings.allowed_formats);
        *output = output_value;
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_crunch_policy(
    texture_type: u8,
    output: *mut optimize::CrunchPolicy,
) -> i32 {
    if output.is_null() {
        return STATUS_BAD_INPUT;
    }
    *output = optimize::crunch_policy(texture_type);
    STATUS_OK
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_compute_optimization_steps(
    texture: *const BtuTexTexture,
    path: *const u8,
    path_len: usize,
    settings: *const SettingsView,
    output: *mut OptimizationSteps,
) -> i32 {
    if output.is_null() {
        return STATUS_BAD_INPUT;
    }
    *output = OptimizationSteps::default();
    run(|| {
        let texture = texture_ref(texture)?;
        let path = input_slice(path, path_len)?;
        let settings = settings_from_view(settings)?;
        *output = optimize::compute_texture_steps(texture, path, &settings);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_compute_crunch_optimization_steps(
    info: CrunchInfoView,
    path: *const u8,
    path_len: usize,
    settings: *const SettingsView,
    output: *mut OptimizationSteps,
) -> i32 {
    if output.is_null() {
        return STATUS_BAD_INPUT;
    }
    *output = OptimizationSteps::default();
    run(|| {
        let path = input_slice(path, path_len)?;
        let settings = settings_from_view(settings)?;
        *output = optimize::compute_crunch_steps(
            optimize::CrunchInfo {
                width: info.width,
                height: info.height,
                mip_levels: info.mip_levels,
                format: info.format,
                is_packed: info.is_packed != 0,
                has_alpha: info.has_alpha != 0,
            },
            path,
            &settings,
        );
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_apply_optimization(
    texture: *mut BtuTexTexture,
    steps: *const OptimizationSteps,
) -> i32 {
    if steps.is_null() {
        return STATUS_BAD_INPUT;
    }
    run(|| optimize::optimize_texture(texture_mut(texture)?, *steps))
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_apply_crunch_optimization(
    info: CrunchInfoView,
    steps: *const OptimizationSteps,
    context: *mut c_void,
    operation: Option<CrunchOperation>,
) -> i32 {
    if steps.is_null() || operation.is_none() {
        return STATUS_BAD_INPUT;
    }
    let steps = *steps;
    let operation = operation.unwrap();
    run(|| {
        optimize::apply_crunch_optimization(
            optimize::CrunchInfo {
                width: info.width,
                height: info.height,
                mip_levels: info.mip_levels,
                format: info.format,
                is_packed: info.is_packed != 0,
                has_alpha: info.has_alpha != 0,
            },
            steps,
            |kind, width, height, format| {
                let result = operation(context, kind as u8, width, height, format);
                if result == STATUS_OK {
                    Ok(())
                } else {
                    Err(TextureError::Unknown)
                }
            },
        )
    })
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_free(texture: *mut BtuTexTexture) {
    if !texture.is_null() {
        drop(Box::from_raw(texture));
    }
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_info(texture: *const BtuTexTexture) -> TextureInfo {
    texture_ref(texture).map_or_else(|_| TextureInfo::default(), Texture::info)
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_equal(lhs: *const BtuTexTexture, rhs: *const BtuTexTexture) -> u8 {
    match (texture_ref(lhs), texture_ref(rhs)) {
        (Ok(lhs), Ok(rhs)) => u8::from(lhs == rhs),
        _ => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_copy_data(
    texture: *const BtuTexTexture,
    output: *mut BtuTexBuffer,
) -> i32 {
    run(|| into_buffer(texture_ref(texture)?.data.clone(), output))
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_replace_data(
    texture: *mut BtuTexTexture,
    data: *const u8,
    len: usize,
) -> i32 {
    run(|| {
        let target = texture_mut(texture)?;
        let bytes = input_slice(data, len)?;
        if bytes.len() != target.data.len() {
            return Err(TextureError::BadInput);
        }
        target.data.copy_from_slice(bytes);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_mip_rgba8(
    texture: *const BtuTexTexture,
    layer: u32,
    mip: u32,
    output: *mut BtuTexBuffer,
) -> i32 {
    run(|| into_buffer(texture_ref(texture)?.mip_rgba8(layer, mip)?, output))
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_alpha_all_opaque(
    texture: *const BtuTexTexture,
    output: *mut u8,
) -> i32 {
    if output.is_null() {
        return STATUS_BAD_INPUT;
    }
    run(|| {
        *output = u8::from(texture_ref(texture)?.alpha_all_opaque()?);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_save(
    texture: *const BtuTexTexture,
    output: *mut BtuTexBuffer,
) -> i32 {
    run(|| into_buffer(texture_ref(texture)?.to_bytes()?, output))
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_decompress(texture: *mut BtuTexTexture) -> i32 {
    run(|| texture_mut(texture)?.decompress())
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_make_transparent_alpha(texture: *mut BtuTexTexture) -> i32 {
    run(|| texture_mut(texture)?.make_transparent_alpha())
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_convert(texture: *mut BtuTexTexture, format: i32) -> i32 {
    run(|| texture_mut(texture)?.convert(Format::from_raw(format)))
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_resize(
    texture: *mut BtuTexTexture,
    width: u32,
    height: u32,
) -> i32 {
    run(|| texture_mut(texture)?.resize(width, height))
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_generate_mipmaps(texture: *mut BtuTexTexture) -> i32 {
    run(|| texture_mut(texture)?.generate_mipmaps())
}

#[cfg(feature = "mipple-backend")]
#[no_mangle]
pub extern "C" fn btu_tex_mipple_profile_reset() {
    crate::mipple_backend::reset_encode_profile();
}

#[cfg(feature = "mipple-backend")]
#[no_mangle]
pub unsafe extern "C" fn btu_tex_mipple_profile_get(output: *mut BtuTexMippleProfile) -> i32 {
    if output.is_null() {
        return -1;
    }
    let Some(profile) = crate::mipple_backend::last_encode_profile() else {
        return 0;
    };
    *output = BtuTexMippleProfile {
        source_extract_seconds: profile.source_extract_seconds,
        surface_build_seconds: profile.surface_build_seconds,
        pipeline_encode_seconds: profile.pipeline_encode_seconds,
        pipeline_base_seconds: profile.pipeline_base_seconds,
        output_append_seconds: profile.output_append_seconds,
    };
    1
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_mse(
    lhs: *const BtuTexTexture,
    rhs: *const BtuTexTexture,
    output: *mut f32,
) -> i32 {
    if output.is_null() {
        return STATUS_BAD_INPUT;
    }
    run(|| {
        *output = texture::mse(texture_ref(lhs)?, texture_ref(rhs)?)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn btu_tex_dimension_is_pow2(value: usize) -> u8 {
    u8::from(dimension::is_pow2(value))
}

#[no_mangle]
pub extern "C" fn btu_tex_dimension_upper_pow2(value: usize) -> usize {
    dimension::upper_pow2(value)
}

#[no_mangle]
pub extern "C" fn btu_tex_dimension_nearest_pow2(value: usize) -> usize {
    dimension::nearest_pow2(value)
}

#[no_mangle]
pub extern "C" fn btu_tex_dimension_sanitize(
    width: usize,
    height: usize,
    ratio_threshold: u8,
    pow2_threshold: u8,
) -> Dimension {
    dimension::sanitize_dimensions(
        Dimension {
            w: width,
            h: height,
        },
        ratio_threshold,
        pow2_threshold,
    )
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_dimension_scale_fit(
    number: usize,
    target: usize,
    number2: usize,
    output_number: *mut usize,
    output_number2: *mut usize,
) -> i32 {
    if output_number.is_null() || output_number2.is_null() {
        return STATUS_BAD_INPUT;
    }
    let (scaled, fixed) = dimension::scale_fit(number, target, number2);
    *output_number = fixed;
    *output_number2 = scaled;
    STATUS_OK
}

#[no_mangle]
pub extern "C" fn btu_tex_dimension_compute_resize(
    width: usize,
    height: usize,
    target_width: usize,
    target_height: usize,
) -> Dimension {
    dimension::compute_resize_dimension(
        Dimension {
            w: width,
            h: height,
        },
        Dimension {
            w: target_width,
            h: target_height,
        },
    )
}

#[no_mangle]
pub extern "C" fn btu_tex_dimension_compute_resize_ratio(
    width: usize,
    height: usize,
    ratio: u8,
    min_width: usize,
    min_height: usize,
) -> Dimension {
    dimension::compute_resize_dimension_ratio(
        Dimension {
            w: width,
            h: height,
        },
        ResizeRatio {
            ratio,
            min: Dimension {
                w: min_width,
                h: min_height,
            },
        },
    )
}

#[no_mangle]
pub extern "C" fn btu_tex_optimal_mip_count(width: usize, height: usize) -> usize {
    dimension::optimal_mip_count(Dimension {
        w: width,
        h: height,
    })
}

#[no_mangle]
pub extern "C" fn btu_tex_format_is_compressed(format: i32) -> u8 {
    u8::from(formats::format_is_compressed(format))
}

#[no_mangle]
pub extern "C" fn btu_tex_format_has_alpha(format: i32) -> u8 {
    u8::from(formats::format_has_alpha(format))
}

#[no_mangle]
pub extern "C" fn btu_tex_guess_best_format(
    current_format: i32,
    uncompressed: i32,
    uncompressed_without_alpha: i32,
    compressed: i32,
    compressed_without_alpha: i32,
    opaque_alpha: u8,
    allow_compressed: u8,
    force_alpha: u8,
) -> i32 {
    formats::guess_best_format(
        current_format,
        BestFormatFor {
            uncompressed,
            uncompressed_without_alpha,
            compressed,
            compressed_without_alpha,
        },
        GuessBestFormatArgs {
            opaque_alpha: opaque_alpha != 0,
            allow_compressed: allow_compressed != 0,
            force_alpha: force_alpha != 0,
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_guess_texture_type(data: *const u8, len: usize) -> i32 {
    let Ok(data) = input_slice(data, len) else {
        return -1;
    };
    formats::guess_texture_type(data).map_or(-1, |value| value as i32)
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_buffer_free(buffer: *mut BtuTexBuffer) {
    if buffer.is_null() {
        return;
    }
    let value = &mut *buffer;
    if !value.data.is_null() {
        drop(Vec::from_raw_parts(value.data, value.len, value.capacity));
        *value = BtuTexBuffer::default();
    }
}
