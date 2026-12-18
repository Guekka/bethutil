use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
};

use super::super::archive::split_tes4_path;
use super::super::{Archive, ArchiveError, ArchiveFile, ArchiveVersion, TransformError};
use super::{
    ArchiveOpenResult, ArchiveTransformResult, BsaArchiveHandle, Buffer, ByteSlice,
    FfiArchiveError, FfiArchiveTransformError, FfiArchiveType, FfiArchiveVersion,
    FfiTransformFileStatus, FileContentAccess, NativePath, TransformFileCallback,
    encode_path_record, into_buffer, path_from_ffi, read_bytes,
};
use std::ptr;

pub(super) fn archive_paths_bytes(archive: &Archive) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    for entry in archive.entries() {
        let (style, parent, name) = ffi_path_components(archive.version(), entry.path());
        encode_path_record(&mut output, style, parent, name)?;
    }
    Ok(output)
}

fn ffi_path_components(version: ArchiveVersion, path: &[u8]) -> (u8, &[u8], &[u8]) {
    match version {
        ArchiveVersion::Tes4 | ArchiveVersion::Fo3 | ArchiveVersion::Tes5 | ArchiveVersion::Sse => {
            let (parent, name) = split_tes4_path(path);
            (1, parent, name)
        }
        ArchiveVersion::Tes3 | ArchiveVersion::Fo4 | ArchiveVersion::Starfield => (0, &[], path),
    }
}

fn archive_error(error: &ArchiveError) -> FfiArchiveError {
    match error {
        ArchiveError::UnknownFormat => FfiArchiveError::UnknownFormat,
        ArchiveError::Unsupported => FfiArchiveError::Unsupported,
        _ => FfiArchiveError::FailedToRead,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_bsa_archive_open(path: NativePath) -> ArchiveOpenResult {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let path = unsafe { path_from_ffi(path) }.map_err(|_| FfiArchiveError::FailedToRead)?;
        let archive = Archive::open(path).map_err(|error| archive_error(&error))?;
        let file_size = archive.file_size().ok_or(FfiArchiveError::FailedToRead)?;
        let file_paths =
            archive_paths_bytes(&archive).map_err(|_| FfiArchiveError::FailedToRead)?;
        Ok::<_, FfiArchiveError>((archive, file_size, file_paths))
    }));
    match result {
        Ok(Ok((archive, file_size, file_paths))) => ArchiveOpenResult {
            version: archive.version().into(),
            archive_type: archive.archive_type().into(),
            archive: Box::into_raw(Box::new(BsaArchiveHandle { archive })),
            file_size,
            file_paths: into_buffer(file_paths),
            error: FfiArchiveError::None,
        },
        Ok(Err(error)) => ArchiveOpenResult {
            error,
            ..ArchiveOpenResult::default()
        },
        Err(_) => ArchiveOpenResult {
            error: FfiArchiveError::Panic,
            ..ArchiveOpenResult::default()
        },
    }
}

unsafe extern "C" fn read_file_content(context: *mut c_void, output: *mut Buffer) -> u8 {
    if context.is_null() || output.is_null() {
        return 0;
    }
    unsafe { *output = Buffer::default() };
    let result = catch_unwind(AssertUnwindSafe(|| unsafe {
        (&*context.cast::<ArchiveFile>()).contents()
    }));
    match result {
        Ok(Ok(bytes)) => {
            unsafe { *output = into_buffer(bytes) };
            1
        }
        _ => 0,
    }
}

unsafe extern "C" fn replace_file_content(context: *mut c_void, bytes: ByteSlice) -> u8 {
    if context.is_null() {
        return 0;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        let bytes = unsafe { read_bytes(bytes)? };
        unsafe { &mut *context.cast::<ArchiveFile>() }
            .replace_contents(bytes)
            .map_err(|error| error.to_string())
    }));
    u8::from(matches!(result, Ok(Ok(()))))
}

