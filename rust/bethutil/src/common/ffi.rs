use std::{
    mem::size_of,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    ptr, slice, str,
};

use crate::{
    Game, Settings, Texture,
    texture::{
        dimension::{Dimension, ResizeRatio},
        optimize::{OptimizationSteps, ResizeSpec, compute_texture_steps, optimize_texture},
    },
};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FfiSlice {
    data: *const u8,
    len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FfiBuffer {
    data: *mut u8,
    len: usize,
}

#[repr(C)]
pub struct FfiOptions {
    game: FfiSlice,
    compress: u8,
    mipmaps: u8,
    resize_kind: FfiSlice,
    width: usize,
    height: usize,
    ratio: u8,
    min_width: usize,
    min_height: usize,
    landscape_textures: *const FfiSlice,
    landscape_textures_len: usize,
    mode: FfiSlice,
}

#[repr(C)]
#[derive(Default)]
pub struct FfiResult {
    status: FfiBuffer,
    data: FfiBuffer,
    steps: FfiBuffer,
    error: FfiBuffer,
}

impl Default for FfiBuffer {
    fn default() -> Self {
        Self {
            data: ptr::null_mut(),
            len: 0,
        }
    }
}

struct ProcessOutput {
    status: &'static str,
    data: Vec<u8>,
    steps: String,
}

fn game_from_str(value: &str) -> Result<Game, String> {
    match value {
        "tes3" => Ok(Game::Tes3),
        "tes4" => Ok(Game::Tes4),
        "fnv" => Ok(Game::Fnv),
        "sle" => Ok(Game::Sle),
        "sse" => Ok(Game::Sse),
        "fo4" => Ok(Game::Fo4),
        "starfield" => Ok(Game::Starfield),
        "custom" => Ok(Game::Custom),
        _ => Err(format!("unknown texture target game: {value}")),
    }
}

unsafe fn read_slice<'a>(value: FfiSlice) -> Result<&'a [u8], String> {
    if value.len == 0 {
        return Ok(&[]);
    }
    if value.data.is_null() || value.len > isize::MAX as usize {
        return Err("invalid texture buffer passed across the C++ boundary".to_owned());
    }

    // The C++ wrapper guarantees that the byte range remains valid for this call.
    Ok(unsafe { slice::from_raw_parts(value.data, value.len) })
}

unsafe fn read_str<'a>(value: FfiSlice) -> Result<&'a str, String> {
    str::from_utf8(unsafe { read_slice(value)? })
        .map_err(|_| "texture path and settings must be UTF-8".to_owned())
}

fn resize_spec(options: &FfiOptions) -> Result<ResizeSpec, String> {
    let kind = unsafe { read_str(options.resize_kind)? };
    match kind {
        "none" => Ok(ResizeSpec::None),
        "ratio" if options.ratio > 0 => Ok(ResizeSpec::Ratio(ResizeRatio {
            ratio: options.ratio,
            min: Dimension {
                w: options.min_width,
                h: options.min_height,
            },
        })),
        "ratio" => Err("resize ratio must be greater than zero".to_owned()),
        "target" => Ok(ResizeSpec::Target(Dimension {
            w: options.width,
            h: options.height,
        })),
        _ => Err(format!("unknown texture resize mode: {kind}")),
    }
}

fn landscape_textures(options: &FfiOptions) -> Result<Vec<crate::NormalizedPath>, String> {
    if options.landscape_textures_len == 0 {
        return Ok(Vec::new());
    }
    if options.landscape_textures.is_null()
        || options.landscape_textures_len > isize::MAX as usize / size_of::<FfiSlice>()
    {
        return Err("invalid landscape texture list passed across the C++ boundary".to_owned());
    }

    let paths = unsafe {
        slice::from_raw_parts(options.landscape_textures, options.landscape_textures_len)
    };
    paths
        .iter()
        .map(|path| {
            let path = unsafe { read_str(*path)? };
            Ok(crate::NormalizedPath::new(path, crate::TEXTURES_PREFIX))
        })
        .collect()
}

fn is_empty(steps: &OptimizationSteps) -> bool {
    steps.resize.is_none() && !steps.add_transparent_alpha && !steps.mipmaps && !steps.convert
}

fn describe_steps(steps: &OptimizationSteps) -> String {
    let mut descriptions = Vec::new();
    if steps.convert {
        descriptions.push(format!("convert to {:?}", steps.best_format));
    }
    if steps.mipmaps {
        descriptions.push("generate mipmaps".to_owned());
    }
    if steps.add_transparent_alpha {
        descriptions.push("add transparent alpha".to_owned());
    }
    if let Some(resize) = steps.resize {
        descriptions.push(format!("resize to {}x{}", resize.w, resize.h));
    }
    descriptions.join(", ")
}

fn process(path: &str, data: &[u8], options: &FfiOptions) -> Result<ProcessOutput, String> {
    let mode = unsafe { read_str(options.mode)? };
    if !matches!(mode, "normal" | "dry_run" | "forced") {
        return Err(format!("unknown texture processing mode: {mode}"));
    }

    let game = game_from_str(unsafe { read_str(options.game)? })?;
    let resize = resize_spec(options)?;
    let mut settings = Settings::for_game(game);
    settings.compress = options.compress != 0;
    settings.mipmaps = options.mipmaps != 0;
    settings.resize = resize;
    settings.landscape_textures = landscape_textures(options)?;

    let mut texture = Texture::from_bytes(data).map_err(|error| error.to_string())?;
    let mut steps = compute_texture_steps(&texture, Path::new(path), &settings)
        .map_err(|error| error.to_string())?;
    if mode == "forced" {
        steps.convert = true;
    }

    if is_empty(&steps) {
        return Ok(ProcessOutput {
            status: "no_work",
            data: Vec::new(),
            steps: String::new(),
        });
    }

    let description = describe_steps(&steps);
    if mode == "dry_run" {
        return Ok(ProcessOutput {
            status: "dry_run",
            data: Vec::new(),
            steps: description,
        });
    }

    optimize_texture(&mut texture, steps).map_err(|error| error.to_string())?;
    let output = texture.to_bytes().map_err(|error| error.to_string())?;
    Ok(ProcessOutput {
        status: "processed",
        data: output,
        steps: description,
    })
}

fn into_buffer(bytes: Vec<u8>) -> FfiBuffer {
    let boxed = bytes.into_boxed_slice();
    let len = boxed.len();
    FfiBuffer {
        data: Box::into_raw(boxed).cast::<u8>(),
        len,
    }
}

fn set_error(result: &mut FfiResult, message: String) {
    result.status = into_buffer(b"error".to_vec());
    result.error = into_buffer(message.into_bytes());
}

/// Processes a DDS using the Rust texture pipeline for the C++ wrapper.
///
/// # Safety
/// `path`, `input`, `options`, and `result` must point to valid storage for the
/// duration of the call. The input ranges must be readable, and `result` must
/// be zero-initialized or have been released with `bethutil_tex_result_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_tex_process(
    path: FfiSlice,
    input: FfiSlice,
    options: *const FfiOptions,
    result: *mut FfiResult,
) -> u8 {
    if options.is_null() || result.is_null() {
        return 0;
    }

    let output = unsafe { &mut *result };
    *output = FfiResult::default();
    let processed = catch_unwind(AssertUnwindSafe(|| {
        let options = unsafe { &*options };
        let path = unsafe { read_str(path)? };
        let input = unsafe { read_slice(input)? };
        process(path, input, options)
    }));

    match processed {
        Ok(Ok(processed)) => {
            output.status = into_buffer(processed.status.as_bytes().to_vec());
            output.data = into_buffer(processed.data);
            output.steps = into_buffer(processed.steps.into_bytes());
        }
        Ok(Err(error)) => set_error(output, error),
        Err(_) => set_error(output, "Rust texture backend panicked".to_owned()),
    }
    1
}

