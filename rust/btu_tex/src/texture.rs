use std::{
    collections::TryReserveError,
    error::Error,
    io::{Cursor, Write},
    path::{Path, PathBuf},
};

use fast_image_resize::{
    images::{Image, ImageRef},
    FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer,
};
#[cfg(test)]
use image_dds::ddsfile::{NewD3dParams, NewDxgiParams};
use image_dds::{
    ddsfile::{
        AlphaMode, Caps2, D3D10ResourceDimension, D3DFormat, DataFormat, Dds, FourCC, Header,
        Header10, HeaderFlags, PixelFormat, PixelFormatFlags,
    },
    ImageFormat, Surface,
};
use rayon::prelude::*;

use crate::{
    format::{
        dxgi_format_from_raw, dxgi_format_to_raw, format_from_image_format, image_format,
        processing_format, Format,
    },
    formats::{format_has_alpha, format_is_compressed},
};

/// A texture I/O or processing failure.
#[derive(Debug, thiserror::Error)]
pub enum TextureError {
    /// Texture metadata or pixel data is inconsistent.
    #[error("invalid texture data: {reason}")]
    InvalidData { reason: &'static str },
    /// A dimension or byte-size calculation exceeded the supported limits.
    #[error("texture dimensions or data size exceed supported limits")]
    SizeOverflow,
    /// A fallible texture allocation could not reserve enough memory.
    #[error("could not allocate memory to {operation}")]
    AllocationFailed {
        operation: &'static str,
        #[source]
        source: TryReserveError,
    },
    /// Reading, loading, saving, or writing a texture file failed.
    #[error("could not {operation} texture '{}': {source}", .path.display())]
    FileOperation {
        operation: &'static str,
        path: PathBuf,
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },
    /// A texture operation failed; the underlying cause remains available to diagnostics.
    #[error("could not {operation}: {source}")]
    Processing {
        operation: String,
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },
    /// The requested operation does not support this texture format.
    #[error("cannot {operation} texture format {format:?} (DXGI format {raw_format})")]
    UnsupportedFormat {
        format: Format,
        raw_format: i32,
        operation: &'static str,
    },
    /// A conversion would discard transparent or translucent pixels.
    #[error("cannot convert texture to {target:?}: doing so would lose transparency")]
    AlphaWouldBeDiscarded { target: Format },
}

pub type Result<T> = std::result::Result<T, TextureError>;

impl TextureError {
    pub(crate) fn file_operation<E>(
        operation: &'static str,
        path: impl AsRef<Path>,
        source: E,
    ) -> Self
    where
        E: Error + Send + Sync + 'static,
    {
        Self::FileOperation {
            operation,
            path: path.as_ref().to_path_buf(),
            source: Box::new(source),
        }
    }

    pub(crate) fn processing<E>(operation: impl Into<String>, source: E) -> Self
    where
        E: Error + Send + Sync + 'static,
    {
        Self::Processing {
            operation: operation.into(),
            source: Box::new(source),
        }
    }

    pub(crate) fn unsupported_format(
        format: Format,
        raw_format: i32,
        operation: &'static str,
    ) -> Self {
        Self::UnsupportedFormat {
            format,
            raw_format,
            operation,
        }
    }

    pub(crate) fn invalid_data(reason: &'static str) -> Self {
        Self::InvalidData { reason }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureInfo {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub array_size: u32,
    pub mip_levels: u32,
    pub format: Format,
    pub alpha_mode: AlphaMode,
    pub is_cubemap: bool,
}

impl Default for TextureInfo {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            depth: 0,
            array_size: 0,
            mip_levels: 0,
            format: Format::Unknown,
            alpha_mode: AlphaMode::Unknown,
            is_cubemap: false,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub layers: u32,
    pub mip_levels: u32,
    pub format: Format,
    pub raw_format: i32,
    pub alpha_mode: AlphaMode,
    pub is_cubemap: bool,
    pub data: Vec<u8>,
    resource_dimension: D3D10ResourceDimension,
    opaque_dds_header: Option<Vec<u8>>,
}

impl Texture {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let bytes = std::fs::read(path)
            .map_err(|source| TextureError::file_operation("read", path, source))?;
        Self::from_bytes(&bytes)
            .map_err(|source| TextureError::file_operation("load", path, source))
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if let Some(header) = &self.opaque_dds_header {
            let mut file = std::fs::File::create(path)
                .map_err(|source| TextureError::file_operation("write", path, source))?;
            file.write_all(header)
                .and_then(|()| file.write_all(&self.data))
                .map_err(|source| TextureError::file_operation("write", path, source))?;
            return Ok(());
        }

        let header = self
            .dds_header_bytes(0)
            .map_err(|source| TextureError::file_operation("save", path, source))?;
        let mut file = std::fs::File::create(path)
            .map_err(|source| TextureError::file_operation("write", path, source))?;
        file.write_all(&header)
            .and_then(|()| file.write_all(&self.data))
            .map_err(|source| TextureError::file_operation("write", path, source))
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.starts_with(b"DDS ") {
            let dds = Dds::read(&mut Cursor::new(bytes))
                .map_err(|source| TextureError::processing("parse DDS", source))?;
            return Self::from_dds(dds, bytes);
        }

        let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Tga)
            .map_err(|source| TextureError::processing("decode TGA", source))?
            .to_rgba8();
        Ok(Self {
            width: image.width(),
            height: image.height(),
            depth: 1,
            layers: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            raw_format: dxgi_format_to_raw(Format::R8G8B8A8_UNorm),
            alpha_mode: AlphaMode::Unknown,
            is_cubemap: false,
            data: image.into_raw(),
            resource_dimension: D3D10ResourceDimension::Texture2D,
            opaque_dds_header: None,
        })
    }

    fn from_dds(mut dds: Dds, bytes: &[u8]) -> Result<Self> {
        let surface = Surface::from_dds(&dds);
        let alpha_mode = dds
            .header10
            .as_ref()
            .map(|header| header.alpha_mode)
            .unwrap_or(AlphaMode::Unknown);
        let is_cubemap = dds.header.caps2.contains(Caps2::CUBEMAP)
            || dds.header10.as_ref().is_some_and(|header| {
                header
                    .misc_flag
                    .contains(image_dds::ddsfile::MiscFlag::TEXTURECUBE)
            });
        let legacy_format = dds.get_d3d_format();
        let legacy_luminance = legacy_luminance_as_dxgi(&dds);
        let mut raw_format = legacy_format
            .and_then(legacy_format_as_dxgi)
            .or_else(|| dds.get_dxgi_format())
            .or(legacy_luminance);
        let header_len: usize = if dds.header10.is_some() { 148 } else { 128 };
        let raw_header = bytes.get(..header_len).ok_or_else(|| {
            TextureError::invalid_data("DDS header is shorter than its declared format")
        })?;
        let mut opaque_dds_header = None;
        let mut decoded_data = None;

        let (width, height, depth, layers, mip_levels, format) = match surface {
            Ok(surface) => {
                let format = if surface.image_format == ImageFormat::Bgr8Unorm {
                    // DirectXTex expands legacy 24-bit RGB DDS data when it
                    // loads it. Normalize it the same way so it can continue
                    // through the ordinary RGBA and BCn processing paths.
                    decoded_data = Some(
                        surface
                            .decode_rgba8()
                            .map_err(|source| {
                                TextureError::processing("decode DDS pixels", source)
                            })?
                            .data,
                    );
                    Format::R8G8B8A8_UNorm
                } else {
                    raw_format
                        .and_then(processing_format)
                        .or_else(|| format_from_image_format(surface.image_format))
                        .unwrap_or(Format::Unknown)
                };
                if format == Format::Unknown {
                    opaque_dds_header = Some(raw_header.to_vec());
                }
                raw_format.get_or_insert(format);
                (
                    surface.width,
                    surface.height,
                    surface.depth,
                    surface.layers,
                    surface.mipmaps,
                    format,
                )
            }
            Err(source) => {
                // image_dds intentionally maps only formats it can decode.
                // Keep recognized legacy luminance surfaces processable from
                // their raw channel data; preserve other unsupported DXGI
                // inputs as opaque data so they can be copied unchanged.
                let format = raw_format
                    .and_then(processing_format)
                    .unwrap_or(Format::Unknown);
                if format != Format::Unknown && legacy_luminance.is_none() {
                    return Err(TextureError::processing("decode DDS pixels", source));
                }
                // Unsupported formats are retained as opaque DDS data. They
                // can be copied without claiming they can be decoded or
                // transformed.
                opaque_dds_header = Some(raw_header.to_vec());
                let layers = if is_cubemap {
                    dds.get_num_array_layers().max(1).saturating_mul(6)
                } else {
                    dds.get_num_array_layers().max(1)
                };
                (
                    dds.get_width(),
                    dds.get_height(),
                    dds.get_depth(),
                    layers,
                    dds.get_num_mipmap_levels(),
                    format,
                )
            }
        };
        let raw_format = raw_format
            .map(dxgi_format_to_raw)
            .unwrap_or_else(|| dxgi_format_to_raw(format));
        let data = decoded_data.unwrap_or_else(|| std::mem::take(&mut dds.data));
        let resource_dimension = dds
            .header10
            .as_ref()
            .map(|header| header.resource_dimension)
            .unwrap_or_else(|| {
                if depth > 1 {
                    D3D10ResourceDimension::Texture3D
                } else {
                    D3D10ResourceDimension::Texture2D
                }
            });

        Ok(Self {
            width,
            height,
            depth,
            layers,
            mip_levels,
            format,
            raw_format,
            alpha_mode,
            is_cubemap,
            data,
            resource_dimension,
            opaque_dds_header,
        })
    }

