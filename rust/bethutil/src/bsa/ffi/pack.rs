use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    ptr, slice,
};

use super::super::{AllowedPath, PackFileFilter, PackSettings, Packer, preview};
use super::{
    AllowFileCallback, BsaArchiveHandle, BsaPackerHandle, ByteSlice, FfiAllowedPath,
    FfiPackSettings, NativePath, PackNextResult, PackNextStatus, PackPreviewOutput,
    archive::archive_paths_bytes, encode_path_record, into_buffer, path_from_ffi, read_bytes,
};

unsafe fn copy_allowed_paths(
    paths: *const FfiAllowedPath,
    len: usize,
) -> Result<Vec<AllowedPath>, String> {
    if len == 0 {
        return Ok(Vec::new());
    }
    if paths.is_null() || len > isize::MAX as usize / std::mem::size_of::<FfiAllowedPath>() {
        return Err("invalid archive path settings passed across the C ABI".to_owned());
    }

    unsafe { slice::from_raw_parts(paths, len) }
        .iter()
        .map(|path| {
            let extension = std::str::from_utf8(unsafe { read_bytes(path.extension)? })
                .map_err(|_| "archive extensions must be UTF-8".to_owned())?
                .to_lowercase();
            if path.directories_len != 0
                && (path.directories.is_null()
                    || path.directories_len
                        > isize::MAX as usize / std::mem::size_of::<ByteSlice>())
            {
                return Err("invalid archive directory settings passed across the C ABI".to_owned());
            }
            let directories = if path.directories_len == 0 {
                Vec::new()
            } else {
                unsafe { slice::from_raw_parts(path.directories, path.directories_len) }
                    .iter()
                    .map(|directory| {
                        std::str::from_utf8(unsafe { read_bytes(*directory)? })
                            .map(str::to_lowercase)
                            .map_err(|_| "archive directories must be UTF-8".to_owned())
                    })
                    .collect::<Result<Vec<_>, _>>()?
            };
            Ok(AllowedPath {
                extension,
                directories,
                tes4_type_bits: path.tes4_type_bits,
            })
        })
        .collect()
}

fn pack_settings_from_ffi(value: &FfiPackSettings) -> Result<PackSettings, String> {
    let input_dir = unsafe { path_from_ffi(value.input_dir)? };
    let file_filter = value.allow_file.map(|callback| {
        let root = input_dir.clone();
        let context = value.allow_context as usize;
        Box::new(move |relative_path: &Path| {
            let file = root.join(relative_path);
            call_allow_file_callback(callback, context as *mut c_void, &root, &file)
        }) as PackFileFilter
    });
    Ok(PackSettings {
        input_dir,
        version: value.version.into(),
        max_size: value.max_size,
        has_texture_archive: value.has_texture_version != 0,
        compress: value.compress != 0,
        standard_files: unsafe {
            copy_allowed_paths(value.standard_files, value.standard_files_len)?
        },
        texture_files: unsafe { copy_allowed_paths(value.texture_files, value.texture_files_len)? },
        incompressible_files: unsafe {
            copy_allowed_paths(value.incompressible_files, value.incompressible_files_len)?
        },
        file_filter,
    })
}

fn call_allow_file_callback(
    callback: AllowFileCallback,
    context: *mut c_void,
    root: &Path,
    file: &Path,
) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let root_bytes = root.as_os_str().as_bytes();
        let file_bytes = file.as_os_str().as_bytes();
        unsafe {
            callback(
                context,
                NativePath {
                    data: root_bytes.as_ptr(),
                    len: root_bytes.len(),
                },
                NativePath {
                    data: file_bytes.as_ptr(),
                    len: file_bytes.len(),
                },
            ) != 0
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let root_wide = root.as_os_str().encode_wide().collect::<Vec<_>>();
        let file_wide = file.as_os_str().encode_wide().collect::<Vec<_>>();
        unsafe {
            callback(
                context,
                NativePath {
                    data: root_wide.as_ptr(),
                    len: root_wide.len(),
                },
                NativePath {
                    data: file_wide.as_ptr(),
                    len: file_wide.len(),
                },
            ) != 0
        }
    }
}

#[cfg(unix)]
fn path_to_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(windows)]
fn path_to_bytes(path: &Path) -> Vec<u8> {
    path.to_string_lossy().into_owned().into_bytes()
}

fn preview_paths_bytes(paths: &[PathBuf]) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    for path in paths {
        encode_path_record(&mut output, 2, &[], &path_to_bytes(path))?;
    }
    Ok(output)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_bsa_pack_create(
    settings: *const FfiPackSettings,
) -> *mut BsaPackerHandle {
    if settings.is_null() {
        return ptr::null_mut();
    }
    catch_unwind(AssertUnwindSafe(|| {
        let settings = pack_settings_from_ffi(unsafe { &*settings }).ok()?;
        let packer = Packer::new(settings).ok()?;
        Some(Box::into_raw(Box::new(BsaPackerHandle { packer })))
    }))
    .ok()
    .flatten()
    .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_bsa_pack_next(packer: *mut BsaPackerHandle) -> PackNextResult {
    if packer.is_null() {
        return PackNextResult::empty(PackNextStatus::Error);
    }
    let result = catch_unwind(AssertUnwindSafe(|| unsafe { &mut *packer }.packer.next()));
    match result {
        Ok(Some(Ok(archive))) => {
            let Ok(file_paths) = archive_paths_bytes(&archive) else {
                return PackNextResult::empty(PackNextStatus::Error);
            };
            let Some(file_size) = archive.file_size() else {
                return PackNextResult::empty(PackNextStatus::Error);
            };
            PackNextResult {
                status: PackNextStatus::Archive,
                version: archive.version().into(),
                archive_type: archive.archive_type().into(),
                archive: Box::into_raw(Box::new(BsaArchiveHandle { archive })),
                file_size,
                file_paths: into_buffer(file_paths),
            }
        }
        Ok(Some(Err(_))) | Err(_) => PackNextResult::empty(PackNextStatus::Error),
        Ok(None) => PackNextResult::empty(PackNextStatus::End),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_bsa_pack_free(packer: *mut BsaPackerHandle) {
    if !packer.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(packer) })));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_bsa_pack_preview(
    settings: *const FfiPackSettings,
    output: *mut PackPreviewOutput,
) -> u8 {
    if settings.is_null() || output.is_null() {
        return 0;
    }
    unsafe { *output = PackPreviewOutput::default() };
    let result = catch_unwind(AssertUnwindSafe(|| {
        let settings = pack_settings_from_ffi(unsafe { &*settings })?;
        let preview = preview(&settings).map_err(|error| error.to_string())?;
        Ok::<_, String>((
            preview_paths_bytes(&preview.standard_files)?,
            preview_paths_bytes(&preview.texture_files)?,
        ))
    }));
    match result {
        Ok(Ok((standard_files, texture_files))) => {
            unsafe {
                *output = PackPreviewOutput {
                    standard_files: into_buffer(standard_files),
                    texture_files: into_buffer(texture_files),
                };
            }
            1
        }
        _ => 0,
    }
}