/// Releases buffers returned by `bethutil_tex_process`.
///
/// # Safety
/// `result` must point to a result previously initialized by
/// `bethutil_tex_process` and not already released.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_tex_result_free(result: *mut FfiResult) {
    if result.is_null() {
        return;
    }

    let result = unsafe { &mut *result };
    for buffer in [result.status, result.data, result.steps, result.error] {
        if !buffer.data.is_null() {
            let slice = ptr::slice_from_raw_parts_mut(buffer.data, buffer.len);
            drop(unsafe { Box::from_raw(slice) });
        }
    }
    *result = FfiResult::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ffi_slice(value: &'static [u8]) -> FfiSlice {
        FfiSlice {
            data: value.as_ptr(),
            len: value.len(),
        }
    }

    fn make_options(game: &'static [u8], mode: &'static [u8], resize: &'static [u8]) -> FfiOptions {
        FfiOptions {
            game: ffi_slice(game),
            compress: 0,
            mipmaps: 0,
            resize_kind: ffi_slice(resize),
            width: 0,
            height: 0,
            ratio: 0,
            min_width: 0,
            min_height: 0,
            landscape_textures: ptr::null(),
            landscape_textures_len: 0,
            mode: ffi_slice(mode),
        }
    }

    fn test_dds() -> Vec<u8> {
        Texture::create(crate::TextureInfo::new(4, 4, crate::Format::R8G8B8A8_UNORM))
            .unwrap()
            .to_bytes()
            .unwrap()
    }

    fn buffer_bytes(buffer: FfiBuffer) -> Vec<u8> {
        if buffer.data.is_null() {
            return Vec::new();
        }
        unsafe { slice::from_raw_parts(buffer.data, buffer.len).to_vec() }
    }

    #[test]
    fn validates_games_and_ffi_slices() {
        for (name, game) in [
            ("tes3", Game::Tes3),
            ("tes4", Game::Tes4),
            ("fnv", Game::Fnv),
            ("sle", Game::Sle),
            ("sse", Game::Sse),
            ("fo4", Game::Fo4),
            ("starfield", Game::Starfield),
            ("custom", Game::Custom),
        ] {
            assert_eq!(game_from_str(name), Ok(game));
        }
        assert!(
            game_from_str("unknown")
                .unwrap_err()
                .contains("unknown texture target game")
        );

        let bytes = [1, 2, 3];
        unsafe {
            assert_eq!(
                read_slice(FfiSlice {
                    data: ptr::null(),
                    len: 0,
                })
                .unwrap(),
                &[] as &[u8]
            );
            assert!(
                read_slice(FfiSlice {
                    data: ptr::null(),
                    len: 1,
                })
                .is_err()
            );
            assert!(
                read_slice(FfiSlice {
                    data: ptr::NonNull::<u8>::dangling().as_ptr(),
                    len: isize::MAX as usize + 1,
                })
                .is_err()
            );
            assert_eq!(
                read_slice(FfiSlice {
                    data: bytes.as_ptr(),
                    len: bytes.len(),
                })
                .unwrap(),
                bytes
            );
            assert_eq!(read_str(ffi_slice(b"valid")).unwrap(), "valid");
            assert!(read_str(ffi_slice(b"\xff")).is_err());
        }
    }

    #[test]
    fn parses_resize_modes_and_landscape_paths() {
        let mut options = make_options(b"tes4", b"normal", b"none");
        assert!(matches!(resize_spec(&options), Ok(ResizeSpec::None)));

        options.resize_kind = ffi_slice(b"ratio");
        options.ratio = 2;
        options.min_width = 64;
        options.min_height = 32;
        assert!(matches!(resize_spec(&options), Ok(ResizeSpec::Ratio(_))));
        options.ratio = 0;
        assert!(resize_spec(&options).is_err());

        options.resize_kind = ffi_slice(b"target");
        options.width = 16;
        options.height = 8;
        assert!(matches!(resize_spec(&options), Ok(ResizeSpec::Target(_))));
        options.resize_kind = ffi_slice(b"unknown");
        assert!(resize_spec(&options).is_err());

        assert_eq!(landscape_textures(&options).unwrap(), Vec::new());
        options.landscape_textures_len = 1;
        assert!(landscape_textures(&options).is_err());
        options.landscape_textures = ptr::NonNull::<FfiSlice>::dangling().as_ptr();
        options.landscape_textures_len = isize::MAX as usize / size_of::<FfiSlice>() + 1;
        assert!(landscape_textures(&options).is_err());

        let paths = [ffi_slice(b"mods/textures/landscape/mountain.dds")];
        options.landscape_textures = paths.as_ptr();
        options.landscape_textures_len = paths.len();
        assert_eq!(
            landscape_textures(&options).unwrap()[0].as_str(),
            "landscape/mountain.dds"
        );
    }

    #[test]
    fn describes_and_processes_texture_steps() {
        let empty = OptimizationSteps {
            resize: None,
            add_transparent_alpha: false,
            mipmaps: false,
            best_format: crate::Format::R8G8B8A8_UNORM,
            convert: false,
        };
        assert!(is_empty(&empty));
        assert_eq!(describe_steps(&empty), "");

        let all_steps = OptimizationSteps {
            resize: Some(Dimension { w: 2, h: 1 }),
            add_transparent_alpha: true,
            mipmaps: true,
            best_format: crate::Format::BC1_UNORM,
            convert: true,
        };
        assert!(!is_empty(&all_steps));
        let description = describe_steps(&all_steps);
        assert!(description.contains("convert to"));
        assert!(description.contains("generate mipmaps"));
        assert!(description.contains("add transparent alpha"));
        assert!(description.contains("resize to 2x1"));

        let data = test_dds();
        let options = make_options(b"tes4", b"normal", b"none");
        let output = process("textures/test.dds", &data, &options).unwrap();
        assert_eq!(output.status, "no_work");
        assert_eq!(output.data, Vec::new());

        let mut options = make_options(b"tes4", b"dry_run", b"target");
        options.width = 2;
        options.height = 2;
        let output = process("textures/test.dds", &data, &options).unwrap();
        assert_eq!(output.status, "dry_run");
        assert_eq!(output.data, Vec::new());
        assert!(output.steps.contains("resize to 2x2"));

        let mut options = make_options(b"tes4", b"normal", b"target");
        options.width = 2;
        options.height = 2;
        let output = process("textures/test.dds", &data, &options).unwrap();
        assert_eq!(output.status, "processed");
        assert_ne!(output.data, Vec::new());

        assert!(
            process(
                "textures/test.dds",
                &data,
                &make_options(b"tes4", b"invalid", b"none")
            )
            .is_err()
        );
        assert!(
            process(
                "textures/test.dds",
                &data,
                &make_options(b"invalid", b"normal", b"none")
            )
            .is_err()
        );
        assert!(
            process(
                "textures/test.dds",
                b"not a DDS",
                &make_options(b"tes4", b"normal", b"none")
            )
            .is_err()
        );
    }

    #[test]
    fn ffi_exports_initialize_error_and_free_results() {
        let options = make_options(b"tes4", b"normal", b"none");
        let data = test_dds();
        let mut result = FfiResult::default();

        assert_eq!(
            unsafe {
                bethutil_tex_process(
                    ffi_slice(b"textures/test.dds"),
                    FfiSlice {
                        data: data.as_ptr(),
                        len: data.len(),
                    },
                    &raw const options,
                    &raw mut result,
                )
            },
            1
        );
        assert_eq!(buffer_bytes(result.status), b"no_work");
        unsafe { bethutil_tex_result_free(&raw mut result) };
        assert!(result.status.data.is_null());

        assert_eq!(
            unsafe {
                bethutil_tex_process(
                    ffi_slice(b"textures/test.dds"),
                    ffi_slice(b"bad DDS"),
                    &raw const options,
                    &raw mut result,
                )
            },
            1
        );
        assert_eq!(buffer_bytes(result.status), b"error");
        assert_ne!(buffer_bytes(result.error), Vec::new());
        unsafe { bethutil_tex_result_free(&raw mut result) };

        assert_eq!(
            unsafe {
                bethutil_tex_process(
                    ffi_slice(b"textures/test.dds"),
                    ffi_slice(b""),
                    ptr::null(),
                    &raw mut result,
                )
            },
            0
        );
        assert_eq!(
            unsafe {
                bethutil_tex_process(
                    ffi_slice(b"textures/test.dds"),
                    ffi_slice(b""),
                    &raw const options,
                    ptr::null_mut(),
                )
            },
            0
        );
        unsafe { bethutil_tex_result_free(ptr::null_mut()) };
    }
}