    pub fn create(info: TextureInfo) -> Result<Self> {
        if info.width == 0 || info.height == 0 || info.depth == 0 || info.array_size == 0 {
            return Err(TextureError::invalid_data(
                "texture dimensions and array size must be non-zero",
            ));
        }
        let raw_format = dxgi_format_to_raw(info.format);
        let format = processing_format(info.format)
            .ok_or_else(|| TextureError::unsupported_format(info.format, raw_format, "create"))?;
        let image_format = image_format(format)
            .ok_or_else(|| TextureError::unsupported_format(format, raw_format, "create"))?;
        let layers = info
            .array_size
            .checked_mul(if info.is_cubemap { 6 } else { 1 })
            .ok_or(TextureError::SizeOverflow)?;
        let mip_levels = info.mip_levels.max(1);
        let mut data_size = 0usize;
        for _layer in 0..layers {
            for mip in 0..mip_levels {
                let mip_size = image_data_size(
                    image_format,
                    mip_dimension(info.width, mip),
                    mip_dimension(info.height, mip),
                    mip_dimension(info.depth, mip),
                )
                .ok_or(TextureError::SizeOverflow)?;
                data_size = data_size
                    .checked_add(mip_size)
                    .ok_or(TextureError::SizeOverflow)?;
            }
        }
        let mut data = Vec::new();
        data.try_reserve_exact(data_size)
            .map_err(|source| TextureError::AllocationFailed {
                operation: "create texture",
                source,
            })?;
        data.resize(data_size, 0);

        Ok(Self {
            width: info.width,
            height: info.height,
            depth: info.depth,
            layers,
            mip_levels,
            format,
            raw_format: dxgi_format_to_raw(info.format),
            alpha_mode: info.alpha_mode,
            is_cubemap: info.is_cubemap,
            data,
            resource_dimension: if info.depth > 1 {
                D3D10ResourceDimension::Texture3D
            } else {
                D3D10ResourceDimension::Texture2D
            },
            opaque_dds_header: None,
        })
    }

    pub fn info(&self) -> TextureInfo {
        TextureInfo {
            width: self.width,
            height: self.height,
            depth: self.depth,
            array_size: if self.is_cubemap {
                (self.layers / 6).max(1)
            } else {
                self.layers
            },
            mip_levels: self.mip_levels,
            format: dxgi_format_from_raw(self.raw_format).unwrap_or(Format::Unknown),
            alpha_mode: self.alpha_mode,
            is_cubemap: self.is_cubemap,
        }
    }

    fn set_format(&mut self, format: Format) {
        self.format = format;
        self.raw_format = dxgi_format_to_raw(format);
        self.opaque_dds_header = None;
    }

    fn as_surface(&self) -> Result<Surface<&[u8]>> {
        Ok(Surface {
            width: self.width,
            height: self.height,
            depth: self.depth,
            layers: self.layers,
            mipmaps: self.mip_levels,
            image_format: image_format(self.format)
                .ok_or_else(|| self.unsupported_format_error("decode"))?,
            data: &self.data,
        })
    }

    pub(crate) fn unsupported_format_error(&self, operation: &'static str) -> TextureError {
        let format = dxgi_format_from_raw(self.raw_format).unwrap_or(self.format);
        TextureError::unsupported_format(format, self.raw_format, operation)
    }

    fn processing_raw_format(&self, operation: &'static str) -> Result<Format> {
        let raw_format = dxgi_format_from_raw(self.raw_format)
            .ok_or_else(|| self.unsupported_format_error(operation))?;
        if raw_format == Format::Unknown || self.format == Format::Unknown {
            return Err(self.unsupported_format_error(operation));
        }
        Ok(raw_format)
    }

    pub(crate) fn ensure_processing_format(&self, operation: &'static str) -> Result<()> {
        self.processing_raw_format(operation)?;
        if image_format(self.format).is_none() {
            return Err(self.unsupported_format_error(operation));
        }
        Ok(())
    }

    fn rgba8_surface(&self) -> Result<image_dds::SurfaceRgba8<Vec<u8>>> {
        self.as_surface()?
            .decode_rgba8()
            .map_err(|source| TextureError::processing("decode texture pixels", source))
    }

    pub fn mip_data(&self, layer: u32, mip: u32) -> Result<&[u8]> {
        if layer >= self.layers || mip >= self.mip_levels {
            return Err(TextureError::invalid_data(
                "requested layer or mip is outside the texture",
            ));
        }
        let image_format = image_format(self.format)
            .ok_or_else(|| self.unsupported_format_error("read mip data from"))?;
        let mut offset = 0usize;
        for _ in 0..layer {
            for level in 0..self.mip_levels {
                offset = offset
                    .checked_add(
                        image_data_size(
                            image_format,
                            mip_dimension(self.width, level),
                            mip_dimension(self.height, level),
                            mip_dimension(self.depth, level),
                        )
                        .ok_or(TextureError::SizeOverflow)?,
                    )
                    .ok_or(TextureError::SizeOverflow)?;
            }
        }
        for level in 0..mip {
            offset = offset
                .checked_add(
                    image_data_size(
                        image_format,
                        mip_dimension(self.width, level),
                        mip_dimension(self.height, level),
                        mip_dimension(self.depth, level),
                    )
                    .ok_or(TextureError::SizeOverflow)?,
                )
                .ok_or(TextureError::SizeOverflow)?;
        }
        let size = image_data_size(
            image_format,
            mip_dimension(self.width, mip),
            mip_dimension(self.height, mip),
            mip_dimension(self.depth, mip),
        )
        .ok_or(TextureError::SizeOverflow)?;
        self.data
            .get(offset..offset.checked_add(size).ok_or(TextureError::SizeOverflow)?)
            .ok_or_else(|| TextureError::invalid_data("mip data is shorter than its dimensions"))
    }

    pub fn mip_rgba8(&self, layer: u32, mip: u32) -> Result<Vec<u8>> {
        if layer >= self.layers || mip >= self.mip_levels {
            return Err(TextureError::invalid_data(
                "requested layer or mip is outside the texture",
            ));
        }
        Ok(self
            .as_surface()?
            .decode_layers_mipmaps_rgba8(layer..layer + 1, mip..mip + 1)
            .map_err(|source| TextureError::processing("decode texture pixels", source))?
            .data)
    }

    pub fn to_dds(&self) -> Result<Dds> {
        if let Some(header) = &self.opaque_dds_header {
            let size = header
                .len()
                .checked_add(self.data.len())
                .ok_or(TextureError::SizeOverflow)?;
            let mut bytes = Vec::with_capacity(size);
            bytes.extend_from_slice(header);
            bytes.extend_from_slice(&self.data);
            return Dds::read(&mut Cursor::new(bytes))
                .map_err(|source| TextureError::processing("parse DDS", source));
        }

        let mut dds = self.dds_header()?;
        dds.data.clone_from(&self.data);
        Ok(dds)
    }

    fn dds_header(&self) -> Result<Dds> {
        let mipmap_levels = (self.mip_levels > 1).then_some(self.mip_levels);
        let caps2 = self
            .is_cubemap
            .then_some(Caps2::CUBEMAP | Caps2::CUBEMAP_ALLFACES);

        if self.is_cubemap && (self.depth != 1 || self.layers % 6 != 0) {
            return Err(TextureError::invalid_data(
                "cubemaps require 2D faces in complete groups of six",
            ));
        }

        let can_use_legacy_header = dxgi_format_from_raw(self.raw_format) == Some(self.format)
            && self.alpha_mode == AlphaMode::Unknown
            && self.resource_dimension != D3D10ResourceDimension::Texture1D
            && ((!self.is_cubemap && self.layers == 1) || (self.is_cubemap && self.layers == 6));
        let legacy_format = can_use_legacy_header
            .then(|| legacy_dds_format(self.format))
            .flatten();

        let (header, header10) = if let Some(format) = legacy_format {
            let mut header = Header::new_d3d(
                self.height,
                self.width,
                (self.depth > 1).then_some(self.depth),
                format,
                mipmap_levels,
                caps2,
            )
            .map_err(|source| TextureError::processing("create DDS header", source))?;
            set_legacy_pixel_format(&mut header, self.format);
            (header, None)
        } else {
            let format = dxgi_format_from_raw(self.raw_format)
                .ok_or_else(|| self.unsupported_format_error("write DDS for"))?;
            let header = Header::new_dxgi(
                self.height,
                self.width,
                (self.depth > 1).then_some(self.depth),
                format,
                mipmap_levels,
                (self.layers > 1).then_some(self.layers),
                caps2,
            )
            .map_err(|source| TextureError::processing("create DDS header", source))?;
            let array_size = if self.is_cubemap {
                self.layers / 6
            } else {
                self.layers
            };
            let header10 = Header10::new(
                format,
                self.is_cubemap,
                self.resource_dimension,
                array_size,
                self.alpha_mode,
            );
            (header, Some(header10))
        };

        Ok(Dds {
            header,
            header10,
            data: Vec::new(),
        })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        if let Some(header) = &self.opaque_dds_header {
            let size = header
                .len()
                .checked_add(self.data.len())
                .ok_or(TextureError::SizeOverflow)?;
            let mut bytes = Vec::with_capacity(size);
            bytes.extend_from_slice(header);
            bytes.extend_from_slice(&self.data);
            return Ok(bytes);
        }

        let mut bytes = self.dds_header_bytes(self.data.len())?;
        bytes.extend_from_slice(&self.data);
        Ok(bytes)
    }

