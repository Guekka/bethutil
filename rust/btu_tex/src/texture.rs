use std::io::Cursor;
use std::path::Path;

use fast_image_resize::{
    images::{Image, ImageRef},
    FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer,
};
use image_dds::{
    ddsfile::{
        AlphaMode, Caps2, D3D10ResourceDimension, D3DFormat, DataFormat, Dds, FourCC, HeaderFlags,
        NewD3dParams, NewDxgiParams, PixelFormat, PixelFormatFlags,
    },
    ImageFormat, Surface,
};
use rayon::prelude::*;

#[cfg(test)]
use image_dds::ddsfile::DxgiFormat;

use crate::format::{Format, FormatExt};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextureError {
    #[default]
    Unknown,
    BadInput,
    MemoryAllocation,
    WriteFailure,
    ReadFailure,
}

pub type Result<T> = std::result::Result<T, TextureError>;

impl std::fmt::Display for TextureError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Unknown => "unknown texture error",
            Self::BadInput => "unsupported or invalid texture data",
            Self::MemoryAllocation => "texture memory allocation failed",
            Self::WriteFailure => "texture write failed",
            Self::ReadFailure => "texture read failed",
        })
    }
}

impl std::error::Error for TextureError {}

impl From<image_dds::error::SurfaceError> for TextureError {
    fn from(_: image_dds::error::SurfaceError) -> Self {
        Self::BadInput
    }
}

impl From<image_dds::CreateDdsError> for TextureError {
    fn from(_: image_dds::CreateDdsError) -> Self {
        Self::WriteFailure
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
    pub is_cubemap: u32,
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
            is_cubemap: 0,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct PreservedDdsHeader {
    bytes: Vec<u8>,
    info: TextureInfo,
    layers: u32,
    resource_dimension: D3D10ResourceDimension,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub layers: u32,
    pub mip_levels: u32,
    pub format: Format,
    pub alpha_mode: AlphaMode,
    pub is_cubemap: bool,
    pub data: Vec<u8>,
    resource_dimension: D3D10ResourceDimension,
    preserved_dds_header: Option<PreservedDdsHeader>,
}

impl PreservedDdsHeader {
    fn matches(&self, texture: &Texture) -> bool {
        self.info == texture.info()
            && self.layers == texture.layers
            && self.resource_dimension == texture.resource_dimension
    }
}

impl Texture {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let bytes = std::fs::read(path).map_err(|_| TextureError::ReadFailure)?;
        Self::from_bytes(&bytes)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let bytes = self.to_bytes()?;
        std::fs::write(path, bytes).map_err(|_| TextureError::WriteFailure)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.starts_with(b"DDS ") {
            let dds = Dds::read(&mut Cursor::new(bytes)).map_err(|_| TextureError::ReadFailure)?;
            return Self::from_dds(dds, bytes);
        }

        let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Tga)
            .map_err(|_| TextureError::ReadFailure)?
            .to_rgba8();
        Ok(Self {
            width: image.width(),
            height: image.height(),
            depth: 1,
            layers: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            alpha_mode: AlphaMode::Unknown,
            is_cubemap: false,
            data: image.into_raw(),
            resource_dimension: D3D10ResourceDimension::Texture2D,
            preserved_dds_header: None,
        })
    }

