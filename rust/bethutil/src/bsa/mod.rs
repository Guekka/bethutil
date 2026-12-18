//! Rust-owned readers, writers, and policy for Bethesda BSA and BA2 archives.
//!
//! Archive paths are exposed as bytes so names that are not valid UTF-8 are
//! preserved. File contents are decoded lazily through [`ArchiveFile::contents`].
//!
//! ```no_run
//! use bethutil::bsa::{Archive, ArchiveFile, ArchiveType, ArchiveVersion};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let mut archive = Archive::new(ArchiveVersion::Sse, ArchiveType::Standard);
//! let file = ArchiveFile::from_contents(
//!     ArchiveVersion::Sse,
//!     ArchiveType::Standard,
//!     b"model data",
//! )?;
//! archive.insert("meshes/model.nif", file)?;
//! archive.write_to_path("example.bsa")?;
//! # Ok(())
//! # }
//! ```

mod archive;
mod ffi;
mod file;
mod pack;
mod unpack;

pub use archive::{
    Archive, ArchiveEntry, ArchiveError, ArchiveType, ArchiveVersion, TransformError,
    TransformSummary,
};
pub use file::ArchiveFile;
pub use pack::{
    AllowedPath, PackError, PackFileFilter, PackPreview, PackSettings, Packer, preview,
};
pub use unpack::{UnpackError, UnpackSettings, unpack};

#[cfg(test)]
mod tests;