    fn dds_header_bytes(&self, trailing_data_len: usize) -> Result<Vec<u8>> {
        let dds = self.dds_header()?;
        let header_len: usize = if dds.header10.is_some() { 148 } else { 128 };
        let capacity = header_len
            .checked_add(trailing_data_len)
            .ok_or(TextureError::SizeOverflow)?;
        let mut bytes = Vec::with_capacity(capacity);
        dds.write(&mut bytes)
            .map_err(|source| TextureError::processing("serialize DDS", source))?;
        if bytes.len() < 32 {
            return Err(TextureError::invalid_data(
                "DDS serializer produced a truncated header",
            ));
        }

        // DirectXTex writes an explicit depth and mip count of one for 2D
        // textures and sets DDSD_MIPMAPCOUNT even when the file has one mip.
        // image_dds omits those fields when they are not needed to describe
        // the surface, so restore the DirectXTex header convention here.
        let header_flags =
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()) | HeaderFlags::MIPMAPCOUNT.bits();
        bytes[8..12].copy_from_slice(&header_flags.to_le_bytes());
        bytes[24..28].copy_from_slice(&self.depth.to_le_bytes());
        bytes[28..32].copy_from_slice(&self.mip_levels.to_le_bytes());
        Ok(bytes)
    }

    pub fn alpha_all_opaque(&self) -> Result<bool> {
        self.alpha_all_opaque_mips(self.mip_levels)
    }

    pub(crate) fn alpha_all_opaque_top_mip(&self) -> Result<bool> {
        self.alpha_all_opaque_mips(1)
    }

    fn alpha_all_opaque_mips(&self, mip_levels: u32) -> Result<bool> {
        let raw_format = self.processing_raw_format("inspect alpha in")?;
        if mip_levels == 0 || mip_levels > self.mip_levels {
            return Err(TextureError::invalid_data(
                "alpha inspection mip count is outside the texture's mip range",
            ));
        }
        if !format_has_alpha(raw_format) || self.alpha_mode == AlphaMode::Opaque {
            return Ok(true);
        }
        if raw_format == Format::A8_UNorm {
            for layer in 0..self.layers {
                for mip in 0..mip_levels {
                    if !self.mip_data(layer, mip)?.iter().all(|alpha| *alpha == 255) {
                        return Ok(false);
                    }
                }
            }
            return Ok(true);
        }
        Ok(self
            .as_surface()?
            .decode_layers_mipmaps_rgba8(0..self.layers, 0..mip_levels)
            .map_err(|source| TextureError::processing("inspect texture alpha", source))?
            .data
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 255))
    }

    pub fn decompress(&mut self) -> Result<()> {
        let mip_levels = self.mip_levels;
        self.decompress_top_mips(mip_levels)
    }

    fn decompress_top_mips(&mut self, mip_levels: u32) -> Result<()> {
        let raw_format = self.processing_raw_format("decompress")?;
        if !format_is_compressed(raw_format) {
            return Err(TextureError::invalid_data(
                "cannot decompress a texture that is not block-compressed",
            ));
        }
        if mip_levels == 0 || mip_levels > self.mip_levels {
            return Err(TextureError::invalid_data(
                "decompression mip count is outside the texture's mip range",
            ));
        }
        // Avoid expanding 2D BC4/BC5 blocks to RGBA when only their data channels are needed.
        if self.depth == 1 {
            let target = match self.format {
                Format::BC4_UNorm => Some((Format::R8_UNorm, 1)),
                Format::BC5_UNorm => Some((Format::R8G8_UNorm, 2)),
                _ => None,
            };
            if let Some((target_format, channels)) = target {
                let data = decode_bc45_mips(self, mip_levels, channels)?;
                self.data = data;
                self.set_format(target_format);
                self.mip_levels = mip_levels;
                return Ok(());
            }
        }
        self.decompress_rgba8_mips(mip_levels)
    }

    fn decompress_rgba8_mips(&mut self, mip_levels: u32) -> Result<()> {
        let surface = self
            .as_surface()?
            .decode_layers_mipmaps_rgba8(0..self.layers, 0..mip_levels)
            .map_err(|source| TextureError::processing("decompress texture", source))?;
        match self.format {
            Format::BC4_UNorm => {
                self.data = surface.data.chunks_exact(4).map(|p| p[0]).collect();
                self.set_format(Format::R8_UNorm);
            }
            Format::BC5_UNorm => {
                self.data = surface
                    .data
                    .chunks_exact(4)
                    .flat_map(|p| [p[0], p[1]])
                    .collect();
                self.set_format(Format::R8G8_UNorm);
            }
            _ => {
                self.data = surface.data;
                self.set_format(Format::R8G8B8A8_UNorm);
            }
        }
        self.mip_levels = mip_levels;
        Ok(())
    }

    pub fn make_transparent_alpha(&mut self) -> Result<()> {
        let raw_format = dxgi_format_from_raw(self.raw_format)
            .ok_or_else(|| self.unsupported_format_error("add transparent alpha to"))?;
        if raw_format == Format::Unknown || self.format == Format::Unknown {
            return Err(self.unsupported_format_error("add transparent alpha to"));
        }
        if !format_has_alpha(raw_format) {
            return Err(TextureError::invalid_data(
                "cannot clear alpha in a texture format without an alpha channel",
            ));
        }
        if raw_format == Format::A8_UNorm {
            self.data.fill(0);
            return Ok(());
        }
        let mut surface = self.rgba8_surface()?;
        for pixel in surface.data.chunks_exact_mut(4) {
            pixel[3] = 0;
        }
        self.data = surface.data;
        self.set_format(Format::R8G8B8A8_UNorm);
        Ok(())
    }

    pub fn convert(&mut self, target: Format) -> Result<()> {
        if target == Format::Unknown {
            return Err(TextureError::unsupported_format(
                target,
                dxgi_format_to_raw(target),
                "encode",
            ));
        }
        let raw_format = self.processing_raw_format("convert from")?;
        if raw_format == target {
            return Ok(());
        }
        if format_is_compressed(raw_format) && (self.width < 4 || self.height < 4) {
            return Err(TextureError::invalid_data(
                "cannot convert a block-compressed texture smaller than one 4x4 block",
            ));
        }

        if format_is_compressed(target) {
            if let Some(data) = crate::texture_compressor_backend::encode_texture(self, target)? {
                self.data = data;
                self.set_format(target);
                return Ok(());
            }
            return Err(TextureError::unsupported_format(
                target,
                dxgi_format_to_raw(target),
                "encode",
            ));
        }

        image_format(target).ok_or_else(|| {
            TextureError::unsupported_format(target, dxgi_format_to_raw(target), "encode")
        })?;
        let rgba = self.rgba8_surface()?;
        self.data = encode_uncompressed(target, &rgba.data)?;
        self.set_format(target);
        Ok(())
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        self.resize_with_alpha(width, height, false)
    }

    pub(crate) fn resize_with_alpha(
        &mut self,
        width: u32,
        height: u32,
        filter_alpha: bool,
    ) -> Result<()> {
        if width == 0 || height == 0 {
            return Err(TextureError::invalid_data(
                "resize width and height must be non-zero",
            ));
        }
        if self.depth != 1 {
            return Err(TextureError::invalid_data(
                "resize only supports 2D textures and texture arrays",
            ));
        }
        if format_is_compressed(self.processing_raw_format("resize")?) {
            self.decompress_top_mips(1)?;
        }
        if self.pixel_type().is_none() {
            let rgba = self.rgba8_surface()?;
            self.data = rgba.data;
            self.set_format(Format::R8G8B8A8_UNorm);
        }

        let pixel_type = self
            .pixel_type()
            .ok_or_else(|| self.unsupported_format_error("resize"))?;
        let target_layer_size = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(pixel_type.size()))
            .ok_or(TextureError::SizeOverflow)?;
        let output_size = target_layer_size
            .checked_mul(self.layers as usize)
            .ok_or(TextureError::SizeOverflow)?;
        let mut data = Vec::new();
        data.try_reserve_exact(output_size)
            .map_err(|source| TextureError::AllocationFailed {
                operation: "resize texture",
                source,
            })?;
        data.resize(output_size, 0);
        let mut resizer = Resizer::new();
        for (layer, target) in data.chunks_exact_mut(target_layer_size).enumerate() {
            let source = self.mip_data(layer as u32, 0)?;
            resize_image_into(
                self.width,
                self.height,
                width,
                height,
                &source,
                target,
                pixel_type,
                self.format,
                filter_alpha,
                &mut resizer,
            )?;
        }
        self.width = width;
        self.height = height;
        self.mip_levels = 1;
        self.data = data;
        if height != 1 && self.resource_dimension == D3D10ResourceDimension::Texture1D {
            self.resource_dimension = D3D10ResourceDimension::Texture2D;
        }
        Ok(())
    }

    pub fn generate_mipmaps(&mut self) -> Result<()> {
        self.generate_mipmaps_with_alpha(false)
    }

    pub(crate) fn generate_mipmaps_with_alpha(&mut self, filter_alpha: bool) -> Result<()> {
        if self.depth != 1 {
            return Err(TextureError::invalid_data(
                "mipmap generation only supports 2D textures and texture arrays",
            ));
        }
        if format_is_compressed(self.processing_raw_format("generate mipmaps from")?) {
            self.decompress_top_mips(1)?;
        }
        if self.pixel_type().is_none() {
            let rgba = self.rgba8_surface()?;
            self.data = rgba.data;
            self.set_format(Format::R8G8B8A8_UNorm);
        }

        let pixel_type = self
            .pixel_type()
            .ok_or_else(|| self.unsupported_format_error("generate mipmaps for"))?;
        let mip_levels = mip_count(self.width.max(self.height));
        let image_format = image_format(self.format)
            .ok_or_else(|| self.unsupported_format_error("generate mipmaps for"))?;
        let mut mip_sizes = Vec::with_capacity(mip_levels as usize);
        let mut layer_size = 0usize;
        let mut width = self.width;
        let mut height = self.height;
        for _ in 0..mip_levels {
            let size = image_data_size(image_format, width, height, 1)
                .ok_or(TextureError::SizeOverflow)?;
            layer_size = layer_size
                .checked_add(size)
                .ok_or(TextureError::SizeOverflow)?;
            mip_sizes.push(size);
            width = (width / 2).max(1);
            height = (height / 2).max(1);
        }
        let output_len = layer_size
            .checked_mul(self.layers as usize)
            .ok_or(TextureError::SizeOverflow)?;
        let mut data = Vec::new();
        data.try_reserve_exact(output_len)
            .map_err(|source| TextureError::AllocationFailed {
                operation: "generate mipmaps",
                source,
            })?;
        let mut resizer = Resizer::new();
        for layer in 0..self.layers {
            let mut width = self.width;
            let mut height = self.height;
            let mut source_offset = data.len();
            let base_mip = self.mip_data(layer, 0)?;
            if base_mip.len() != mip_sizes[0] {
                return Err(TextureError::invalid_data(
                    "base mip data length does not match the texture dimensions",
                ));
            }
            data.extend_from_slice(base_mip);
            let mut source_size = mip_sizes[0];

            for level in 1..mip_levels as usize {
                let next_width = (width / 2).max(1);
                let next_height = (height / 2).max(1);
                let target_offset = data.len();
                let target_size = mip_sizes[level];
                let target_end = target_offset
                    .checked_add(target_size)
                    .ok_or(TextureError::SizeOverflow)?;
                data.resize(target_end, 0);

                let source_end = source_offset
                    .checked_add(source_size)
                    .ok_or(TextureError::SizeOverflow)?;
                let (source_buffer, target_buffer) = data.split_at_mut(target_offset);
                let source = source_buffer
                    .get(source_offset..source_end)
                    .ok_or_else(|| {
                        TextureError::invalid_data("source mip data is shorter than expected")
                    })?;
                let target = target_buffer.get_mut(..target_size).ok_or_else(|| {
                    TextureError::invalid_data("destination mip buffer is shorter than expected")
                })?;
                resize_image_into(
                    width,
                    height,
                    next_width,
                    next_height,
                    source,
                    target,
                    pixel_type,
                    self.format,
                    filter_alpha,
                    &mut resizer,
                )?;

                source_offset = target_offset;
                source_size = target_size;
                width = next_width;
                height = next_height;
            }
        }
        if data.len() != output_len {
            return Err(TextureError::invalid_data(
                "generated mip data does not match the computed texture size",
            ));
        }
        self.mip_levels = mip_levels;
        self.data = data;
        Ok(())
    }

    fn pixel_type(&self) -> Option<PixelType> {
        match self.format {
            Format::R8_UNorm => Some(PixelType::U8),
            Format::R8G8_UNorm => Some(PixelType::U8x2),
            Format::R8G8B8A8_UNorm
            | Format::R8G8B8A8_UNorm_sRGB
            | Format::B8G8R8A8_UNorm
            | Format::B8G8R8A8_UNorm_sRGB => Some(PixelType::U8x4),
            Format::R32_Float => Some(PixelType::F32),
            Format::R32G32_Float => Some(PixelType::F32x2),
            Format::R32G32B32_Float => Some(PixelType::F32x3),
            Format::R32G32B32A32_Float => Some(PixelType::F32x4),
            _ => None,
        }
    }
}

