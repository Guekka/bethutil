//! C ABI adapter for the public Rust BSA API.

mod archive;
mod pack;
mod unpack;

use std::{
    ffi::{OsString, c_void},
    path::PathBuf,
    ptr, slice,
};

use super::{Archive, ArchiveType, ArchiveVersion, Packer};

#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FfiArchiveVersion {
    Tes3 = 0,
    Tes4 = 1,
    Fo3 = 2,
    Tes5 = 3,
    Sse = 4,
    Fo4 = 5,
    Starfield = 6,
}

impl From<FfiArchiveVersion> for ArchiveVersion {
    fn from(value: FfiArchiveVersion) -> Self {
        match value {
            FfiArchiveVersion::Tes3 => Self::Tes3,
            FfiArchiveVersion::Tes4 => Self::Tes4,
            FfiArchiveVersion::Fo3 => Self::Fo3,
            FfiArchiveVersion::Tes5 => Self::Tes5,
            FfiArchiveVersion::Sse => Self::Sse,
            FfiArchiveVersion::Fo4 => Self::Fo4,
            FfiArchiveVersion::Starfield => Self::Starfield,
        }
    }
}

impl From<ArchiveVersion> for FfiArchiveVersion {
    fn from(value: ArchiveVersion) -> Self {
        match value {
            ArchiveVersion::Tes3 => Self::Tes3,
            ArchiveVersion::Tes4 => Self::Tes4,
            ArchiveVersion::Fo3 => Self::Fo3,
            ArchiveVersion::Tes5 => Self::Tes5,
            ArchiveVersion::Sse => Self::Sse,
            ArchiveVersion::Fo4 => Self::Fo4,
            ArchiveVersion::Starfield => Self::Starfield,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FfiArchiveType {
    Textures = 0,
    Standard = 1,
}

impl From<FfiArchiveType> for ArchiveType {
    fn from(value: FfiArchiveType) -> Self {
        match value {
            FfiArchiveType::Textures => Self::Textures,
            FfiArchiveType::Standard => Self::Standard,
        }
    }
}

impl From<ArchiveType> for FfiArchiveType {
    fn from(value: ArchiveType) -> Self {
        match value {
            ArchiveType::Textures => Self::Textures,
            ArchiveType::Standard => Self::Standard,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FfiArchiveError {
    None = 0,
    UnknownFormat = 1,
    FailedToRead = 2,
    Unsupported = 3,
    Panic = 4,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FfiArchiveTransformError {
    None = 0,
    FailedToWrite = 1,
    FailedToRead = 2,
    Callback = 3,
    Cancelled = 4,
    Panic = 5,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[allow(dead_code)] // Constructed by the synchronous C++ transform callback.
pub enum FfiTransformFileStatus {
    Failed = 0,
    Unchanged = 1,
    Replaced = 2,
    Cancelled = 3,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ByteSlice {
    pub data: *const u8,
    pub len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Buffer {
    pub data: *mut u8,
    pub len: usize,
}

impl Default for Buffer {
    fn default() -> Self {
        Self {
            data: ptr::null_mut(),
            len: 0,
        }
    }
}

#[cfg(unix)]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NativePath {
    pub data: *const u8,
    pub len: usize,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NativePath {
    pub data: *const u16,
    pub len: usize,
}

pub struct BsaArchiveHandle {
    archive: Archive,
}

pub struct BsaPackerHandle {
    packer: Packer,
}

#[repr(C)]
pub struct ArchiveOpenResult {
    pub archive: *mut BsaArchiveHandle,
    pub version: FfiArchiveVersion,
    pub archive_type: FfiArchiveType,
    pub file_size: u64,
    pub file_paths: Buffer,
    pub error: FfiArchiveError,
}

impl Default for ArchiveOpenResult {
    fn default() -> Self {
        Self {
            archive: ptr::null_mut(),
            version: FfiArchiveVersion::Tes3,
            archive_type: FfiArchiveType::Standard,
            file_size: 0,
            file_paths: Buffer::default(),
            error: FfiArchiveError::None,
        }
    }
}

#[repr(C)]
pub struct FileContentAccess {
    pub context: *mut c_void,
    pub read: unsafe extern "C" fn(*mut c_void, *mut Buffer) -> u8,
    pub replace: unsafe extern "C" fn(*mut c_void, ByteSlice) -> u8,
}

pub type TransformFileCallback = unsafe extern "C" fn(
    *mut c_void,
    u8,
    ByteSlice,
    ByteSlice,
    FileContentAccess,
) -> FfiTransformFileStatus;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ArchiveTransformResult {
    pub error: FfiArchiveTransformError,
    pub files_changed: u8,
    pub file_size: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FfiAllowedPath {
    pub extension: ByteSlice,
    pub directories: *const ByteSlice,
    pub directories_len: usize,
    pub tes4_type_bits: u16,
}

pub type AllowFileCallback = unsafe extern "C" fn(*mut c_void, NativePath, NativePath) -> u8;

#[repr(C)]
pub struct FfiPackSettings {
    pub input_dir: NativePath,
    pub version: FfiArchiveVersion,
    pub max_size: u64,
    pub has_texture_version: u8,
    pub compress: u8,
    pub standard_files: *const FfiAllowedPath,
    pub standard_files_len: usize,
    pub texture_files: *const FfiAllowedPath,
    pub texture_files_len: usize,
    pub incompressible_files: *const FfiAllowedPath,
    pub incompressible_files_len: usize,
    pub allow_file: Option<AllowFileCallback>,
    pub allow_context: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackNextStatus {
    End = 0,
    Archive = 1,
    Error = 2,
}

#[repr(C)]
pub struct PackNextResult {
    pub status: PackNextStatus,
    pub archive: *mut BsaArchiveHandle,
    pub version: FfiArchiveVersion,
    pub archive_type: FfiArchiveType,
    pub file_size: u64,
    pub file_paths: Buffer,
}

impl PackNextResult {
    fn empty(status: PackNextStatus) -> Self {
        Self {
            status,
            archive: ptr::null_mut(),
            version: FfiArchiveVersion::Tes3,
            archive_type: FfiArchiveType::Standard,
            file_size: 0,
            file_paths: Buffer::default(),
        }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct PackPreviewOutput {
    pub standard_files: Buffer,
    pub texture_files: Buffer,
}

pub(super) fn into_buffer(bytes: Vec<u8>) -> Buffer {
    let boxed = bytes.into_boxed_slice();
    let len = boxed.len();
    Buffer {
        data: Box::into_raw(boxed).cast::<u8>(),
        len,
    }
}

pub(super) unsafe fn read_bytes<'a>(value: ByteSlice) -> Result<&'a [u8], String> {
    if value.len == 0 {
        return Ok(&[]);
    }
    if value.data.is_null() || value.len > isize::MAX as usize {
        return Err("invalid byte slice passed across the C ABI".to_owned());
    }
    Ok(unsafe { slice::from_raw_parts(value.data, value.len) })
}

#[cfg(unix)]
pub(super) unsafe fn path_from_ffi(value: NativePath) -> Result<PathBuf, String> {
    use std::os::unix::ffi::OsStringExt;

    if value.len > isize::MAX as usize || (value.len != 0 && value.data.is_null()) {
        return Err("invalid Unix path passed across the C ABI".to_owned());
    }
    let bytes = if value.len == 0 {
        Vec::new()
    } else {
        unsafe { slice::from_raw_parts(value.data, value.len) }.to_vec()
    };
    Ok(PathBuf::from(OsString::from_vec(bytes)))
}

#[cfg(windows)]
pub(super) unsafe fn path_from_ffi(value: NativePath) -> Result<PathBuf, String> {
    use std::os::windows::ffi::OsStringExt;

    if value.len > isize::MAX as usize || (value.len != 0 && value.data.is_null()) {
        return Err("invalid Windows path passed across the C ABI".to_owned());
    }
    let wide = if value.len == 0 {
        Vec::new()
    } else {
        unsafe { slice::from_raw_parts(value.data, value.len) }.to_vec()
    };
    Ok(PathBuf::from(OsString::from_wide(&wide)))
}

pub(super) fn encode_path_record(
    output: &mut Vec<u8>,
    style: u8,
    parent: &[u8],
    name: &[u8],
) -> Result<(), String> {
    output.push(style);
    for component in [parent, name] {
        let length = u32::try_from(component.len())
            .map_err(|_| "archive path component exceeds the FFI limit".to_owned())?;
        output.extend_from_slice(&length.to_le_bytes());
        output.extend_from_slice(component);
    }
    Ok(())
}