    fn from_dds(dds: Dds, bytes: &[u8]) -> Result<Self> {
        let width = dds.get_width();
        let height = dds.get_height();
        let depth = dds.get_depth();
        let mip_levels = dds.get_num_mipmap_levels();
        validate_layout(width, height, depth, mip_levels)?;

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
        let dds_format = legacy_format
            .and_then(legacy_d3d_format)
            .or_else(|| dds.get_dxgi_format().and_then(Format::from_dxgi))
            .or_else(|| legacy_luminance_format(&dds));
        let header_len = if dds.header10.is_some() { 148 } else { 128 };
        let raw_header = bytes.get(..header_len).ok_or(TextureError::ReadFailure)?;
        let mut preserved_header =
            (legacy_format == Some(D3DFormat::DXT3)).then(|| raw_header.to_vec());
        let mut decoded_data = None;

        let (width, height, depth, layers, mip_levels, format) = match surface {
            Ok(surface) => {
                let format = if surface.image_format == ImageFormat::Bgr8Unorm {
                    // DirectXTex expands legacy 24-bit RGB DDS data when it
                    // loads it. Normalize it the same way so it can continue
                    // through the ordinary RGBA and BCn processing paths.
                    decoded_data = Some(decode_bgr8_mip_slices(&surface)?);
                    Format::R8G8B8A8_UNorm
                } else {
                    dds_format
                        .filter(|format| *format != Format::Unknown)
                        .or_else(|| Format::from_image_format(surface.image_format))
                        .unwrap_or(Format::Unknown)
                };
                if format.image_format().is_none() {
                    preserved_header.get_or_insert_with(|| raw_header.to_vec());
                }
                (
                    surface.width,
                    surface.height,
                    surface.depth,
                    surface.layers,
                    surface.mipmaps,
                    format,
                )
            }
            Err(_) => {
                // Preserve the original header for unsupported layouts and
                // formats image_dds cannot read as a Surface. A recognized
                // format can still be processed if its ImageFormat is known.
                let format = dds_format.unwrap_or(Format::Unknown);
                preserved_header.get_or_insert_with(|| raw_header.to_vec());
                let array_layers = dds.get_num_array_layers().max(1);
                let layers = if is_cubemap && dds.header10.is_some() {
                    array_layers.saturating_mul(6)
                } else {
                    array_layers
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
        let data = decoded_data.unwrap_or(dds.data);

        let mut texture = Self {
            width,
            height,
            depth,
            layers,
            mip_levels,
            format,
            alpha_mode,
            is_cubemap,
            data,
            resource_dimension,
            preserved_dds_header: None,
        };
        if let Some(bytes) = preserved_header {
            texture.preserved_dds_header = Some(PreservedDdsHeader {
                bytes,
                info: texture.info(),
                layers: texture.layers,
                resource_dimension: texture.resource_dimension,
            });
        }
        Ok(texture)
    }

    pub fn create(info: TextureInfo) -> Result<Self> {
        if info.width == 0 || info.height == 0 || info.depth == 0 || info.array_size == 0 {
            return Err(TextureError::BadInput);
        }
        let format = info.format;
        let image_format = format.image_format().ok_or(TextureError::BadInput)?;
        let layers = info
            .array_size
            .checked_mul(if info.is_cubemap != 0 { 6 } else { 1 })
            .ok_or(TextureError::BadInput)?;
        let mip_levels = info.mip_levels.max(1);
        validate_layout(info.width, info.height, info.depth, mip_levels)?;
        let layer_size = (0..mip_levels).try_fold(0usize, |size, mip| {
            let width = mip_dimension(info.width, mip);
            let height = mip_dimension(info.height, mip);
            let depth = mip_dimension(info.depth, mip);
            let mip_size = image_data_size(image_format, width, height, depth)
                .ok_or(TextureError::BadInput)?;
            size.checked_add(mip_size).ok_or(TextureError::BadInput)
        })?;
        let total_size = layer_size
            .checked_mul(usize::try_from(layers).map_err(|_| TextureError::BadInput)?)
            .ok_or(TextureError::BadInput)?;
        let data = vec![0; total_size];

        Ok(Self {
            width: info.width,
            height: info.height,
            depth: info.depth,
            layers,
            mip_levels,
            format,
            alpha_mode: info.alpha_mode,
            is_cubemap: info.is_cubemap != 0,
            data,
            resource_dimension: if info.depth > 1 {
                D3D10ResourceDimension::Texture3D
            } else {
                D3D10ResourceDimension::Texture2D
            },
            preserved_dds_header: None,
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
            format: self.format,
            alpha_mode: self.alpha_mode,
            is_cubemap: u32::from(self.is_cubemap),
        }
    }

    fn set_format(&mut self, format: Format) {
        self.format = format;
        self.preserved_dds_header = None;
    }

    fn preserved_header(&self) -> Option<&[u8]> {
        self.preserved_dds_header
            .as_ref()
            .filter(|header| header.matches(self))
            .map(|header| header.bytes.as_slice())
    }

    fn as_surface(&self) -> Result<Surface<&[u8]>> {
        Ok(Surface {
            width: self.width,
            height: self.height,
            depth: self.depth,
            layers: self.layers,
            mipmaps: self.mip_levels,
            image_format: self.format.image_format().ok_or(TextureError::BadInput)?,
            data: &self.data,
        })
    }

    fn rgba8_surface(&self) -> Result<image_dds::SurfaceRgba8<Vec<u8>>> {
        if self.depth == 1 {
            return self.as_surface()?.decode_rgba8().map_err(Into::into);
        }

        let mut data = Vec::new();
        for layer in 0..self.layers {
            for mip in 0..self.mip_levels {
                data.extend_from_slice(&self.mip_rgba8(layer, mip)?);
            }
        }
        Ok(image_dds::SurfaceRgba8 {
            width: self.width,
            height: self.height,
            depth: self.depth,
            layers: self.layers,
            mipmaps: self.mip_levels,
            data,
        })
    }

    fn mip_surface(&self, layer: u32, mip: u32) -> Result<Surface<&[u8]>> {
        if layer >= self.layers || mip >= self.mip_levels {
            return Err(TextureError::BadInput);
        }
        Ok(Surface {
            width: mip_dimension(self.width, mip),
            height: mip_dimension(self.height, mip),
            depth: mip_dimension(self.depth, mip),
            layers: 1,
            mipmaps: 1,
            image_format: self.format.image_format().ok_or(TextureError::BadInput)?,
            data: self.mip_data(layer, mip)?,
        })
    }

    pub fn mip_data(&self, layer: u32, mip: u32) -> Result<&[u8]> {
        validate_layout(self.width, self.height, self.depth, self.mip_levels)?;
        if layer >= self.layers || mip >= self.mip_levels {
            return Err(TextureError::BadInput);
        }
        let image_format = self.format.image_format().ok_or(TextureError::BadInput)?;
        let mut layer_size = 0usize;
        let mut mip_offset = 0usize;
        let mut size = 0usize;
        for level in 0..self.mip_levels {
            let level_size = image_data_size(
                image_format,
                mip_dimension(self.width, level),
                mip_dimension(self.height, level),
                mip_dimension(self.depth, level),
            )
            .ok_or(TextureError::BadInput)?;
            layer_size = layer_size
                .checked_add(level_size)
                .ok_or(TextureError::BadInput)?;
            if level < mip {
                mip_offset = mip_offset
                    .checked_add(level_size)
                    .ok_or(TextureError::BadInput)?;
            } else if level == mip {
                size = level_size;
            }
        }
        let offset = (layer as usize)
            .checked_mul(layer_size)
            .and_then(|layer_offset| layer_offset.checked_add(mip_offset))
            .ok_or(TextureError::BadInput)?;
        self.data
            .get(offset..offset.checked_add(size).ok_or(TextureError::BadInput)?)
            .ok_or(TextureError::BadInput)
    }

    pub fn mip_rgba8(&self, layer: u32, mip: u32) -> Result<Vec<u8>> {
        Ok(self.mip_surface(layer, mip)?.decode_rgba8()?.data)
    }

    pub fn to_dds(&self) -> Result<Dds> {
        validate_layout(self.width, self.height, self.depth, self.mip_levels)?;
        if let Some(header) = self.preserved_header() {
            let mut dds =
                Dds::read(&mut Cursor::new(header)).map_err(|_| TextureError::WriteFailure)?;
            dds.data.clone_from(&self.data);
            return Ok(dds);
        }

        let mipmap_levels = (self.mip_levels > 1).then_some(self.mip_levels);
        let caps2 = self
            .is_cubemap
            .then_some(Caps2::CUBEMAP | Caps2::CUBEMAP_ALLFACES);

        if self.is_cubemap && (self.depth != 1 || self.layers % 6 != 0) {
            return Err(TextureError::BadInput);
        }

        let can_use_legacy_header = self.alpha_mode == AlphaMode::Unknown
            && self.resource_dimension != D3D10ResourceDimension::Texture1D
            && ((!self.is_cubemap && self.layers == 1) || (self.is_cubemap && self.layers == 6));
        let legacy_format = can_use_legacy_header
            .then(|| legacy_dds_format(self.format))
            .flatten();

        let mut dds = if let Some(format) = legacy_format {
            Dds::new_d3d(NewD3dParams {
                height: self.height,
                width: self.width,
                depth: (self.depth > 1).then_some(self.depth),
                format,
                mipmap_levels,
                caps2,
            })
            .map_err(|_| TextureError::WriteFailure)?
        } else {
            let format = self.format.to_dxgi().ok_or(TextureError::BadInput)?;
            Dds::new_dxgi(NewDxgiParams {
                height: self.height,
                width: self.width,
                depth: (self.depth > 1).then_some(self.depth),
                format,
                mipmap_levels,
                array_layers: (self.layers > 1).then_some(self.layers),
                caps2,
                is_cubemap: self.is_cubemap,
                resource_dimension: self.resource_dimension,
                alpha_mode: self.alpha_mode,
            })
            .map_err(|_| TextureError::WriteFailure)?
        };

        if legacy_format.is_some() {
            set_legacy_pixel_format(&mut dds, self.format);
        }
        dds.data.clone_from(&self.data);
        if let Some(header) = dds.header10.as_mut() {
            header.alpha_mode = self.alpha_mode;
            header.resource_dimension = self.resource_dimension;
        }
        Ok(dds)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        validate_layout(self.width, self.height, self.depth, self.mip_levels)?;
        if let Some(header) = self.preserved_header() {
            let size = header
                .len()
                .checked_add(self.data.len())
                .ok_or(TextureError::BadInput)?;
            let mut bytes = Vec::with_capacity(size);
            bytes.extend_from_slice(header);
            bytes.extend_from_slice(&self.data);
            return Ok(bytes);
        }

        let dds = self.to_dds()?;
        let mut cursor = Cursor::new(Vec::new());
        dds.write(&mut cursor)
            .map_err(|_| TextureError::WriteFailure)?;
        let mut bytes = cursor.into_inner();
        if bytes.len() < 32 {
            return Err(TextureError::WriteFailure);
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
        if self.format == Format::Unknown {
            return Err(TextureError::BadInput);
        }
        if !self.format.has_alpha() || self.alpha_mode == AlphaMode::Opaque {
            return Ok(true);
        }
        if self.format == Format::A8_UNorm {
            return Ok(self.data.iter().all(|alpha| *alpha == 255));
        }
        Ok(self
            .rgba8_surface()?
            .data
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 255))
    }

    pub(crate) fn alpha_all_opaque_at_mip(&self, mip: u32) -> Result<bool> {
        if self.format == Format::Unknown || mip >= self.mip_levels {
            return Err(TextureError::BadInput);
        }
        if !self.format.has_alpha() || self.alpha_mode == AlphaMode::Opaque {
            return Ok(true);
        }
        if self.format == Format::A8_UNorm {
            for layer in 0..self.layers {
                if !self.mip_data(layer, mip)?.iter().all(|alpha| *alpha == 255) {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        for layer in 0..self.layers {
            if !self
                .mip_rgba8(layer, mip)?
                .chunks_exact(4)
                .all(|pixel| pixel[3] == 255)
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn decompress(&mut self) -> Result<()> {
        if !self.format.is_compressed() {
            return Err(TextureError::BadInput);
        }
        let surface = self.rgba8_surface()?;
        match self.format {
            Format::BC4_Typeless | Format::BC4_UNorm => {
                self.data = surface.data.chunks_exact(4).map(|p| p[0]).collect();
                self.set_format(Format::R8_UNorm);
            }
            Format::BC5_Typeless | Format::BC5_UNorm => {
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
        Ok(())
    }

    pub fn make_transparent_alpha(&mut self) -> Result<()> {
        if !self.format.has_alpha() {
            return Err(TextureError::BadInput);
        }
        if self.format == Format::A8_UNorm {
            self.data.fill(0);
            self.set_format(Format::A8_UNorm);
        } else {
            let mut surface = self.rgba8_surface()?;
            for pixel in surface.data.chunks_exact_mut(4) {
                pixel[3] = 0;
            }
            self.data = surface.data;
            self.set_format(Format::R8G8B8A8_UNorm);
        }
        if self.alpha_mode != AlphaMode::Unknown {
            self.alpha_mode = AlphaMode::Straight;
        }
        Ok(())
    }

    pub fn convert(&mut self, target: Format) -> Result<()> {
        if self.format == target {
            return Ok(());
        }

        if target.is_compressed() {
            if self.width < 4 || self.height < 4 {
                return Err(TextureError::BadInput);
            }
            self.data = crate::texture_compressor_backend::encode_texture(self, target)?;
            self.set_format(target);
            return Ok(());
        }

        target.image_format().ok_or(TextureError::BadInput)?;
        let rgba = self.rgba8_surface()?;
        self.data = encode_uncompressed(target, &rgba.data)?;
        self.set_format(target);
        Ok(())
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 || self.depth != 1 {
            return Err(TextureError::BadInput);
        }
        if self.format.is_compressed() {
            self.decompress()?;
        }
        if self.pixel_type().is_none() {
            let rgba = self.rgba8_surface()?;
            self.data = rgba.data;
            self.set_format(Format::R8G8B8A8_UNorm);
        }

        let pixel_type = self.pixel_type().ok_or(TextureError::BadInput)?;
        let mut data = Vec::new();
        let mut resizer = Resizer::new();
        for layer in 0..self.layers {
            let source = self.mip_data(layer, 0)?;
            data.extend(resize_image(
                self.width,
                self.height,
                width,
                height,
                &source,
                pixel_type,
                self.format,
                &mut resizer,
            )?);
        }
        self.width = width;
        self.height = height;
        self.mip_levels = 1;
        self.data = data;
        self.preserved_dds_header = None;
        if height != 1 && self.resource_dimension == D3D10ResourceDimension::Texture1D {
            self.resource_dimension = D3D10ResourceDimension::Texture2D;
        }
        Ok(())
    }

    pub fn generate_mipmaps(&mut self) -> Result<()> {
        if self.depth != 1 {
            return Err(TextureError::BadInput);
        }
        if self.format.is_compressed() {
            self.decompress()?;
        }
        if self.pixel_type().is_none() {
            let rgba = self.rgba8_surface()?;
            self.data = rgba.data;
            self.set_format(Format::R8G8B8A8_UNorm);
        }

        let pixel_type = self.pixel_type().ok_or(TextureError::BadInput)?;
        let mip_levels = mip_count(self.width.max(self.height));
        let mut data = Vec::new();
        let mut resizer = Resizer::new();
        for layer in 0..self.layers {
            let mut width = self.width;
            let mut height = self.height;
            let mut mip = self.mip_data(layer, 0)?.to_vec();
            data.extend_from_slice(&mip);
            for _level in 1..mip_levels {
                let next_width = (width / 2).max(1);
                let next_height = (height / 2).max(1);
                mip = resize_image(
                    width,
                    height,
                    next_width,
                    next_height,
                    &mip,
                    pixel_type,
                    self.format,
                    &mut resizer,
                )?;
                data.extend_from_slice(&mip);
                width = next_width;
                height = next_height;
            }
        }
        self.mip_levels = mip_levels;
        self.data = data;
        self.preserved_dds_header = None;
        Ok(())
    }

    fn pixel_type(&self) -> Option<PixelType> {
        match self.format {
            Format::R8_Typeless | Format::R8_UNorm | Format::R8_SNorm => Some(PixelType::U8),
            Format::R8G8_Typeless | Format::R8G8_UNorm | Format::R8G8_SNorm => {
                Some(PixelType::U8x2)
            }
            Format::R8G8B8A8_Typeless
            | Format::R8G8B8A8_UNorm
            | Format::R8G8B8A8_UNorm_sRGB
            | Format::R8G8B8A8_SNorm
            | Format::B8G8R8A8_Typeless
            | Format::B8G8R8A8_UNorm
            | Format::B8G8R8A8_UNorm_sRGB => Some(PixelType::U8x4),
            Format::R32_Typeless | Format::R32_Float => Some(PixelType::F32),
            Format::R32G32_Typeless | Format::R32G32_Float => Some(PixelType::F32x2),
            Format::R32G32B32_Typeless | Format::R32G32B32_Float => Some(PixelType::F32x3),
            Format::R32G32B32A32_Typeless | Format::R32G32B32A32_Float => Some(PixelType::F32x4),
            _ => None,
        }
    }
}

pub fn mip_dimension(value: u32, level: u32) -> u32 {
    value.checked_shr(level).unwrap_or(0).max(1)
}

pub fn mip_count(max_dimension: u32) -> u32 {
    u32::BITS - max_dimension.max(1).leading_zeros()
}

fn validate_layout(width: u32, height: u32, depth: u32, mip_levels: u32) -> Result<()> {
    if width == 0
        || height == 0
        || depth == 0
        || mip_levels == 0
        || mip_levels > mip_count(width.max(height).max(depth))
    {
        return Err(TextureError::BadInput);
    }
    Ok(())
}

fn legacy_d3d_format(format: D3DFormat) -> Option<Format> {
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
        D3DFormat::DXT2 => return None,
        D3DFormat::DXT3 => Format::BC2_UNorm,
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

fn legacy_luminance_format(dds: &Dds) -> Option<Format> {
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

    let dxgi_format = Format::from_image_format(format)?.to_dxgi()?;
    if let Some(block_size) = dxgi_format.get_block_size() {
        return width
            .div_ceil(4)
            .max(1)
            .checked_mul(height.div_ceil(4).max(1))?
            .checked_mul(depth)?
            .checked_mul(block_size as usize);
    }

    let row_bits = width.checked_mul(usize::from(dxgi_format.get_bits_per_pixel()?))?;
    row_bits
        .checked_add(7)?
        .checked_div(8)?
        .checked_mul(height)?
        .checked_mul(depth)
}

fn decode_bgr8_mip_slices(surface: &Surface<&[u8]>) -> Result<Vec<u8>> {
    let mut rgba = Vec::new();
    for layer in 0..surface.layers {
        for mip in 0..surface.mipmaps {
            let width = mip_dimension(surface.width, mip);
            let height = mip_dimension(surface.height, mip);
            for depth_level in 0..mip_dimension(surface.depth, mip) {
                let data = surface
                    .get(layer, depth_level, mip)
                    .ok_or(TextureError::ReadFailure)?;
                let mip_slice = Surface {
                    width,
                    height,
                    depth: 1,
                    layers: 1,
                    mipmaps: 1,
                    image_format: surface.image_format,
                    data,
                };
                rgba.extend(
                    mip_slice
                        .decode_rgba8()
                        .map_err(|_| TextureError::ReadFailure)?
                        .data,
                );
            }
        }
    }
    Ok(rgba)
}

fn resize_image(
    source_width: u32,
    source_height: u32,
    target_width: u32,
    target_height: u32,
    source_data: &[u8],
    pixel_type: PixelType,
    format: Format,
    resizer: &mut Resizer,
) -> Result<Vec<u8>> {
    if let Some(channels) = snorm_channels(format) {
        return resize_snorm(
            source_width,
            source_height,
            target_width,
            target_height,
            source_data,
            channels,
            resizer,
        );
    }

    // Fuse the two box-filter axes for exact 2x unorm downsizes.
    if u64::from(source_width) == u64::from(target_width) * 2
        && u64::from(source_height) == u64::from(target_height) * 2
    {
        if let Some(channels) = exact_2x_box_channels(format) {
            return resize_box_2x(
                source_width,
                source_height,
                target_width,
                target_height,
                source_data,
                channels,
            );
        }
    }

    let source = ImageRef::new(source_width, source_height, source_data, pixel_type)
        .map_err(|_| TextureError::BadInput)?;
    let mut target = Image::new(target_width, target_height, pixel_type);
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::Box))
        .use_alpha(false);
    resizer
        .resize(&source, &mut target, &options)
        .map_err(|_| TextureError::BadInput)?;
    Ok(target.into_vec())
}

fn snorm_channels(format: Format) -> Option<usize> {
    match format {
        Format::R8_SNorm => Some(1),
        Format::R8G8_SNorm => Some(2),
        Format::R8G8B8A8_SNorm => Some(4),
        _ => None,
    }
}

fn resize_snorm(
    source_width: u32,
    source_height: u32,
    target_width: u32,
    target_height: u32,
    source_data: &[u8],
    channels: usize,
    resizer: &mut Resizer,
) -> Result<Vec<u8>> {
    let (pixel_type, pixel_bytes) = match channels {
        1 => (PixelType::F32, 4),
        2 => (PixelType::F32x2, 8),
        4 => (PixelType::F32x4, 16),
        _ => return Err(TextureError::BadInput),
    };
    let float_source_len = source_data
        .len()
        .checked_mul(4)
        .ok_or(TextureError::BadInput)?;
    let mut float_source = Vec::new();
    float_source
        .try_reserve_exact(float_source_len)
        .map_err(|_| TextureError::MemoryAllocation)?;
    for &byte in source_data {
        let value = f32::from((byte as i8).max(-127)) / 127.0;
        float_source.extend_from_slice(&value.to_ne_bytes());
    }

    let float_target_len = (target_width as usize)
        .checked_mul(target_height as usize)
        .and_then(|pixels| pixels.checked_mul(pixel_bytes))
        .ok_or(TextureError::BadInput)?;
    let mut float_target = Vec::new();
    float_target
        .try_reserve_exact(float_target_len)
        .map_err(|_| TextureError::MemoryAllocation)?;
    float_target.resize(float_target_len, 0);

    let source = ImageRef::new(source_width, source_height, &float_source, pixel_type)
        .map_err(|_| TextureError::BadInput)?;
    let mut target =
        Image::from_slice_u8(target_width, target_height, &mut float_target, pixel_type)
            .map_err(|_| TextureError::BadInput)?;
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::Box))
        .use_alpha(false);
    resizer
        .resize(&source, &mut target, &options)
        .map_err(|_| TextureError::BadInput)?;
    drop(target);

    let mut output = Vec::new();
    output
        .try_reserve_exact(float_target_len / 4)
        .map_err(|_| TextureError::MemoryAllocation)?;
    for bytes in float_target.chunks_exact(4) {
        let value = f32::from_ne_bytes(bytes.try_into().map_err(|_| TextureError::BadInput)?);
        output.push((value.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8);
    }
    Ok(output)
}

fn exact_2x_box_channels(format: Format) -> Option<usize> {
    match format {
        Format::R8_UNorm => Some(1),
        Format::R8G8_UNorm => Some(2),
        Format::R8G8B8A8_UNorm | Format::B8G8R8A8_UNorm => Some(4),
        _ => None,
    }
}

fn resize_box_2x(
    source_width: u32,
    source_height: u32,
    target_width: u32,
    target_height: u32,
    source_data: &[u8],
    channels: usize,
) -> Result<Vec<u8>> {
    const ROWS_PER_TASK: usize = 8;

    let source_stride = (source_width as usize)
        .checked_mul(channels)
        .ok_or(TextureError::BadInput)?;
    let target_stride = (target_width as usize)
        .checked_mul(channels)
        .ok_or(TextureError::BadInput)?;
    let source_len = source_stride
        .checked_mul(source_height as usize)
        .ok_or(TextureError::BadInput)?;
    let target_len = target_stride
        .checked_mul(target_height as usize)
        .ok_or(TextureError::BadInput)?;
    if source_data.len() != source_len {
        return Err(TextureError::BadInput);
    }

    let mut target_data = vec![0; target_len];
    target_data
        .par_chunks_mut(target_stride.saturating_mul(ROWS_PER_TASK))
        .enumerate()
        .for_each(|(chunk_index, target_chunk)| {
            let first_target_row = chunk_index * ROWS_PER_TASK;
            for (row_offset, target_row) in target_chunk.chunks_exact_mut(target_stride).enumerate()
            {
                let source_row = (first_target_row + row_offset) * 2;
                let top = source_row * source_stride;
                let bottom = top + source_stride;
                for x in 0..target_width as usize {
                    let source_x = x * channels * 2;
                    let target_x = x * channels;
                    for channel in 0..channels {
                        let sum = source_data[top + source_x + channel] as u16
                            + source_data[top + source_x + channels + channel] as u16
                            + source_data[bottom + source_x + channel] as u16
                            + source_data[bottom + source_x + channels + channel] as u16;
                        target_row[target_x + channel] = ((sum + 2) / 4) as u8;
                    }
                }
            }
        });
    Ok(target_data)
}

fn encode_uncompressed(target: Format, rgba: &[u8]) -> Result<Vec<u8>> {
    let pixels = rgba.chunks_exact(4);
    let mut output = Vec::with_capacity(rgba.len());
    match target {
        Format::R8_UNorm => {
            output.extend(pixels.map(|pixel| pixel[0]));
        }
        Format::R8_SNorm => {
            output.extend(pixels.map(|pixel| unorm_to_snorm(pixel[0])));
        }
        Format::R8G8_UNorm => {
            for pixel in pixels {
                output.extend_from_slice(&pixel[..2]);
            }
        }
        Format::R8G8_SNorm => {
            for pixel in pixels {
                output.extend(pixel[..2].iter().copied().map(unorm_to_snorm));
            }
        }
        Format::R8G8B8A8_UNorm | Format::R8G8B8A8_UNorm_sRGB => {
            output.extend_from_slice(rgba);
        }
        Format::R8G8B8A8_SNorm => {
            output.extend(rgba.iter().copied().map(unorm_to_snorm));
        }
        Format::B8G8R8A8_UNorm | Format::B8G8R8A8_UNorm_sRGB => {
            for pixel in pixels {
                output.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
        _ => return Err(TextureError::BadInput),
    }
    Ok(output)
}

fn unorm_to_snorm(value: u8) -> u8 {
    let scaled = (u16::from(value) * 254 + 127) / 255;
    (scaled as i16 - 127) as i8 as u8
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

fn set_legacy_pixel_format(dds: &mut Dds, format: Format) {
    use Format as F;
    match format {
        F::R8_UNorm => {
            dds.header.spf.flags = PixelFormatFlags::LUMINANCE;
        }
        F::BC4_UNorm | F::BC5_UNorm => {
            let fourcc = match format {
                F::BC4_UNorm => FourCC::BC4_UNORM,
                F::BC5_UNorm => FourCC::ATI2,
                _ => unreachable!(),
            };
            dds.header.spf = PixelFormat {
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
        return Err(TextureError::BadInput);
    }

    let mut total_mse = 0.0f64;
    let subresources = (lhs.layers * lhs.mip_levels) as f64;
    for layer in 0..lhs.layers {
        for mip in 0..lhs.mip_levels {
            let left = lhs.mip_rgba8(layer, mip)?;
            let right = rhs.mip_rgba8(layer, mip)?;
            if left.len() != right.len() || left.is_empty() {
                return Err(TextureError::BadInput);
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
    fn dx10_one_dimensional_resource_dimension_roundtrips() {
        let mut dds = Dds::new_dxgi(NewDxgiParams {
            height: 1,
            width: 16,
            depth: None,
            format: DxgiFormat::R8G8B8A8_UNorm,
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
    fn resizing_and_regenerating_mips_rebuild_cached_typeless_headers() {
        let mut dds = Dds::new_dxgi(NewDxgiParams {
            height: 8,
            width: 8,
            depth: None,
            format: DxgiFormat::R8G8B8A8_Typeless,
            mipmap_levels: None,
            array_layers: None,
            caps2: None,
            is_cubemap: false,
            resource_dimension: D3D10ResourceDimension::Texture2D,
            alpha_mode: AlphaMode::Unknown,
        })
        .unwrap();
        dds.data.fill(255);
        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let original = input.into_inner();

        let mut resized = Texture::from_bytes(&original).unwrap();
        assert_eq!(resized.format, Format::R8G8B8A8_Typeless);
        resized.resize(4, 4).unwrap();
        let resized_bytes = resized.to_bytes().unwrap();
        let resized_roundtrip = Texture::from_bytes(&resized_bytes).unwrap();
        assert_eq!((resized_roundtrip.width, resized_roundtrip.height), (4, 4));
        assert_eq!(resized_roundtrip.data.len(), 4 * 4 * 4);
        assert_eq!(resized_roundtrip.format, Format::R8G8B8A8_Typeless);

        let mut regenerated = Texture::from_bytes(&original).unwrap();
        regenerated.generate_mipmaps().unwrap();
        let regenerated_bytes = regenerated.to_bytes().unwrap();
        let regenerated_roundtrip = Texture::from_bytes(&regenerated_bytes).unwrap();
        assert_eq!(regenerated_roundtrip.mip_levels, 4);
        assert_eq!(regenerated_roundtrip.data.len(), 340);
        assert_eq!(regenerated_roundtrip.format, Format::R8G8B8A8_Typeless);
    }

    #[test]
    fn rejects_mip_counts_beyond_the_dimensions() {
        let dds = Dds::new_dxgi(NewDxgiParams {
            height: 8,
            width: 8,
            depth: None,
            format: DxgiFormat::R8G8B8A8_UNorm,
            mipmap_levels: None,
            array_layers: None,
            caps2: None,
            is_cubemap: false,
            resource_dimension: D3D10ResourceDimension::Texture2D,
            alpha_mode: AlphaMode::Unknown,
        })
        .unwrap();
        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let mut bytes = input.into_inner();
        let flags =
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()) | HeaderFlags::MIPMAPCOUNT.bits();
        bytes[8..12].copy_from_slice(&flags.to_le_bytes());
        bytes[28..32].copy_from_slice(&33u32.to_le_bytes());
        assert!(Texture::from_bytes(&bytes).is_err());

        let mut texture = Texture::create(TextureInfo {
            width: 8,
            height: 8,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        texture.mip_levels = 33;
        assert_eq!(texture.mip_rgba8(0, 0), Err(TextureError::BadInput));
    }

    #[test]
    fn unorm_to_snorm_maps_the_full_normalized_range() {
        let pixels = [[0, 127, 128, 255], [255, 128, 0, 127], [128, 0, 255, 127]];
        let cases = [
            (Format::R8_SNorm, vec![0x81, 0x7f, 0x00]),
            (Format::R8G8_SNorm, vec![0x81, 0x00, 0x7f, 0x00, 0x00, 0x81]),
            (
                Format::R8G8B8A8_SNorm,
                vec![
                    0x81, 0x00, 0x00, 0x7f, 0x7f, 0x00, 0x81, 0x00, 0x00, 0x81, 0x7f, 0x00,
                ],
            ),
        ];

        for (format, expected) in cases {
            let mut texture = Texture::create(TextureInfo {
                width: pixels.len() as u32,
                height: 1,
                depth: 1,
                array_size: 1,
                mip_levels: 1,
                format: Format::R8G8B8A8_UNorm,
                ..TextureInfo::default()
            })
            .unwrap();
            for (pixel, source) in texture.data.chunks_exact_mut(4).zip(pixels) {
                pixel.copy_from_slice(&source);
            }

            texture.convert(format).unwrap();

            assert_eq!(texture.data, expected, "{format:?}");
        }
    }

    #[test]
    fn resizing_snorm_filters_signed_values() {
        for (format, channels) in [
            (Format::R8_SNorm, 1),
            (Format::R8G8_SNorm, 2),
            (Format::R8G8B8A8_SNorm, 4),
        ] {
            let mut texture = Texture::create(TextureInfo {
                width: 4,
                height: 4,
                depth: 1,
                array_size: 1,
                mip_levels: 1,
                format,
                ..TextureInfo::default()
            })
            .unwrap();
            for (index, pixel) in texture.data.chunks_exact_mut(channels).enumerate() {
                pixel.fill(if index % 2 == 0 { (-127i8) as u8 } else { 127 });
            }

            texture.resize(2, 2).unwrap();

            assert_eq!(texture.format, format);
            assert!(texture.data.iter().all(|value| *value as i8 == 0));
        }
    }

    #[test]
    fn volume_mips_decode_and_convert_in_mip_major_order() {
        let mut texture = Texture::create(TextureInfo {
            width: 8,
            height: 8,
            depth: 4,
            array_size: 1,
            mip_levels: 3,
            format: Format::R8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        texture.data[..256].fill(32);
        texture.data[256..288].fill(96);
        texture.data[288..].fill(160);

        for (mip, value, expected_size) in [(0, 32, 8 * 8 * 4), (1, 96, 4 * 4 * 2), (2, 160, 2 * 2)]
        {
            assert_eq!(texture.mip_data(0, mip).unwrap().len(), expected_size);
            let decoded = texture.mip_rgba8(0, mip).unwrap();
            assert_eq!(decoded.len(), expected_size * 4);
            assert!(decoded
                .chunks_exact(4)
                .all(|pixel| pixel[0] == value && pixel[3] == 255));
        }

        texture.convert(Format::BC4_UNorm).unwrap();
        texture.decompress().unwrap();
        assert_eq!(texture.format, Format::R8_UNorm);
        assert_eq!(texture.data.len(), 256 + 32 + 4);
        for (mip, value) in [(0, 32), (1, 96), (2, 160)] {
            let decoded = texture.mip_rgba8(0, mip).unwrap();
            assert!(decoded
                .chunks_exact(4)
                .all(|pixel| pixel[0].abs_diff(value) <= 4));
        }
    }

    #[test]
    fn transparent_alpha_updates_dds_alpha_mode() {
        let mut texture = Texture::create(TextureInfo {
            width: 4,
            height: 4,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            alpha_mode: AlphaMode::Opaque,
            ..TextureInfo::default()
        })
        .unwrap();
        texture.data.fill(255);

        texture.make_transparent_alpha().unwrap();

        assert_eq!(texture.alpha_mode, AlphaMode::Straight);
        let saved = texture.to_bytes().unwrap();
        let loaded = Texture::from_bytes(&saved).unwrap();
        assert_eq!(loaded.alpha_mode, AlphaMode::Straight);
        assert!(!loaded.alpha_all_opaque().unwrap());
        assert!(loaded
            .mip_rgba8(0, 0)
            .unwrap()
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 0));
    }

    #[test]
    fn transparent_alpha_keeps_unknown_mode_and_legacy_header() {
        let mut texture = Texture::create(TextureInfo {
            width: 4,
            height: 4,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8G8B8A8_UNorm,
            ..TextureInfo::default()
        })
        .unwrap();
        texture.data.fill(255);

        texture.make_transparent_alpha().unwrap();

        assert_eq!(texture.alpha_mode, AlphaMode::Unknown);
        let saved = texture.to_bytes().unwrap();
        let dds = Dds::read(&mut Cursor::new(&saved)).unwrap();
        assert!(dds.header10.is_none());

        let loaded = Texture::from_bytes(&saved).unwrap();
        assert_eq!(loaded.alpha_mode, AlphaMode::Unknown);
        assert!(!loaded.alpha_all_opaque().unwrap());
    }

    #[test]
    fn failed_transparent_alpha_keeps_original_metadata() {
        let mut dds = Dds::new_dxgi(NewDxgiParams {
            height: 4,
            width: 4,
            depth: None,
            format: DxgiFormat::R8G8B8A8_UNorm,
            mipmap_levels: None,
            array_layers: None,
            caps2: None,
            is_cubemap: false,
            resource_dimension: D3D10ResourceDimension::Texture2D,
            alpha_mode: AlphaMode::Opaque,
        })
        .unwrap();
        dds.data.truncate(4);
        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let mut texture = Texture::from_bytes(&input.into_inner()).unwrap();

        assert_eq!(
            texture.make_transparent_alpha(),
            Err(TextureError::BadInput)
        );
        assert_eq!(texture.alpha_mode, AlphaMode::Opaque);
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
        assert_eq!(texture.data, [0x30, 0x20, 0x10, 0xff]);
    }

    #[test]
    fn legacy_rgb24_volume_mips_are_normalized_per_mip() {
        let mut dds = Dds::new_d3d(NewD3dParams {
            height: 8,
            width: 8,
            depth: Some(4),
            format: D3DFormat::R8G8B8,
            mipmap_levels: Some(3),
            caps2: None,
        })
        .unwrap();
        for pixel in dds.data.chunks_exact_mut(3) {
            pixel.copy_from_slice(&[0x10, 0x20, 0x30]);
        }

        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let texture = Texture::from_bytes(&input.into_inner()).unwrap();

        assert_eq!(texture.format, Format::R8G8B8A8_UNorm);
        assert_eq!(texture.mip_levels, 3);
        for (mip, expected_pixels) in [(0, 8 * 8 * 4), (1, 4 * 4 * 2), (2, 2 * 2)] {
            let data = texture.mip_data(0, mip).unwrap();
            assert_eq!(data.len(), expected_pixels * 4);
            assert!(data
                .chunks_exact(4)
                .all(|pixel| pixel == [0x30, 0x20, 0x10, 0xff]));
        }
    }

    #[test]
    fn legacy_dxt3_is_linear_bc2_and_roundtrips_with_its_fourcc() {
        let mut dds = Dds::new_d3d(NewD3dParams {
            height: 4,
            width: 4,
            depth: None,
            format: D3DFormat::DXT3,
            mipmap_levels: None,
            caps2: None,
        })
        .unwrap();
        dds.data.fill(0);
        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let original = input.into_inner();

        let mut texture = Texture::from_bytes(&original).unwrap();
        assert_eq!(texture.format, Format::BC2_UNorm);
        assert_eq!(texture.mip_rgba8(0, 0).unwrap().len(), 4 * 4 * 4);
        assert_eq!(texture.to_bytes().unwrap(), original);

        texture.alpha_mode = AlphaMode::Straight;
        let edited = texture.to_bytes().unwrap();
        let edited_dds = Dds::read(&mut Cursor::new(&edited)).unwrap();
        assert!(edited_dds.header10.is_some());
        let roundtrip = Texture::from_bytes(&edited).unwrap();
        assert_eq!(roundtrip.alpha_mode, AlphaMode::Straight);
    }

    #[test]
    fn preserved_cubemap_header_checks_the_exact_layer_count() {
        let mut dds = Dds::new_d3d(NewD3dParams {
            height: 4,
            width: 4,
            depth: None,
            format: D3DFormat::DXT3,
            mipmap_levels: None,
            caps2: Some(Caps2::CUBEMAP | Caps2::CUBEMAP_ALLFACES),
        })
        .unwrap();
        let face_len = dds.data.len();
        dds.data.resize(face_len * 6, 0);
        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let mut texture = Texture::from_bytes(&input.into_inner()).unwrap();
        assert_eq!(texture.layers, 6);
        assert_eq!(texture.info().array_size, 1);

        texture.layers = 7;
        texture.data.resize(face_len * 7, 0);
        assert_eq!(texture.info().array_size, 1);
        assert_eq!(texture.to_bytes(), Err(TextureError::BadInput));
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
        assert_eq!(texture.to_dds().unwrap().data, texture.data);
        assert_eq!(texture.to_bytes().unwrap(), original);
        assert_eq!(texture.mip_rgba8(0, 0), Err(TextureError::BadInput));
    }

    #[test]
    fn unsupported_legacy_cubemap_reports_six_face_layers() {
        let mut dds = Dds::new_d3d(NewD3dParams {
            height: 4,
            width: 4,
            depth: None,
            format: D3DFormat::A8L8,
            mipmap_levels: None,
            caps2: Some(Caps2::CUBEMAP | Caps2::CUBEMAP_ALLFACES),
        })
        .unwrap();
        dds.header.spf.flags = PixelFormatFlags::LUMINANCE | PixelFormatFlags::ALPHA_PIXELS;
        dds.header.spf.rgb_bit_count = Some(16);
        dds.header.spf.r_bit_mask = Some(0x00ff);
        dds.header.spf.a_bit_mask = Some(0xff00);
        let face_len = dds.data.len();
        dds.data.resize(face_len * 6, 0);

        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let original = input.into_inner();
        let texture = Texture::from_bytes(&original).unwrap();

        assert!(texture.is_cubemap);
        assert_eq!(texture.layers, 6);
        assert_eq!(texture.data.len(), face_len * 6);
        assert_eq!(texture.to_bytes().unwrap(), original);
    }

    #[test]
    fn unsupported_dxgi_surface_loads_and_saves_without_losing_bytes() {
        let mut dds = Dds::new_dxgi(NewDxgiParams {
            height: 4,
            width: 4,
            depth: None,
            format: DxgiFormat::R8G8B8A8_UInt,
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
        let texture = Texture::from_bytes(&original).unwrap();
        assert_eq!(texture.format, Format::Unknown);
        assert_eq!(texture.to_bytes().unwrap(), original);

        let saved = texture.to_bytes().unwrap();
        let roundtrip = Texture::from_bytes(&saved).unwrap();
        assert_eq!(roundtrip.data, texture.data);
    }

    #[test]
    fn typeless_bc1_keeps_its_format_and_can_be_decompressed() {
        let mut dds = Dds::new_dxgi(NewDxgiParams {
            height: 4,
            width: 4,
            depth: None,
            format: DxgiFormat::BC1_Typeless,
            mipmap_levels: None,
            array_layers: None,
            caps2: None,
            is_cubemap: false,
            resource_dimension: D3D10ResourceDimension::Texture2D,
            alpha_mode: AlphaMode::Unknown,
        })
        .unwrap();
        dds.data.fill(0);

        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let original = input.into_inner();
        let mut texture = Texture::from_bytes(&original).unwrap();

        assert_eq!(texture.format, Format::BC1_Typeless);
        assert_eq!(texture.to_bytes().unwrap(), original);

        texture.decompress().unwrap();
        assert_eq!(texture.format, Format::R8G8B8A8_UNorm);
        assert_eq!(texture.data.len(), 4 * 4 * 4);
    }

    #[test]
    fn small_bc_textures_can_be_decompressed_but_not_recompressed() {
        let mut dds = Dds::new_dxgi(NewDxgiParams {
            height: 2,
            width: 2,
            depth: None,
            format: DxgiFormat::BC3_UNorm,
            mipmap_levels: None,
            array_layers: None,
            caps2: None,
            is_cubemap: false,
            resource_dimension: D3D10ResourceDimension::Texture2D,
            alpha_mode: AlphaMode::Unknown,
        })
        .unwrap();
        dds.data.fill(0);
        let mut input = Cursor::new(Vec::new());
        dds.write(&mut input).unwrap();
        let bytes = input.into_inner();

        let mut texture = Texture::from_bytes(&bytes).unwrap();
        texture.convert(Format::R8G8B8A8_UNorm).unwrap();
        assert_eq!(texture.format, Format::R8G8B8A8_UNorm);
        assert_eq!(texture.data.len(), 2 * 2 * 4);

        let mut texture = Texture::from_bytes(&bytes).unwrap();
        assert_eq!(
            texture.convert(Format::BC1_UNorm),
            Err(TextureError::BadInput)
        );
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
            is_cubemap: 1,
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
}