fn decode_bc45_mips(source: &Texture, mip_levels: u32, channels: usize) -> Result<Vec<u8>> {
    let target_format = match channels {
        1 => Format::R8_UNorm,
        2 => Format::R8G8_UNorm,
        _ => {
            return Err(TextureError::invalid_data(
                "BC4/BC5 decoder was given an invalid channel count",
            ));
        }
    };
    let target_image_format = image_format(target_format).ok_or_else(|| {
        TextureError::unsupported_format(target_format, dxgi_format_to_raw(target_format), "decode")
    })?;

    let mut output_len = 0usize;
    for _layer in 0..source.layers {
        for mip in 0..mip_levels {
            let mip_len = image_data_size(
                target_image_format,
                mip_dimension(source.width, mip),
                mip_dimension(source.height, mip),
                1,
            )
            .ok_or(TextureError::SizeOverflow)?;
            output_len = output_len
                .checked_add(mip_len)
                .ok_or(TextureError::SizeOverflow)?;
        }
    }

    let mut output = Vec::new();
    output
        .try_reserve_exact(output_len)
        .map_err(|source| TextureError::AllocationFailed {
            operation: "decompress texture",
            source,
        })?;
    output.resize(output_len, 0);

    let mut output_offset = 0usize;
    for layer in 0..source.layers {
        for mip in 0..mip_levels {
            let width = mip_dimension(source.width, mip);
            let height = mip_dimension(source.height, mip);
            let target_plane_len = image_data_size(target_image_format, width, height, 1)
                .ok_or(TextureError::SizeOverflow)?;
            let encoded_mip = source.mip_data(layer, mip)?;
            let output_end = output_offset
                .checked_add(target_plane_len)
                .ok_or(TextureError::SizeOverflow)?;
            let decoded_plane = output.get_mut(output_offset..output_end).ok_or_else(|| {
                TextureError::invalid_data("decompressed BC4/BC5 output buffer is too short")
            })?;
            decode_bc45_plane(&encoded_mip, width, height, channels, decoded_plane)?;
            output_offset = output_end;
        }
    }

    if output_offset != output.len() {
        return Err(TextureError::invalid_data(
            "decompressed BC4/BC5 output size does not match the computed size",
        ));
    }
    Ok(output)
}

fn decode_bc45_plane(
    encoded: &[u8],
    width: u32,
    height: u32,
    channels: usize,
    output: &mut [u8],
) -> Result<()> {
    let block_size = match channels {
        1 => 8,
        2 => 16,
        _ => {
            return Err(TextureError::invalid_data(
                "BC4/BC5 decoder was given an invalid channel count",
            ));
        }
    };
    let width = width as usize;
    let height = height as usize;
    if width == 0 || height == 0 {
        return Err(TextureError::invalid_data(
            "cannot decode a BC4/BC5 surface with zero dimensions",
        ));
    }

    let blocks_wide = width.div_ceil(4);
    let blocks_high = height.div_ceil(4);
    let encoded_len = blocks_wide
        .checked_mul(blocks_high)
        .and_then(|blocks| blocks.checked_mul(block_size))
        .ok_or(TextureError::SizeOverflow)?;
    let output_len = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(channels))
        .ok_or(TextureError::SizeOverflow)?;
    if encoded.len() != encoded_len || output.len() != output_len {
        return Err(TextureError::invalid_data(
            "BC4/BC5 input or output buffer length does not match its dimensions",
        ));
    }

    let mut decoded_block = [0u8; 64];
    for (block_index, block) in encoded.chunks_exact(block_size).enumerate() {
        let block_x = block_index % blocks_wide;
        let block_y = block_index / blocks_wide;
        match channels {
            1 => bcdec_rs::bc4(block, &mut decoded_block[..16], 4, false),
            2 => bcdec_rs::bc5(block, &mut decoded_block[..32], 8, false),
            _ => {
                return Err(TextureError::invalid_data(
                    "BC4/BC5 decoder was given an invalid channel count",
                ));
            }
        }

        let first_x = block_x * 4;
        let first_y = block_y * 4;
        let row_len = (width - first_x).min(4) * channels;
        for row in 0..(height - first_y).min(4) {
            let target_start = ((first_y + row) * width + first_x) * channels;
            let target_end = target_start + row_len;
            let source_start = row * 4 * channels;
            let source_end = source_start + row_len;
            output[target_start..target_end]
                .copy_from_slice(&decoded_block[source_start..source_end]);
        }
    }
    Ok(())
}