fn transform_error(error: &TransformError<FfiTransformFileStatus>) -> FfiArchiveTransformError {
    match error {
        TransformError::Archive(ArchiveError::Write(_) | ArchiveError::Compression(_)) => {
            FfiArchiveTransformError::FailedToWrite
        }
        TransformError::Archive(_) => FfiArchiveTransformError::FailedToRead,
        TransformError::Callback(FfiTransformFileStatus::Cancelled) => {
            FfiArchiveTransformError::Cancelled
        }
        TransformError::Callback(_) => FfiArchiveTransformError::Callback,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_bsa_archive_transform(
    handle: *mut BsaArchiveHandle,
    target_version: FfiArchiveVersion,
    transform_file: Option<TransformFileCallback>,
    context: *mut c_void,
) -> ArchiveTransformResult {
    if handle.is_null() {
        return ArchiveTransformResult {
            error: FfiArchiveTransformError::FailedToRead,
            files_changed: 0,
            file_size: 0,
        };
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        let archive = &mut unsafe { &mut *handle }.archive;
        let source_version = archive.version();
        archive.transform_files(target_version.into(), |entry| {
            let Some(callback) = transform_file else {
                return Ok(false);
            };
            let (style, parent, name) = ffi_path_components(source_version, &entry.path);
            let access = FileContentAccess {
                context: std::ptr::from_mut(&mut entry.file).cast::<c_void>(),
                read: read_file_content,
                replace: replace_file_content,
            };
            let status = unsafe {
                callback(
                    context,
                    style,
                    ByteSlice {
                        data: parent.as_ptr(),
                        len: parent.len(),
                    },
                    ByteSlice {
                        data: name.as_ptr(),
                        len: name.len(),
                    },
                    access,
                )
            };
            match status {
                FfiTransformFileStatus::Unchanged => Ok(false),
                FfiTransformFileStatus::Replaced => Ok(true),
                FfiTransformFileStatus::Failed | FfiTransformFileStatus::Cancelled => Err(status),
            }
        })
    }));
    match result {
        Ok(Ok(summary)) => ArchiveTransformResult {
            error: FfiArchiveTransformError::None,
            files_changed: u8::from(summary.files_changed),
            file_size: summary.file_size,
        },
        Ok(Err(error)) => ArchiveTransformResult {
            error: transform_error(&error),
            files_changed: 0,
            file_size: 0,
        },
        Err(_) => ArchiveTransformResult {
            error: FfiArchiveTransformError::Panic,
            files_changed: 0,
            file_size: 0,
        },
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_bsa_archive_write_path(
    handle: *mut BsaArchiveHandle,
    archive_type: FfiArchiveType,
    path: NativePath,
) -> u8 {
    if handle.is_null() {
        return 0;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut handle = unsafe { Box::from_raw(handle) };
        handle.archive.kind = archive_type.into();
        for entry in &mut handle.archive.entries {
            entry.file.kind = archive_type.into();
        }
        let path = unsafe { path_from_ffi(path) }.map_err(ArchiveError::Write)?;
        handle.archive.write_to_path(path)
    }));
    u8::from(matches!(result, Ok(Ok(()))))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_bsa_archive_free(handle: *mut BsaArchiveHandle) {
    if !handle.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(handle) })));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_bsa_buffer_free(buffer: Buffer) {
    if !buffer.data.is_null() {
        let slice = ptr::slice_from_raw_parts_mut(buffer.data, buffer.len);
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(slice) })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tes4_paths_are_split_only_for_the_legacy_abi() {
        assert_eq!(
            ffi_path_components(ArchiveVersion::Sse, b"meshes/actors/model.nif"),
            (1, b"meshes/actors".as_slice(), b"model.nif".as_slice())
        );
        assert_eq!(
            ffi_path_components(ArchiveVersion::Fo4, b"meshes/model.nif"),
            (0, b"".as_slice(), b"meshes/model.nif".as_slice())
        );
    }
}
