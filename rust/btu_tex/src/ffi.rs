use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    slice,
};

use crate::{texture, Format, Texture, TextureError, TextureInfo};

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
pub unsafe extern "C" fn btu_tex_create(
    info: TextureInfo,
    output: *mut *mut BtuTexTexture,
) -> i32 {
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
pub unsafe extern "C" fn btu_tex_equal(
    lhs: *const BtuTexTexture,
    rhs: *const BtuTexTexture,
) -> u8 {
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
pub unsafe extern "C" fn btu_tex_make_transparent_alpha(
    texture: *mut BtuTexTexture,
) -> i32 {
    run(|| texture_mut(texture)?.make_transparent_alpha())
}

#[no_mangle]
pub unsafe extern "C" fn btu_tex_convert(
    texture: *mut BtuTexTexture,
    format: i32,
) -> i32 {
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
pub unsafe extern "C" fn btu_tex_generate_mipmaps(
    texture: *mut BtuTexTexture,
) -> i32 {
    run(|| texture_mut(texture)?.generate_mipmaps())
}

#[cfg(feature = "mipple-backend")]
#[no_mangle]
pub extern "C" fn btu_tex_mipple_profile_reset() {
    crate::mipple_backend::reset_encode_profile();
}

#[cfg(feature = "mipple-backend")]
#[no_mangle]
pub unsafe extern "C" fn btu_tex_mipple_profile_get(
    output: *mut BtuTexMippleProfile,
) -> i32 {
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