pub fn mip_dimension(value: u32, level: u32) -> u32 {
    (value >> level).max(1)
}

pub fn mip_count(max_dimension: u32) -> u32 {
    u32::BITS - max_dimension.max(1).leading_zeros()
}

fn legacy_format_as_dxgi(format: D3DFormat) -> Option<Format> {
    Some(match format {
        D3DFormat::A8B8G8R8 => Format::R8G8B8A8_UNorm,
        D3DFormat::G16R16 => Format::R16G16_UNorm,
        D3DFormat::A2B10G10R10 | D3DFormat::A2R10G10B10 => Format::R10G10B10A2_UNorm,
        D3DFormat::A1R5G5B5 => Format::B5G5R5A1_UNorm,
        D3DFormat::R5G6B5 => Format::B5G6R5_UNorm,
        D3DFormat::A8 => Format::A8_UNorm,
        D3DFormat::A8R8G8B8 => Format::B8G8R8A8_UNorm,
        D3DFormat::X8R8G8B8 => Format::B8G8R8X8_UNorm,
        D3DFormat::A4R4G4B4 => Format::B4G4R4A4_UNorm,
        D3DFormat::L8 => Format::R8_UNorm,
        D3DFormat::L16 => Format::R16_UNorm,
        D3DFormat::DXT1 => Format::BC1_UNorm,
        D3DFormat::DXT2 | D3DFormat::DXT3 => return None,
        D3DFormat::DXT4 | D3DFormat::DXT5 => Format::BC3_UNorm,
        D3DFormat::R8G8_B8G8 => Format::R8G8_B8G8_UNorm,
        D3DFormat::G8R8_G8B8 => Format::G8R8_G8B8_UNorm,
        D3DFormat::A16B16G16R16 => Format::R16G16B16A16_UNorm,
        D3DFormat::Q16W16V16U16 => Format::R16G16B16A16_SNorm,
        D3DFormat::R16F => Format::R16_Float,
        D3DFormat::G16R16F => Format::R16G16_Float,
        D3DFormat::A16B16G16R16F => Format::R16G16B16A16_Float,
        D3DFormat::R32F => Format::R32_Float,
        D3DFormat::G32R32F => Format::R32G32_Float,
        D3DFormat::A32B32G32R32F => Format::R32G32B32A32_Float,
        D3DFormat::YUY2 => Format::YUY2,
        D3DFormat::X8B8G8R8
        | D3DFormat::R8G8B8
        | D3DFormat::X1R5G5B5
        | D3DFormat::X4R4G4B4
        | D3DFormat::A8R3G3B2
        | D3DFormat::A8L8
        | D3DFormat::A4L4
        | D3DFormat::UYVY
        | D3DFormat::CXV8U8 => return None,
    })
}

fn legacy_luminance_as_dxgi(dds: &Dds) -> Option<Format> {
    let pixel_format = &dds.header.spf;
    let is_plain_luminance = pixel_format.flags.contains(PixelFormatFlags::LUMINANCE)
        && !pixel_format
            .flags
            .intersects(PixelFormatFlags::ALPHA | PixelFormatFlags::ALPHA_PIXELS);
    if !is_plain_luminance {
        return None;
    }
    match pixel_format.rgb_bit_count {
        Some(8) => Some(Format::R8_UNorm),
        Some(16) => Some(Format::R16_UNorm),
        _ => None,
    }
}

fn image_data_size(format: ImageFormat, width: u32, height: u32, depth: u32) -> Option<usize> {
    let depth = depth as usize;
    let height = height as usize;
    let width = width as usize;

    if format == ImageFormat::Bgr8Unorm {
        return width
            .checked_mul(3)?
            .checked_mul(height)?
            .checked_mul(depth);
    }

    let format = format_from_image_format(format)?;
    if let Some(block_size) = format.get_block_size() {
        return width
            .div_ceil(4)
            .max(1)
            .checked_mul(height.div_ceil(4).max(1))?
            .checked_mul(depth)?
            .checked_mul(block_size as usize);
    }

    let row_bits = width.checked_mul(usize::from(format.get_bits_per_pixel()?))?;
    row_bits
        .checked_add(7)?
        .checked_div(8)?
        .checked_mul(height)?
        .checked_mul(depth)
}

fn resize_image_into(
    source_width: u32,
    source_height: u32,
    target_width: u32,
    target_height: u32,
    source_data: &[u8],
    target_data: &mut [u8],
    pixel_type: PixelType,
    format: Format,
    filter_alpha: bool,
    resizer: &mut Resizer,
) -> Result<()> {
    // Fuse the two box-filter axes for exact 2x unorm downsizes.
    if u64::from(source_width) == u64::from(target_width) * 2
        && u64::from(source_height) == u64::from(target_height) * 2
    {
        if let Some(channels) = exact_2x_box_channels(format) {
            return resize_box_2x_into(
                source_width,
                source_height,
                target_width,
                target_height,
                source_data,
                target_data,
                channels,
                filter_alpha,
            );
        }
    }

    let source = ImageRef::new(source_width, source_height, source_data, pixel_type)
        .map_err(|source| TextureError::processing("resize texture", source))?;
    let mut target = Image::from_slice_u8(target_width, target_height, target_data, pixel_type)
        .map_err(|source| TextureError::processing("resize texture", source))?;
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::Box))
        .use_alpha(filter_alpha);
    resizer
        .resize(&source, &mut target, &options)
        .map_err(|source| TextureError::processing("resize texture", source))?;
    Ok(())
}

fn exact_2x_box_channels(format: Format) -> Option<usize> {
    match format {
        Format::R8_UNorm => Some(1),
        Format::R8G8_UNorm => Some(2),
        Format::R8G8B8A8_UNorm | Format::B8G8R8A8_UNorm => Some(4),
        _ => None,
    }
}

fn resize_box_2x_into(
    source_width: u32,
    source_height: u32,
    target_width: u32,
    target_height: u32,
    source_data: &[u8],
    target_data: &mut [u8],
    channels: usize,
    filter_alpha: bool,
) -> Result<()> {
    const ROWS_PER_TASK: usize = 8;
    const PARALLEL_MIN_TARGET_BYTES: usize = 64 * 1024;

    let source_stride = (source_width as usize)
        .checked_mul(channels)
        .ok_or(TextureError::SizeOverflow)?;
    let target_stride = (target_width as usize)
        .checked_mul(channels)
        .ok_or(TextureError::SizeOverflow)?;
    let source_len = source_stride
        .checked_mul(source_height as usize)
        .ok_or(TextureError::SizeOverflow)?;
    let target_len = target_stride
        .checked_mul(target_height as usize)
        .ok_or(TextureError::SizeOverflow)?;
    if source_data.len() != source_len || target_data.len() != target_len {
        return Err(TextureError::invalid_data(
            "2x box resize buffers do not match their dimensions",
        ));
    }

    let chunk_size = target_stride.saturating_mul(ROWS_PER_TASK);
    let process_chunk = |(chunk_index, target_chunk): (usize, &mut [u8])| {
        let first_target_row = chunk_index * ROWS_PER_TASK;
        for (row_offset, target_row) in target_chunk.chunks_exact_mut(target_stride).enumerate() {
            let source_row = (first_target_row + row_offset) * 2;
            let top = source_row * source_stride;
            let bottom = top + source_stride;
            for x in 0..target_width as usize {
                let source_x = x * channels * 2;
                let target_x = x * channels;
                if filter_alpha && channels == 4 {
                    let top_left = top + source_x;
                    let top_right = top_left + channels;
                    let bottom_left = bottom + source_x;
                    let bottom_right = bottom_left + channels;
                    let alphas = [
                        source_data[top_left + 3] as u32,
                        source_data[top_right + 3] as u32,
                        source_data[bottom_left + 3] as u32,
                        source_data[bottom_right + 3] as u32,
                    ];
                    let alpha_sum = alphas.iter().sum::<u32>();
                    if alpha_sum == 0 {
                        target_row[target_x..target_x + 3].fill(0);
                    } else if alpha_sum == 4 * 255 {
                        for channel in 0..3 {
                            let sum = source_data[top_left + channel] as u16
                                + source_data[top_right + channel] as u16
                                + source_data[bottom_left + channel] as u16
                                + source_data[bottom_right + channel] as u16;
                            target_row[target_x + channel] = ((sum + 2) / 4) as u8;
                        }
                    } else {
                        for channel in 0..3 {
                            let weighted_sum = source_data[top_left + channel] as u32 * alphas[0]
                                + source_data[top_right + channel] as u32 * alphas[1]
                                + source_data[bottom_left + channel] as u32 * alphas[2]
                                + source_data[bottom_right + channel] as u32 * alphas[3];
                            target_row[target_x + channel] =
                                ((weighted_sum + alpha_sum / 2) / alpha_sum) as u8;
                        }
                    }
                    target_row[target_x + 3] = ((alpha_sum + 2) / 4) as u8;
                    continue;
                }
                for channel in 0..channels {
                    let sum = source_data[top + source_x + channel] as u16
                        + source_data[top + source_x + channels + channel] as u16
                        + source_data[bottom + source_x + channel] as u16
                        + source_data[bottom + source_x + channels + channel] as u16;
                    target_row[target_x + channel] = ((sum + 2) / 4) as u8;
                }
            }
        }
    };

    if target_len < PARALLEL_MIN_TARGET_BYTES {
        target_data
            .chunks_mut(chunk_size)
            .enumerate()
            .for_each(&process_chunk);
    } else {
        target_data
            .par_chunks_mut(chunk_size)
            .enumerate()
            .for_each(&process_chunk);
    }
    Ok(())
}

