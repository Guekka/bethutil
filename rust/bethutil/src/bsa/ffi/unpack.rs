use std::panic::{AssertUnwindSafe, catch_unwind};

use super::super::{UnpackError, UnpackSettings, unpack};
use super::{NativePath, path_from_ffi};

#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnpackErrorCode {
    None = 0,
    FailedToReadArchive = 1,
    FailedToWriteFile = 2,
    FailedToRemoveArchive = 3,
    Panic = 4,
}

#[repr(C)]
pub struct UnpackOptions {
    pub archive_path: NativePath,
    pub extract_to_dir: NativePath,
    pub has_extract_dir: u8,
    pub remove_archive: u8,
    pub overwrite_existing: u8,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bethutil_bsa_unpack(options: *const UnpackOptions) -> UnpackErrorCode {
    if options.is_null() {
        return UnpackErrorCode::FailedToReadArchive;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        let options = unsafe { &*options };
        let archive_path = unsafe { path_from_ffi(options.archive_path) }
            .map_err(|_| UnpackErrorCode::FailedToReadArchive)?;
        let extract_to_dir = if options.has_extract_dir != 0 {
            Some(
                unsafe { path_from_ffi(options.extract_to_dir) }
                    .map_err(|_| UnpackErrorCode::FailedToWriteFile)?,
            )
        } else {
            None
        };
        Ok::<_, UnpackErrorCode>(unpack(UnpackSettings {
            archive_path,
            extract_to_dir,
            remove_archive: options.remove_archive != 0,
            overwrite_existing: options.overwrite_existing != 0,
        }))
    }));
    match result {
        Ok(Ok(Ok(()))) => UnpackErrorCode::None,
        Ok(Ok(Err(UnpackError::ReadArchive { .. }))) => UnpackErrorCode::FailedToReadArchive,
        Ok(Ok(Err(UnpackError::UnsafePath(_) | UnpackError::WriteFile { .. }))) => {
            UnpackErrorCode::FailedToWriteFile
        }
        Ok(Ok(Err(UnpackError::RemoveArchive { .. }))) => UnpackErrorCode::FailedToRemoveArchive,
        Ok(Err(error)) => error,
        Err(_) => UnpackErrorCode::Panic,
    }
}