fn encode_uncompressed(target: Format, rgba: &[u8]) -> Result<Vec<u8>> {
    let pixels = rgba.chunks_exact(4);
    let mut output = Vec::with_capacity(rgba.len());
    match target {
        Format::R8_UNorm => {
            output.extend(pixels.map(|pixel| pixel[0]));
        }
        Format::R8_SNorm => {
            output.extend(pixels.map(|pixel| unorm8_to_snorm8(pixel[0])));
        }
        Format::R8G8_UNorm => {
            for pixel in pixels {
                output.extend_from_slice(&pixel[..2]);
            }
        }
        Format::R8G8_SNorm => {
            for pixel in pixels {
                output.extend_from_slice(&[unorm8_to_snorm8(pixel[0]), unorm8_to_snorm8(pixel[1])]);
            }
        }
        Format::R8G8B8A8_UNorm | Format::R8G8B8A8_UNorm_sRGB => {
            output.extend_from_slice(rgba);
        }
        Format::R8G8B8A8_SNorm => {
            output.extend(rgba.iter().copied().map(unorm8_to_snorm8));
        }
        Format::B8G8R8A8_UNorm | Format::B8G8R8A8_UNorm_sRGB => {
            for pixel in pixels {
                output.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
        _ => {
            return Err(TextureError::unsupported_format(
                target,
                dxgi_format_to_raw(target),
                "encode",
            ));
        }
    }
    Ok(output)
}

fn unorm8_to_snorm8(value: u8) -> u8 {
    let signed = ((f32::from(value) / 255.0 * 2.0 - 1.0) * 127.0).round() as i8;
    signed as u8
}

fn legacy_dds_format(format: Format) -> Option<D3DFormat> {
    use Format as F;
    Some(match format {
        F::R8G8B8A8_UNorm => D3DFormat::A8B8G8R8,
        F::R8_UNorm => D3DFormat::L8,
        F::BC1_UNorm => D3DFormat::DXT1,
        F::BC3_UNorm => D3DFormat::DXT5,
        F::BC4_UNorm => D3DFormat::DXT1,
        F::BC5_UNorm => D3DFormat::DXT5,
        F::B8G8R8A8_UNorm => D3DFormat::A8R8G8B8,
        _ => return None,
    })
}

fn set_legacy_pixel_format(header: &mut Header, format: Format) {
    use Format as F;
    match format {
        F::R8_UNorm => {
            header.spf.flags = PixelFormatFlags::LUMINANCE;
        }
        F::BC4_UNorm | F::BC5_UNorm => {
            let fourcc = match format {
                F::BC4_UNorm => FourCC::BC4_UNORM,
                F::BC5_UNorm => FourCC::ATI2,
                _ => unreachable!(),
            };
            header.spf = PixelFormat {
                size: 32,
                flags: PixelFormatFlags::FOURCC,
                fourcc: Some(FourCC(fourcc)),
                rgb_bit_count: None,
                r_bit_mask: None,
                g_bit_mask: None,
                b_bit_mask: None,
                a_bit_mask: None,
            };
        }
        _ => {}
    }
}

pub fn mse(lhs: &Texture, rhs: &Texture) -> Result<f32> {
    if lhs.width != rhs.width
        || lhs.height != rhs.height
        || lhs.depth != rhs.depth
        || lhs.layers != rhs.layers
        || lhs.mip_levels != rhs.mip_levels
    {
        return Err(TextureError::invalid_data(
            "MSE textures must have matching dimensions, layers, and mip counts",
        ));
    }

    let mut total_mse = 0.0f64;
    let subresources = f64::from(lhs.layers) * f64::from(lhs.mip_levels);
    if subresources == 0.0 {
        return Err(TextureError::invalid_data(
            "MSE textures must contain at least one layer and mip",
        ));
    }
    for layer in 0..lhs.layers {
        for mip in 0..lhs.mip_levels {
            let left = lhs.mip_rgba8(layer, mip)?;
            let right = rhs.mip_rgba8(layer, mip)?;
            if left.len() != right.len() || left.is_empty() {
                return Err(TextureError::invalid_data(
                    "MSE texture subresources decoded to different or empty buffers",
                ));
            }
            let square_error = left
                .iter()
                .zip(right.iter())
                .map(|(a, b)| {
                    let delta = f64::from(*a) - f64::from(*b);
                    delta * delta
                })
                .sum::<f64>();
            total_mse += square_error / (left.len() as f64 * 255.0 * 255.0);
        }
    }
    Ok((total_mse / subresources) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_data_size_uses_dxgi_format_metadata() {
        assert_eq!(image_data_size(ImageFormat::Rgba8Unorm, 3, 2, 1), Some(24));
        assert_eq!(
            image_data_size(ImageFormat::BC1RgbaUnorm, 5, 7, 1),
            Some(32)
        );
        assert_eq!(image_data_size(ImageFormat::BC5RgUnorm, 5, 7, 2), Some(128));
        assert_eq!(image_data_size(ImageFormat::Bgr8Unorm, 3, 2, 1), Some(18));
        assert_eq!(
            image_data_size(ImageFormat::Rgba8Unorm, u32::MAX, u32::MAX, u32::MAX),
            None
        );
    }

    #[test]
    fn parser_errors_keep_their_source() {
        let dds_error = Texture::from_bytes(b"DDS ").unwrap_err();
        assert!(matches!(
            &dds_error,
            TextureError::Processing {
                operation,
                ..
            } if operation == "parse DDS"
        ));
        assert!(std::error::Error::source(&dds_error).is_some());
        assert!(dds_error.to_string().contains("could not parse DDS"));

        let tga_error = Texture::from_bytes(&[]).unwrap_err();
        assert!(matches!(
            &tga_error,
            TextureError::Processing {
                operation,
                ..
            } if operation == "decode TGA"
        ));
        assert!(std::error::Error::source(&tga_error).is_some());
    }

    #[test]
    fn file_errors_keep_path_and_io_source() {
        let path = std::env::temp_dir().join(format!(
            "bethutil-tex-missing-{}-{}.dds",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        let error = Texture::load(&path).unwrap_err();
        match error {
            TextureError::FileOperation {
                operation: "read",
                path: error_path,
                source,
            } => {
                assert_eq!(error_path, path);
                assert_eq!(
                    source.downcast_ref::<std::io::Error>().unwrap().kind(),
                    std::io::ErrorKind::NotFound
                );
            }
            other => panic!("expected a file read error, got {other:?}"),
        }
    }

    #[test]
    fn file_load_errors_include_the_path_and_parse_cause() {
        let path = std::env::temp_dir().join(format!(
            "bethutil-tex-malformed-{}-{}.dds",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::write(&path, b"DDS ").unwrap();

        let error = Texture::load(&path).unwrap_err();
        match error {
            TextureError::FileOperation {
                operation: "load",
                path: error_path,
                source,
            } => {
                assert_eq!(error_path, path);
                let source = source.downcast_ref::<TextureError>().unwrap();
                assert!(matches!(
                    source,
                    TextureError::Processing {
                        operation,
                        ..
                    } if operation == "parse DDS"
                ));
                assert!(std::error::Error::source(source).is_some());
            }
            other => panic!("expected a file load error, got {other:?}"),
        }

        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn surface_decode_errors_keep_the_operation_and_source() {
        let mut texture = Texture::create(TextureInfo {
            width: 4,
            height: 4,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::BC7_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        texture.data.clear();

        let error = texture.mip_rgba8(0, 0).unwrap_err();
        assert!(matches!(
            &error,
            TextureError::Processing {
                operation,
                ..
            } if operation == "decode texture pixels"
        ));
        assert!(std::error::Error::source(&error).is_some());
    }

    #[test]
    fn invalid_texture_creation_has_a_specific_reason() {
        let error = Texture::create(TextureInfo::default()).unwrap_err();
        assert!(matches!(
            &error,
            TextureError::InvalidData {
                reason: "texture dimensions and array size must be non-zero",
            }
        ));
        assert!(error.to_string().contains("dimensions and array size"));
    }

    #[test]
    fn new_compressed_bc1_and_bc3_use_legacy_fourccs() {
        use image_dds::ddsfile::FourCC as DdsFourCC;

        for (format, expected) in [
            (Format::BC1_UNorm, DdsFourCC(DdsFourCC::DXT1)),
            (Format::BC3_UNorm, DdsFourCC(DdsFourCC::DXT5)),
        ] {
            let mut texture = Texture::create(TextureInfo {
                width: 8,
                height: 8,
                depth: 1,
                array_size: 1,
                mip_levels: 1,
                format,
                ..TextureInfo::default()
            })
            .unwrap();
            texture.convert(format).unwrap();
            let dds = texture.to_dds().unwrap();
            assert_eq!(dds.header.spf.fourcc, Some(expected));
            assert!(dds.header10.is_none());
        }
    }

    #[test]
    fn dx10_one_dimensional_resource_dimension_roundtrips() {
        let mut dds = Dds::new_dxgi(NewDxgiParams {
            height: 1,
            width: 16,
            depth: None,
            format: Format::R8G8B8A8_UNorm,
            mipmap_levels: None,
            array_layers: None,
            caps2: None,
            is_cubemap: false,
            resource_dimension: D3D10ResourceDimension::Texture1D,
            alpha_mode: AlphaMode::Unknown,
        })
        .unwrap();
        dds.data.fill(0x7f);

        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let original = input.into_inner();
        let texture = Texture::from_bytes(&original).unwrap();
        let saved = texture.to_bytes().unwrap();
        let roundtrip = Dds::read(&mut Cursor::new(saved)).unwrap();

        assert_eq!(
            roundtrip.header10.unwrap().resource_dimension,
            D3D10ResourceDimension::Texture1D
        );
        assert_eq!(texture.data, dds.data);
    }

    #[test]
    fn bc4_and_bc5_direct_decompression_matches_rgba_decoding() {
        for (source_format, target_format, channels) in [
            (Format::R8_UNorm, Format::BC4_UNorm, 1),
            (Format::R8G8_UNorm, Format::BC5_UNorm, 2),
        ] {
            let mut texture = Texture::create(TextureInfo {
                width: 9,
                height: 5,
                depth: 1,
                array_size: 2,
                mip_levels: 3,
                format: source_format,
                ..TextureInfo::default()
            })
            .unwrap();
            for (index, value) in texture.data.iter_mut().enumerate() {
                *value = index.wrapping_mul(37).wrapping_add(index / 5) as u8;
            }
            texture.convert(target_format).unwrap();

            let rgba = texture
                .as_surface()
                .unwrap()
                .decode_layers_mipmaps_rgba8(0..texture.layers, 0..texture.mip_levels)
                .unwrap()
                .data;
            let expected = rgba
                .chunks_exact(4)
                .flat_map(|pixel| pixel[..channels].iter().copied())
                .collect::<Vec<_>>();

            texture.decompress().unwrap();

            assert_eq!(texture.format, source_format);
            assert_eq!(texture.mip_levels, 3);
            assert_eq!(texture.data, expected);
        }
    }

    #[test]
    fn snorm_resize_and_mipmap_filter_signed_values_after_unorm_decode() {
        let make_snorm = || {
            let mut texture = Texture::create(TextureInfo {
                width: 4,
                height: 4,
                depth: 1,
                array_size: 1,
                mip_levels: 1,
                format: Format::R8G8B8A8_SNorm,
                ..TextureInfo::default()
            })
            .unwrap();
            for (index, pixel) in texture.data.chunks_exact_mut(4).enumerate() {
                let values = [
                    [0x80, 0xc0, 0x00, 0x7f],
                    [0x7f, 0x40, 0x00, 0xff],
                    [0xc0, 0x80, 0x7f, 0x00],
                    [0x40, 0x00, 0xc0, 0x7f],
                ];
                pixel.copy_from_slice(&values[index % values.len()]);
            }
            texture
        };

        let mut resized = make_snorm();
        let mut resize_reference = Texture::create(TextureInfo {
            width: 4,
            height: 4,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        resize_reference.data = resized.rgba8_surface().unwrap().data;
        resized.resize(1, 1).unwrap();
        resize_reference.resize(1, 1).unwrap();
        assert_eq!(resized.format, Format::R8G8B8A8_UNorm);
        assert_eq!(resized.data, resize_reference.data);

        let mut mipmapped = make_snorm();
        let mut mipmap_reference = Texture::create(TextureInfo {
            width: 4,
            height: 4,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        mipmap_reference.data = mipmapped.rgba8_surface().unwrap().data;
        mipmapped.generate_mipmaps().unwrap();
        mipmap_reference.generate_mipmaps().unwrap();
        assert_eq!(mipmapped.format, Format::R8G8B8A8_UNorm);
        assert_eq!(mipmapped.data, mipmap_reference.data);
    }

    #[test]
    fn snorm_conversion_remaps_signed_values_to_unorm() {
        let mut texture = Texture::create(TextureInfo {
            width: 1,
            height: 1,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_SNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        texture.data.copy_from_slice(&[0x80, 0x00, 0x7f, 0x80]);

        let decoded = texture.mip_rgba8(0, 0).unwrap();
        assert_eq!(decoded, [0, 128, 255, 0]);
        texture.convert(Format::R8G8B8A8_UNorm).unwrap();

        assert_eq!(texture.format, Format::R8G8B8A8_UNorm);
        assert_eq!(texture.data, decoded);
    }

    #[test]
    fn legacy_compatible_formats_use_directxtex_style_headers() {
        use image_dds::ddsfile::{FourCC as DdsFourCC, PixelFormatFlags};

        for (format, expected_flags, expected_fourcc) in [
            (Format::R8_UNorm, PixelFormatFlags::LUMINANCE, None),
            (
                Format::R8G8B8A8_UNorm,
                PixelFormatFlags::RGB | PixelFormatFlags::ALPHA_PIXELS,
                None,
            ),
            (
                Format::BC1_UNorm,
                PixelFormatFlags::FOURCC,
                Some(DdsFourCC::DXT1),
            ),
            (
                Format::BC3_UNorm,
                PixelFormatFlags::FOURCC,
                Some(DdsFourCC::DXT5),
            ),
            (
                Format::BC4_UNorm,
                PixelFormatFlags::FOURCC,
                Some(DdsFourCC::BC4_UNORM),
            ),
            (
                Format::BC5_UNorm,
                PixelFormatFlags::FOURCC,
                Some(DdsFourCC::ATI2),
            ),
        ] {
            let texture = Texture::create(TextureInfo {
                width: 8,
                height: 8,
                depth: 1,
                array_size: 1,
                mip_levels: 1,
                format,
                ..TextureInfo::default()
            })
            .unwrap();
            let dds = texture.to_dds().unwrap();

            assert!(dds.header10.is_none(), "{format:?} unexpectedly uses DX10");
            assert_eq!(dds.header.spf.flags, expected_flags, "{format:?}");
            assert_eq!(
                dds.header.spf.fourcc.as_ref().map(|fourcc| fourcc.0),
                expected_fourcc,
                "{format:?}"
            );
            let bytes = texture.to_bytes().unwrap();
            assert_eq!(bytes.len(), 128 + texture.data.len());
            assert_eq!(
                u32::from_le_bytes(bytes[8..12].try_into().unwrap()) & 0x20000,
                0x20000
            );
            assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 1);
            assert_eq!(u32::from_le_bytes(bytes[28..32].try_into().unwrap()), 1);
        }

        let r8 = Texture::create(TextureInfo {
            width: 8,
            height: 8,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap()
        .to_dds()
        .unwrap();
        assert_eq!(r8.header.spf.rgb_bit_count, Some(8));
        assert_eq!(r8.header.spf.r_bit_mask, Some(0xff));
    }

    #[test]
    fn legacy_luminance_r8_dds_roundtrips() {
        let mut texture = Texture::create(TextureInfo {
            width: 8,
            height: 8,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        for (index, pixel) in texture.data.iter_mut().enumerate() {
            *pixel = index as u8;
        }

        let saved = texture.to_bytes().unwrap();
        let loaded = Texture::from_bytes(&saved).unwrap();
        assert_eq!(loaded.format, Format::R8_UNorm);
        assert_eq!(loaded.info().format, Format::R8_UNorm);
        assert_eq!(loaded.data, texture.data);
        assert_eq!(loaded.to_bytes().unwrap(), saved);
    }

    #[test]
    fn legacy_luminance_r16_remains_processable() {
        let mut dds = Dds::new_d3d(NewD3dParams {
            height: 4,
            width: 4,
            depth: None,
            format: D3DFormat::L16,
            mipmap_levels: None,
            caps2: None,
        })
        .unwrap();
        dds.header.spf.flags = PixelFormatFlags::LUMINANCE;
        dds.header.spf.rgb_bit_count = Some(16);
        dds.header.spf.r_bit_mask = Some(0xffff);
        dds.data.fill(0xff);

        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let texture = Texture::from_bytes(&input.into_inner()).unwrap();
        assert_eq!(texture.format, Format::R16_UNorm);
        assert_eq!(texture.raw_format, 56);
        assert!(texture
            .mip_rgba8(0, 0)
            .unwrap()
            .chunks_exact(4)
            .all(|pixel| pixel == [255, 255, 255, 255]));
    }

    #[test]
    fn legacy_rgb24_is_normalized_to_rgba8() {
        let mut dds = Dds::new_d3d(NewD3dParams {
            height: 1,
            width: 1,
            depth: None,
            format: D3DFormat::R8G8B8,
            mipmap_levels: None,
            caps2: None,
        })
        .unwrap();
        dds.data.copy_from_slice(&[0x10, 0x20, 0x30]);

        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let texture = Texture::from_bytes(&input.into_inner()).unwrap();
        assert_eq!(texture.format, Format::R8G8B8A8_UNorm);
        assert_eq!(texture.raw_format, 28);
        assert_eq!(texture.data, [0x30, 0x20, 0x10, 0xff]);
    }

    #[test]
    fn unsupported_legacy_luminance_alpha_dds_roundtrips_unchanged() {
        let mut dds = Dds::new_d3d(NewD3dParams {
            height: 4,
            width: 4,
            depth: None,
            format: D3DFormat::A8L8,
            mipmap_levels: None,
            caps2: None,
        })
        .unwrap();
        dds.header.spf.flags = PixelFormatFlags::LUMINANCE | PixelFormatFlags::ALPHA_PIXELS;
        dds.header.spf.rgb_bit_count = Some(16);
        dds.header.spf.r_bit_mask = Some(0x00ff);
        dds.header.spf.a_bit_mask = Some(0xff00);
        dds.data
            .iter_mut()
            .enumerate()
            .for_each(|(index, byte)| *byte = index as u8);

        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let original = input.into_inner();
        let texture = Texture::from_bytes(&original).unwrap();
        assert_eq!(texture.format, Format::Unknown);
        assert_eq!(texture.raw_format, 0);
        assert_eq!(texture.to_bytes().unwrap(), original);
        assert!(matches!(
            texture.mip_rgba8(0, 0),
            Err(TextureError::UnsupportedFormat {
                format: Format::Unknown,
                operation: "decode",
                ..
            })
        ));
    }

    #[test]
    fn unsupported_dxgi_surface_loads_and_saves_without_losing_bytes() {
        let mut dds = Dds::new_dxgi(NewDxgiParams {
            height: 4,
            width: 4,
            depth: None,
            format: Format::R8G8B8A8_UInt,
            mipmap_levels: None,
            array_layers: None,
            caps2: None,
            is_cubemap: false,
            resource_dimension: D3D10ResourceDimension::Texture2D,
            alpha_mode: AlphaMode::Unknown,
        })
        .unwrap();
        let payload = (0..dds.data.len())
            .map(|value| value as u8)
            .collect::<Vec<_>>();
        dds.data.copy_from_slice(&payload);

        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let original = input.into_inner();
        let mut texture = Texture::from_bytes(&original).unwrap();
        assert_eq!(texture.raw_format, 30);
        assert_eq!(texture.format, Format::Unknown);

        let decompress_error = texture.decompress().unwrap_err();
        assert!(matches!(
            decompress_error,
            TextureError::UnsupportedFormat {
                format: Format::R8G8B8A8_UInt,
                operation: "decompress",
                ..
            }
        ));

        let transform_error = texture.convert(Format::BC7_UNorm).unwrap_err();
        assert!(matches!(
            transform_error,
            TextureError::UnsupportedFormat {
                format: Format::R8G8B8A8_UInt,
                operation: "convert from",
                ..
            }
        ));
        assert!(transform_error.to_string().contains("R8G8B8A8_UInt"));

        let saved = texture.to_bytes().unwrap();
        assert_eq!(saved, original);
        let roundtrip = Texture::from_bytes(&saved).unwrap();
        assert_eq!(roundtrip.raw_format, 30);
        assert_eq!(roundtrip.data, texture.data);
    }

    #[test]
    fn dx10_metadata_preserves_alpha_mode_and_cube_arrays() {
        use image_dds::ddsfile::{AlphaMode, MiscFlag};

        let alpha_texture = Texture::create(TextureInfo {
            width: 8,
            height: 8,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            alpha_mode: AlphaMode::Opaque,
            ..TextureInfo::default()
        })
        .unwrap();
        let alpha_dds = alpha_texture.to_dds().unwrap();
        assert_eq!(
            alpha_dds.header10.as_ref().unwrap().alpha_mode,
            AlphaMode::Opaque
        );

        let cube_array = Texture::create(TextureInfo {
            width: 4,
            height: 4,
            depth: 1,
            array_size: 2,
            mip_levels: 1,
            format: Format::BC7_UNorm,
            is_cubemap: true,
            ..TextureInfo::default()
        })
        .unwrap();
        let cube_dds = cube_array.to_dds().unwrap();
        let header10 = cube_dds.header10.as_ref().unwrap();
        assert_eq!(header10.array_size, 2);
        assert!(header10.misc_flag.contains(MiscFlag::TEXTURECUBE));
        let cube_bytes = cube_array.to_bytes().unwrap();
        assert_eq!(Texture::from_bytes(&cube_bytes).unwrap().layers, 12);
    }

    #[test]
    fn bc7_conversion_preserves_single_channel_brightness() {
        let mut texture = Texture::create(TextureInfo {
            width: 16,
            height: 16,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        texture.data.fill(128);
        texture.convert(Format::BC7_UNorm).unwrap();
        let decoded = texture.mip_rgba8(0, 0).unwrap();
        assert!(decoded.chunks_exact(4).map(|pixel| pixel[0]).min().unwrap() >= 64);
    }

    #[test]
    fn generated_mips_use_complete_chain_and_retain_layers() {
        let mut texture = Texture::create(TextureInfo {
            width: 8,
            height: 4,
            depth: 1,
            array_size: 2,
            mip_levels: 1,
            format: Format::R8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        texture.generate_mipmaps().unwrap();
        assert_eq!(texture.mip_levels, 4);
        assert_eq!(texture.layers, 2);
        assert_eq!(texture.data.len(), 2 * (32 + 8 + 2 + 1));
    }

    #[test]
    fn resizing_array_layers_keeps_layer_data_separate() {
        let mut texture = Texture::create(TextureInfo {
            width: 4,
            height: 4,
            depth: 1,
            array_size: 2,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        for pixel in texture.data[..64].chunks_exact_mut(4) {
            pixel.copy_from_slice(&[255, 0, 0, 255]);
        }
        for pixel in texture.data[64..].chunks_exact_mut(4) {
            pixel.copy_from_slice(&[0, 0, 255, 255]);
        }

        texture.resize(2, 2).unwrap();

        assert_eq!(texture.data.len(), 2 * 2 * 2 * 4);
        assert!(texture.data[..16]
            .chunks_exact(4)
            .all(|pixel| pixel == [255, 0, 0, 255]));
        assert!(texture.data[16..]
            .chunks_exact(4)
            .all(|pixel| pixel == [0, 0, 255, 255]));
    }

    #[test]
    fn alpha_aware_box_filter_removes_hidden_color_bleed() {
        let mut straight = Texture::create(TextureInfo {
            width: 2,
            height: 2,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        straight.data.copy_from_slice(&[
            255, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255, 0, 0, 255, 0, 255,
        ]);

        let mut unweighted = Texture::create(TextureInfo {
            width: 2,
            height: 2,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        unweighted.data.copy_from_slice(&straight.data);
        unweighted.resize(1, 1).unwrap();
        straight.resize_with_alpha(1, 1, true).unwrap();

        assert_eq!(unweighted.data, [191, 64, 191, 64]);
        assert_eq!(straight.data, [0, 255, 0, 64]);
    }

    #[test]
    fn alpha_aware_resizer_handles_non_two_to_one_dimensions() {
        let pixels = [
            255, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255, 0, 0, 255, 0, 255, 255, 0,
            255, 0,
        ];
        let make_texture = || {
            let mut texture = Texture::create(TextureInfo {
                width: 3,
                height: 2,
                depth: 1,
                array_size: 1,
                mip_levels: 1,
                format: Format::R8G8B8A8_UNorm,
                ..TextureInfo::default()
            })
            .unwrap();
            texture.data.copy_from_slice(&pixels);
            texture
        };

        let mut straight = make_texture();
        let mut unweighted = make_texture();
        straight.resize_with_alpha(1, 1, true).unwrap();
        unweighted.resize(1, 1).unwrap();

        assert_eq!(&straight.data[..3], &[0, 255, 0]);
        assert!(straight.data[3] > 0);
        assert_ne!(&unweighted.data[..3], &straight.data[..3]);
    }
}
