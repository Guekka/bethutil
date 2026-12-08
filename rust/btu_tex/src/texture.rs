use std::io::{Cursor, Write};
use std::path::Path;

use dds::{
    decode,
    header::{
        AlphaMode, Caps, Caps2, DdsFlags, Dx10Header, Dx9Header, Dx9PixelFormat, DxgiFormat,
        FourCC, Header, MaskPixelFormat, MiscFlags, ParseOptions, PixelFormatFlags, RawHeader,
        ResourceDimension, RgbBitCount,
    },
    ColorFormat, DecodeOptions, Format as DdsFormat, ImageViewMut, PixelInfo, Size,
};
use fast_image_resize::{
    images::{Image, ImageRef},
    FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer,
};
use rayon::prelude::*;

use crate::format::Format;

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

#[derive(Clone, Copy, Debug, Default)]
pub struct TextureInfo {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub array_size: u32,
    pub mip_levels: u32,
    pub format: Format,
    pub alpha_mode: u32,
    pub is_cubemap: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub layers: u32,
    pub mip_levels: u32,
    pub format: Format,
    pub alpha_mode: u32,
    pub is_cubemap: bool,
    pub data: Vec<u8>,
    resource_dimension: ResourceDimension,
    opaque_dds_header: Option<Vec<u8>>,
}

impl Texture {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let bytes = std::fs::read(path).map_err(|_| TextureError::ReadFailure)?;
        Self::from_bytes(&bytes)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        if let Some(header) = &self.opaque_dds_header {
            let mut file = std::fs::File::create(path).map_err(|_| TextureError::WriteFailure)?;
            file.write_all(header)
                .and_then(|()| file.write_all(&self.data))
                .map_err(|_| TextureError::WriteFailure)?;
            return Ok(());
        }

        let header = self.dds_header_bytes(0)?;
        let mut file = std::fs::File::create(path).map_err(|_| TextureError::WriteFailure)?;
        file.write_all(&header)
            .and_then(|()| file.write_all(&self.data))
            .map_err(|_| TextureError::WriteFailure)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.starts_with(b"DDS ") {
            return Self::from_dds(bytes);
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
            format: Format::Rgba8Unorm,
            alpha_mode: 0,
            is_cubemap: false,
            data: image.into_raw(),
            resource_dimension: ResourceDimension::Texture2D,
            opaque_dds_header: None,
        })
    }

    fn from_dds(bytes: &[u8]) -> Result<Self> {
        const DDS_HEADER_SIZE: usize = 128;
        const DDS_DX10_HEADER_SIZE: usize = 148;

        let raw = RawHeader::read(&mut Cursor::new(
            bytes.get(4..).ok_or(TextureError::ReadFailure)?,
        ))
        .map_err(|_| TextureError::ReadFailure)?;
        let header_len = if raw.dx10.is_some() {
            DDS_DX10_HEADER_SIZE
        } else {
            DDS_HEADER_SIZE
        };
        let raw_header = bytes.get(..header_len).ok_or(TextureError::ReadFailure)?;
        let options = ParseOptions::new_permissive(Some(bytes.len() as u64));
        let header = Header::from_raw(&raw, &options).ok();
        let data = bytes
            .get(header_len..)
            .ok_or(TextureError::ReadFailure)?
            .to_vec();

        let width = header.as_ref().map_or(raw.width, Header::width);
        let height = header.as_ref().map_or(raw.height, Header::height);
        let depth = header
            .as_ref()
            .and_then(Header::depth)
            .filter(|depth| *depth > 0)
            .or_else(|| raw_depth(&raw))
            .unwrap_or(1);
        let is_cubemap = header
            .as_ref()
            .map_or_else(|| raw_is_cubemap(&raw), Header::is_cube_map);
        let layers = header.as_ref().map_or_else(
            || raw_array_layers(&raw, is_cubemap),
            |header| array_layers(header, is_cubemap),
        );
        let mip_levels = header.as_ref().map_or_else(
            || raw_mipmap_count(&raw),
            |header| header.mipmap_count().get(),
        );
        let alpha_mode = header
            .as_ref()
            .map(Header::alpha_mode)
            .map(u32::from)
            .unwrap_or_else(|| raw_alpha_mode(&raw));
        let resource_dimension = header
            .as_ref()
            .and_then(|header| header.dx10().map(|dx10| dx10.resource_dimension))
            .or_else(|| raw_resource_dimension(&raw, depth))
            .unwrap_or_else(|| texture_resource_dimension(depth));
        let (mut format, decode_format, legacy_bgr24) = header
            .as_ref()
            .and_then(format_from_header)
            .unwrap_or((Format::Unknown, None, false));

        let enough_data = decode_format
            .and_then(|format| texture_data_size(format, width, height, depth, layers, mip_levels))
            .is_some_and(|size| data.len() >= size);
        let can_process = header.is_some() && decode_format.is_some() && enough_data;
        let (data, opaque_dds_header) = if legacy_bgr24 && can_process {
            // DirectXTex expands legacy 24-bit RGB DDS data when it loads it.
            // Normalize it here so it can use the regular RGBA processing path.
            let decoded = decode_subresources(
                &data,
                DdsFormat::B8G8R8_UNORM,
                width,
                height,
                depth,
                layers,
                mip_levels,
                mip_levels,
                ColorFormat::RGBA_U8,
            )
            .map_err(|_| TextureError::ReadFailure)?;
            format = Format::Rgba8Unorm;
            (decoded, None)
        } else if can_process && format != Format::Unknown {
            (data, None)
        } else {
            (data, Some(raw_header.to_vec()))
        };
        Ok(Self {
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
            opaque_dds_header,
        })
    }

    pub fn create(info: TextureInfo) -> Result<Self> {
        if info.width == 0 || info.height == 0 || info.depth == 0 || info.array_size == 0 {
            return Err(TextureError::BadInput);
        }
        let format = info.format;
        let dds_format = format.dds_format().ok_or(TextureError::BadInput)?;
        let layers = info
            .array_size
            .checked_mul(if info.is_cubemap != 0 { 6 } else { 1 })
            .ok_or(TextureError::BadInput)?;
        let mip_levels = info.mip_levels.max(1);
        let mut data = Vec::new();
        for _layer in 0..layers {
            for mip in 0..mip_levels {
                let width = mip_dimension(info.width, mip);
                let height = mip_dimension(info.height, mip);
                let depth = mip_dimension(info.depth, mip);
                let size = texture_data_size(dds_format, width, height, depth, 1, 1)
                    .ok_or(TextureError::BadInput)?;
                data.resize(
                    data.len().checked_add(size).ok_or(TextureError::BadInput)?,
                    0,
                );
            }
        }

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
            resource_dimension: texture_resource_dimension(info.depth),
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
            format: self.format,
            alpha_mode: self.alpha_mode,
            is_cubemap: u32::from(self.is_cubemap),
        }
    }

    fn set_format(&mut self, format: Format) {
        self.format = format;
        self.opaque_dds_header = None;
    }

    fn rgba8_surface(&self) -> Result<Vec<u8>> {
        self.rgba8_surface_mips(self.mip_levels)
    }

    fn rgba8_surface_mips(&self, mip_levels: u32) -> Result<Vec<u8>> {
        if mip_levels == 0 || mip_levels > self.mip_levels {
            return Err(TextureError::BadInput);
        }
        decode_subresources(
            &self.data,
            self.format.dds_format().ok_or(TextureError::BadInput)?,
            self.width,
            self.height,
            self.depth,
            self.layers,
            self.mip_levels,
            mip_levels,
            ColorFormat::RGBA_U8,
        )
    }

    fn rgba32f_surface_mips(&self, mip_levels: u32) -> Result<Vec<u8>> {
        if mip_levels == 0 || mip_levels > self.mip_levels {
            return Err(TextureError::BadInput);
        }
        let data = decode_subresources(
            &self.data,
            self.format.dds_format().ok_or(TextureError::BadInput)?,
            self.width,
            self.height,
            self.depth,
            self.layers,
            self.mip_levels,
            mip_levels,
            ColorFormat::RGBA_F32,
        )?;
        Ok(data)
    }

    pub(crate) fn mip_rgbaf32(&self, layer: u32, mip: u32) -> Result<Vec<f32>> {
        if layer >= self.layers || mip >= self.mip_levels {
            return Err(TextureError::BadInput);
        }
        let size = Size::new(
            mip_dimension(self.width, mip),
            mip_dimension(self.height, mip),
        );
        let decoded = decode_subresources(
            self.mip_data(layer, mip)?,
            self.format.dds_format().ok_or(TextureError::BadInput)?,
            size.width,
            size.height,
            mip_dimension(self.depth, mip),
            1,
            1,
            1,
            ColorFormat::RGBA_F32,
        )?;
        Ok(decoded
            .chunks_exact(4)
            .map(|bytes| f32::from_le_bytes(bytes.try_into().unwrap()))
            .collect())
    }

    pub fn mip_data(&self, layer: u32, mip: u32) -> Result<&[u8]> {
        if layer >= self.layers || mip >= self.mip_levels {
            return Err(TextureError::BadInput);
        }
        let dds_format = self.format.dds_format().ok_or(TextureError::BadInput)?;
        let mut layer_size = 0usize;
        let mut mip_offset = 0usize;
        let mut size = 0usize;
        for level in 0..self.mip_levels {
            let level_size = texture_data_size(
                dds_format,
                mip_dimension(self.width, level),
                mip_dimension(self.height, level),
                mip_dimension(self.depth, level),
                1,
                1,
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
        if layer >= self.layers || mip >= self.mip_levels {
            return Err(TextureError::BadInput);
        }
        let width = mip_dimension(self.width, mip);
        let height = mip_dimension(self.height, mip);
        decode_subresources(
            self.mip_data(layer, mip)?,
            self.format.dds_format().ok_or(TextureError::BadInput)?,
            width,
            height,
            mip_dimension(self.depth, mip),
            1,
            1,
            1,
            ColorFormat::RGBA_U8,
        )
    }

    fn dds_header(&self) -> Result<Header> {
        if self.is_cubemap && (self.depth != 1 || self.layers % 6 != 0) {
            return Err(TextureError::BadInput);
        }
        let mipmap_count =
            std::num::NonZeroU32::new(self.mip_levels).ok_or(TextureError::BadInput)?;

        let can_use_legacy_header = self.alpha_mode == AlphaMode::Unknown as u32
            && self.resource_dimension != ResourceDimension::Texture1D
            && ((!self.is_cubemap && self.layers == 1) || (self.is_cubemap && self.layers == 6));
        let legacy_format = can_use_legacy_header
            .then(|| legacy_pixel_format(self.format))
            .flatten();

        if let Some(pixel_format) = legacy_format {
            let mut header = if self.resource_dimension == ResourceDimension::Texture3D {
                Dx9Header::new_volume(self.width, self.height, self.depth, pixel_format)
            } else if self.is_cubemap {
                Dx9Header::new_cube_map(self.width, self.height, pixel_format)
            } else {
                Dx9Header::new_image(self.width, self.height, pixel_format)
            };
            header.depth =
                (self.resource_dimension == ResourceDimension::Texture3D).then_some(self.depth);
            header.mipmap_count = mipmap_count;
            return Ok(Header::Dx9(header));
        }

        let format = self.format.to_dxgi().ok_or(TextureError::BadInput)?;
        let header = Dx10Header {
            width: self.width,
            height: self.height,
            depth: (self.resource_dimension == ResourceDimension::Texture3D).then_some(self.depth),
            mipmap_count,
            dxgi_format: format,
            resource_dimension: self.resource_dimension,
            misc_flag: if self.is_cubemap {
                MiscFlags::TEXTURE_CUBE
            } else {
                MiscFlags::empty()
            },
            array_size: if self.is_cubemap {
                self.layers / 6
            } else {
                self.layers
            },
            alpha_mode: alpha_mode_from_raw(self.alpha_mode),
        };
        if header.array_size == 0 {
            return Err(TextureError::BadInput);
        }
        Ok(Header::Dx10(header))
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        if let Some(header) = &self.opaque_dds_header {
            let size = header
                .len()
                .checked_add(self.data.len())
                .ok_or(TextureError::BadInput)?;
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
        let header = self.dds_header()?;
        let header_len = header.byte_len() + 4;
        let capacity = header_len
            .checked_add(trailing_data_len)
            .ok_or(TextureError::BadInput)?;
        let mut bytes = Vec::with_capacity(capacity);
        header
            .write(&mut bytes)
            .map_err(|_| TextureError::WriteFailure)?;
        if bytes.len() < 32 {
            return Err(TextureError::WriteFailure);
        }

        // DirectXTex writes an explicit depth and mip count of one for 2D
        // textures and sets DDSD_MIPMAPCOUNT even when the file has one mip.
        let header_flags =
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()) | DdsFlags::MIPMAP_COUNT.bits();
        bytes[8..12].copy_from_slice(&header_flags.to_le_bytes());
        bytes[24..28].copy_from_slice(&self.depth.to_le_bytes());
        bytes[28..32].copy_from_slice(&self.mip_levels.to_le_bytes());
        Ok(bytes)
    }

    pub fn alpha_all_opaque(&self) -> Result<bool> {
        if self.format == Format::Unknown {
            return Err(TextureError::BadInput);
        }
        if !self.format.has_alpha()
            || AlphaMode::try_from(self.alpha_mode).ok() == Some(AlphaMode::Opaque)
        {
            return Ok(true);
        }
        if self.format == Format::A8Unorm {
            return Ok(self.data.iter().all(|alpha| *alpha == 255));
        }
        Ok(self
            .rgba8_surface()?
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 255))
    }

    pub(crate) fn alpha_all_opaque_at_mip(&self, mip: u32) -> Result<bool> {
        if self.format == Format::Unknown || mip >= self.mip_levels {
            return Err(TextureError::BadInput);
        }
        if !self.format.has_alpha()
            || AlphaMode::try_from(self.alpha_mode).ok() == Some(AlphaMode::Opaque)
        {
            return Ok(true);
        }
        if self.format == Format::A8Unorm {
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
        let mip_levels = self.mip_levels;
        self.decompress_top_mips(mip_levels)
    }

    fn decompress_top_mips(&mut self, mip_levels: u32) -> Result<()> {
        if !self.format.is_compressed() {
            return Err(TextureError::BadInput);
        }
        if mip_levels == 0 || mip_levels > self.mip_levels {
            return Err(TextureError::BadInput);
        }
        if self.format.is_bc6() {
            self.data = self.rgba32f_surface_mips(mip_levels)?;
            self.set_format(Format::R32G32B32A32Float);
            self.mip_levels = mip_levels;
            return Ok(());
        }
        let surface = self.rgba8_surface_mips(mip_levels)?;
        match self.format {
            Format::Bc4Typeless | Format::Bc4Unorm => {
                self.data = surface.chunks_exact(4).map(|p| p[0]).collect();
                self.set_format(Format::R8Unorm);
            }
            Format::Bc5Typeless | Format::Bc5Unorm => {
                self.data = surface.chunks_exact(4).flat_map(|p| [p[0], p[1]]).collect();
                self.set_format(Format::Rg8Unorm);
            }
            _ => {
                self.data = surface;
                self.set_format(Format::Rgba8Unorm);
            }
        }
        self.mip_levels = mip_levels;
        Ok(())
    }

    pub fn make_transparent_alpha(&mut self) -> Result<()> {
        if !self.format.has_alpha() {
            return Err(TextureError::BadInput);
        }
        if self.format == Format::A8Unorm {
            self.data.fill(0);
            self.set_format(Format::A8Unorm);
            self.alpha_mode = AlphaMode::Straight as u32;
            return Ok(());
        }
        let mut surface = self.rgba8_surface()?;
        for pixel in surface.chunks_exact_mut(4) {
            pixel[3] = 0;
        }
        self.data = surface;
        self.set_format(Format::Rgba8Unorm);
        self.alpha_mode = AlphaMode::Straight as u32;
        Ok(())
    }

    pub fn convert(&mut self, target: Format) -> Result<()> {
        if target == Format::Unknown {
            return Err(TextureError::BadInput);
        }
        if self.format == target {
            return Ok(());
        }
        if self.format.is_compressed() && (self.width < 4 || self.height < 4) {
            return Err(TextureError::BadInput);
        }

        if target.is_compressed() {
            if let Some(data) = crate::texture_compressor_backend::encode_texture(self, target)? {
                self.data = data;
                self.set_format(target);
                return Ok(());
            }
            return Err(TextureError::BadInput);
        }

        target.dds_format().ok_or(TextureError::BadInput)?;
        let rgba = self.rgba8_surface()?;
        self.data = encode_uncompressed(target, &rgba)?;
        self.set_format(target);
        Ok(())
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 || self.depth != 1 {
            return Err(TextureError::BadInput);
        }
        if self.format.is_compressed() {
            self.decompress_top_mips(1)?;
        }
        if self.pixel_type().is_none() {
            let rgba = self.rgba8_surface()?;
            self.data = rgba;
            self.set_format(Format::Rgba8Unorm);
        }

        let pixel_type = self.pixel_type().ok_or(TextureError::BadInput)?;
        let target_layer_size = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(pixel_type.size()))
            .ok_or(TextureError::BadInput)?;
        let output_size = target_layer_size
            .checked_mul(self.layers as usize)
            .ok_or(TextureError::BadInput)?;
        let mut data = Vec::new();
        data.try_reserve_exact(output_size)
            .map_err(|_| TextureError::MemoryAllocation)?;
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
                &mut resizer,
            )?;
        }
        self.width = width;
        self.height = height;
        self.mip_levels = 1;
        self.data = data;
        self.opaque_dds_header = None;
        if height != 1 && self.resource_dimension == ResourceDimension::Texture1D {
            self.resource_dimension = ResourceDimension::Texture2D;
        }
        Ok(())
    }

    pub fn generate_mipmaps(&mut self) -> Result<()> {
        if self.depth != 1 {
            return Err(TextureError::BadInput);
        }
        if self.format.is_compressed() {
            self.decompress_top_mips(1)?;
        }
        if self.pixel_type().is_none() {
            let rgba = self.rgba8_surface()?;
            self.data = rgba;
            self.set_format(Format::Rgba8Unorm);
        }

        let pixel_type = self.pixel_type().ok_or(TextureError::BadInput)?;
        let mip_levels = mip_count(self.width.max(self.height));
        let dds_format = self.format.dds_format().ok_or(TextureError::BadInput)?;
        let mut mip_sizes = Vec::with_capacity(mip_levels as usize);
        let mut layer_size = 0usize;
        let mut width = self.width;
        let mut height = self.height;
        for _ in 0..mip_levels {
            let size = texture_data_size(dds_format, width, height, 1, 1, 1)
                .ok_or(TextureError::BadInput)?;
            layer_size = layer_size.checked_add(size).ok_or(TextureError::BadInput)?;
            mip_sizes.push(size);
            width = (width / 2).max(1);
            height = (height / 2).max(1);
        }
        let output_len = layer_size
            .checked_mul(self.layers as usize)
            .ok_or(TextureError::BadInput)?;
        let mut data = Vec::new();
        data.try_reserve_exact(output_len)
            .map_err(|_| TextureError::MemoryAllocation)?;
        let mut resizer = Resizer::new();
        for layer in 0..self.layers {
            let mut width = self.width;
            let mut height = self.height;
            let mut source_offset = data.len();
            let base_mip = self.mip_data(layer, 0)?;
            if base_mip.len() != mip_sizes[0] {
                return Err(TextureError::BadInput);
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
                    .ok_or(TextureError::BadInput)?;
                data.resize(target_end, 0);

                let source_end = source_offset
                    .checked_add(source_size)
                    .ok_or(TextureError::BadInput)?;
                let (source_buffer, target_buffer) = data.split_at_mut(target_offset);
                let source = source_buffer
                    .get(source_offset..source_end)
                    .ok_or(TextureError::BadInput)?;
                let target = target_buffer
                    .get_mut(..target_size)
                    .ok_or(TextureError::BadInput)?;
                resize_image_into(
                    width,
                    height,
                    next_width,
                    next_height,
                    source,
                    target,
                    pixel_type,
                    self.format,
                    &mut resizer,
                )?;

                source_offset = target_offset;
                source_size = target_size;
                width = next_width;
                height = next_height;
            }
        }
        if data.len() != output_len {
            return Err(TextureError::BadInput);
        }
        self.mip_levels = mip_levels;
        self.data = data;
        self.opaque_dds_header = None;
        Ok(())
    }

    fn pixel_type(&self) -> Option<PixelType> {
        match self.format {
            Format::R8Typeless | Format::R8Unorm | Format::R8Snorm => Some(PixelType::U8),
            Format::Rg8Typeless | Format::Rg8Unorm | Format::Rg8Snorm => Some(PixelType::U8x2),
            Format::Rgba8Typeless
            | Format::Rgba8Unorm
            | Format::Rgba8UnormSrgb
            | Format::Rgba8Snorm
            | Format::Bgra8Typeless
            | Format::Bgra8Unorm
            | Format::Bgra8UnormSrgb => Some(PixelType::U8x4),
            Format::R32Typeless | Format::R32Float => Some(PixelType::F32),
            Format::R32G32Typeless | Format::R32G32Float => Some(PixelType::F32x2),
            Format::R32G32B32Typeless | Format::R32G32B32Float => Some(PixelType::F32x3),
            Format::R32G32B32A32Typeless | Format::R32G32B32A32Float => Some(PixelType::F32x4),
            _ => None,
        }
    }
}

pub fn mip_dimension(value: u32, level: u32) -> u32 {
    value.checked_shr(level).unwrap_or_default().max(1)
}

pub fn mip_count(max_dimension: u32) -> u32 {
    u32::BITS - max_dimension.max(1).leading_zeros()
}

fn texture_resource_dimension(depth: u32) -> ResourceDimension {
    if depth > 1 {
        ResourceDimension::Texture3D
    } else {
        ResourceDimension::Texture2D
    }
}

fn raw_depth(raw: &RawHeader) -> Option<u32> {
    (raw.flags.contains(DdsFlags::DEPTH) && raw.depth > 0).then_some(raw.depth)
}

fn raw_is_cubemap(raw: &RawHeader) -> bool {
    raw.caps2.contains(Caps2::CUBE_MAP)
        || raw
            .dx10
            .as_ref()
            .is_some_and(|dx10| dx10.misc_flag.contains(MiscFlags::TEXTURE_CUBE))
}

fn raw_array_layers(raw: &RawHeader, is_cubemap: bool) -> u32 {
    let array_size = raw.dx10.as_ref().map_or(1, |dx10| dx10.array_size.max(1));
    if is_cubemap {
        array_size.saturating_mul(6)
    } else {
        array_size
    }
}

fn raw_mipmap_count(raw: &RawHeader) -> u32 {
    if raw.flags.contains(DdsFlags::MIPMAP_COUNT)
        || raw.caps.intersects(Caps::COMPLEX | Caps::MIPMAP)
    {
        raw.mipmap_count.max(1)
    } else {
        1
    }
}

fn raw_alpha_mode(raw: &RawHeader) -> u32 {
    raw.dx10
        .as_ref()
        .map_or(AlphaMode::Unknown as u32, |dx10| dx10.misc_flags2 & 0b111)
}

fn raw_resource_dimension(raw: &RawHeader, depth: u32) -> Option<ResourceDimension> {
    raw.dx10
        .as_ref()
        .and_then(|dx10| ResourceDimension::try_from(dx10.resource_dimension).ok())
        .or_else(|| {
            Some(if raw.caps2.contains(Caps2::VOLUME) || depth > 1 {
                ResourceDimension::Texture3D
            } else {
                ResourceDimension::Texture2D
            })
        })
}

fn array_layers(header: &Header, is_cubemap: bool) -> u32 {
    let array_size = header.array_size().max(1);
    if is_cubemap {
        array_size.saturating_mul(6)
    } else {
        array_size
    }
}

fn format_from_dds_format(format: DdsFormat) -> Option<Format> {
    DxgiFormat::try_from(format)
        .ok()
        .and_then(Format::from_dxgi)
        .filter(|format| *format != Format::Unknown)
}

fn legacy_fourcc_format(four_cc: FourCC) -> Option<(Format, DdsFormat)> {
    use DdsFormat as D;
    use Format as F;

    Some(match four_cc {
        FourCC::DXT1 => (F::Bc1Unorm, D::BC1_UNORM),
        FourCC::DXT2 | FourCC::DXT3 => (F::Bc2Unorm, D::BC2_UNORM),
        FourCC::DXT4 | FourCC::DXT5 => (F::Bc3Unorm, D::BC3_UNORM),
        FourCC::ATI1 | FourCC::BC4U => (F::Bc4Unorm, D::BC4_UNORM),
        FourCC::BC4S => (F::Bc4Snorm, D::BC4_SNORM),
        FourCC::ATI2 | FourCC::BC5U => (F::Bc5Unorm, D::BC5_UNORM),
        FourCC::BC5S => (F::Bc5Snorm, D::BC5_SNORM),
        _ => return None,
    })
}

fn format_from_header(header: &Header) -> Option<(Format, Option<DdsFormat>, bool)> {
    use DdsFormat as D;
    use Format as F;

    match header {
        Header::Dx10(dx10) => {
            let format = Format::from_dxgi(dx10.dxgi_format).unwrap_or(Format::Unknown);
            let decode_format = format.dds_format();
            Some((format, decode_format, false))
        }
        Header::Dx9(dx9) => match &dx9.pixel_format {
            Dx9PixelFormat::FourCC(four_cc) => {
                let (format, decode_format) = legacy_fourcc_format(*four_cc)?;
                Some((format, Some(decode_format), false))
            }
            Dx9PixelFormat::Mask(mask) => {
                if mask.flags.contains(PixelFormatFlags::LUMINANCE) {
                    if mask
                        .flags
                        .intersects(PixelFormatFlags::ALPHA | PixelFormatFlags::ALPHAPIXELS)
                    {
                        return None;
                    }
                    let (format, decode_format) = match mask.rgb_bit_count {
                        RgbBitCount::Count8 => (F::R8Unorm, D::R8_UNORM),
                        RgbBitCount::Count16 => (F::R16Unorm, D::R16_UNORM),
                        _ => return None,
                    };
                    return Some((format, Some(decode_format), false));
                }

                // Legacy RGB24 DDS data is stored as B, G, R bytes. DirectXTex
                // expands it to RGBA8 when loading, so keep that normalization.
                if mask.flags.contains(PixelFormatFlags::RGB)
                    && mask.rgb_bit_count == RgbBitCount::Count24
                {
                    return Some((F::Rgba8Unorm, Some(D::R8G8B8_UNORM), true));
                }

                let decode_format = DdsFormat::from_header(header).ok()?;
                let format = format_from_dds_format(decode_format)?;
                Some((format, Some(decode_format), false))
            }
        },
    }
}

fn format_data_size(format: DdsFormat, width: u32, height: u32, depth: u32) -> Option<usize> {
    if width == 0 || height == 0 || depth == 0 {
        return None;
    }
    let bytes = PixelInfo::from(format).surface_bytes(Size::new(width, height))?;
    usize::try_from(bytes).ok()?.checked_mul(depth as usize)
}

fn texture_data_size(
    format: DdsFormat,
    width: u32,
    height: u32,
    depth: u32,
    layers: u32,
    mip_levels: u32,
) -> Option<usize> {
    if width == 0 || height == 0 || depth == 0 {
        return None;
    }
    let max_mips = mip_count(width.max(height).max(depth));
    if mip_levels == 0 || mip_levels > max_mips {
        return None;
    }

    let mut total = 0usize;
    for _ in 0..layers {
        for mip in 0..mip_levels {
            total = total.checked_add(format_data_size(
                format,
                mip_dimension(width, mip),
                mip_dimension(height, mip),
                mip_dimension(depth, mip),
            )?)?;
        }
    }
    Some(total)
}

fn decode_subresources(
    data: &[u8],
    format: DdsFormat,
    width: u32,
    height: u32,
    depth: u32,
    layers: u32,
    source_mips: u32,
    output_mips: u32,
    output_format: ColorFormat,
) -> Result<Vec<u8>> {
    if width == 0
        || height == 0
        || depth == 0
        || layers == 0
        || output_mips == 0
        || output_mips > source_mips
        || source_mips > mip_count(width.max(height).max(depth))
    {
        return Err(TextureError::BadInput);
    }

    let mut output_size = 0usize;
    for _ in 0..layers {
        for mip in 0..output_mips {
            let size = Size::new(mip_dimension(width, mip), mip_dimension(height, mip));
            let plane_size = output_format
                .buffer_size(size)
                .ok_or(TextureError::BadInput)?;
            output_size = output_size
                .checked_add(
                    plane_size
                        .checked_mul(mip_dimension(depth, mip) as usize)
                        .ok_or(TextureError::BadInput)?,
                )
                .ok_or(TextureError::BadInput)?;
        }
    }

    let mut output = Vec::new();
    output
        .try_reserve_exact(output_size)
        .map_err(|_| TextureError::MemoryAllocation)?;
    output.resize(output_size, 0);

    let mut input_offset = 0usize;
    let mut output_offset = 0usize;
    for _layer in 0..layers {
        for mip in 0..source_mips {
            let mip_width = mip_dimension(width, mip);
            let mip_height = mip_dimension(height, mip);
            let mip_depth = mip_dimension(depth, mip);
            let image_size = Size::new(mip_width, mip_height);
            let plane_size =
                format_data_size(format, mip_width, mip_height, 1).ok_or(TextureError::BadInput)?;
            let level_size = plane_size
                .checked_mul(mip_depth as usize)
                .ok_or(TextureError::BadInput)?;
            let level_end = input_offset
                .checked_add(level_size)
                .ok_or(TextureError::BadInput)?;
            let level_data = data
                .get(input_offset..level_end)
                .ok_or(TextureError::BadInput)?;

            if mip < output_mips {
                let output_plane_size = output_format
                    .buffer_size(image_size)
                    .ok_or(TextureError::BadInput)?;
                for z in 0..mip_depth as usize {
                    let input_start = z.checked_mul(plane_size).ok_or(TextureError::BadInput)?;
                    let input_end = input_start
                        .checked_add(plane_size)
                        .ok_or(TextureError::BadInput)?;
                    let output_end = output_offset
                        .checked_add(output_plane_size)
                        .ok_or(TextureError::BadInput)?;
                    let target = output
                        .get_mut(output_offset..output_end)
                        .ok_or(TextureError::BadInput)?;
                    let image = ImageViewMut::new(target, image_size, output_format)
                        .ok_or(TextureError::BadInput)?;
                    decode(
                        &mut Cursor::new(
                            level_data
                                .get(input_start..input_end)
                                .ok_or(TextureError::BadInput)?,
                        ),
                        image,
                        format,
                        &DecodeOptions::default(),
                    )
                    .map_err(|_| TextureError::BadInput)?;
                    output_offset = output_end;
                }
            }
            input_offset = level_end;
        }
    }

    if output_format == ColorFormat::RGBA_F32 {
        native_f32_to_le_bytes(&mut output);
    }
    Ok(output)
}

#[cfg_attr(target_endian = "little", allow(unused_variables))]
fn native_f32_to_le_bytes(bytes: &mut [u8]) {
    #[cfg(target_endian = "big")]
    for value in bytes.chunks_exact_mut(4) {
        value.reverse();
    }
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
    resizer: &mut Resizer,
) -> Result<()> {
    if let Some(channels) = snorm_channels(format) {
        return resize_snorm_into(
            source_width,
            source_height,
            target_width,
            target_height,
            source_data,
            target_data,
            channels,
            resizer,
        );
    }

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
            );
        }
    }

    let source = ImageRef::new(source_width, source_height, source_data, pixel_type)
        .map_err(|_| TextureError::BadInput)?;
    let mut target = Image::from_slice_u8(target_width, target_height, target_data, pixel_type)
        .map_err(|_| TextureError::BadInput)?;
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::Box))
        .use_alpha(false);
    resizer
        .resize(&source, &mut target, &options)
        .map_err(|_| TextureError::BadInput)?;
    Ok(())
}

fn snorm_channels(format: Format) -> Option<usize> {
    match format {
        Format::R8Snorm => Some(1),
        Format::Rg8Snorm => Some(2),
        Format::Rgba8Snorm => Some(4),
        _ => None,
    }
}

fn resize_snorm_into(
    source_width: u32,
    source_height: u32,
    target_width: u32,
    target_height: u32,
    source_data: &[u8],
    target_data: &mut [u8],
    channels: usize,
    resizer: &mut Resizer,
) -> Result<()> {
    let pixel_type = match channels {
        1 => PixelType::F32,
        2 => PixelType::F32x2,
        4 => PixelType::F32x4,
        _ => return Err(TextureError::BadInput),
    };
    let float_source_len = source_data
        .len()
        .checked_mul(4)
        .ok_or(TextureError::BadInput)?;
    let float_target_len = target_data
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

    for (target, bytes) in target_data.iter_mut().zip(float_target.chunks_exact(4)) {
        let value = f32::from_ne_bytes(bytes.try_into().map_err(|_| TextureError::BadInput)?);
        *target = (value.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8;
    }
    Ok(())
}

fn exact_2x_box_channels(format: Format) -> Option<usize> {
    match format {
        Format::R8Unorm => Some(1),
        Format::Rg8Unorm => Some(2),
        Format::Rgba8Unorm | Format::Bgra8Unorm => Some(4),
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
) -> Result<()> {
    const ROWS_PER_TASK: usize = 8;
    const PARALLEL_MIN_TARGET_BYTES: usize = 64 * 1024;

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
    if source_data.len() != source_len || target_data.len() != target_len {
        return Err(TextureError::BadInput);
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
        Format::R8Unorm | Format::R8Snorm => {
            output.extend(pixels.map(|pixel| pixel[0]));
        }
        Format::Rg8Unorm | Format::Rg8Snorm => {
            for pixel in pixels {
                output.extend_from_slice(&pixel[..2]);
            }
        }
        Format::Rgba8Unorm | Format::Rgba8UnormSrgb | Format::Rgba8Snorm => {
            output.extend_from_slice(rgba);
        }
        Format::Bgra8Unorm | Format::Bgra8UnormSrgb => {
            for pixel in pixels {
                output.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
        _ => return Err(TextureError::BadInput),
    }
    Ok(output)
}

fn alpha_mode_from_raw(value: u32) -> AlphaMode {
    match value {
        1 => AlphaMode::Straight,
        2 => AlphaMode::Premultiplied,
        3 => AlphaMode::Opaque,
        4 => AlphaMode::Custom,
        _ => AlphaMode::Unknown,
    }
}

fn legacy_pixel_format(format: Format) -> Option<Dx9PixelFormat> {
    use Format as F;
    Some(match format {
        F::R8Unorm => MaskPixelFormat {
            flags: PixelFormatFlags::LUMINANCE,
            rgb_bit_count: RgbBitCount::Count8,
            r_bit_mask: 0xff,
            g_bit_mask: 0,
            b_bit_mask: 0,
            a_bit_mask: 0,
        }
        .into(),
        F::Rgba8Unorm => MaskPixelFormat {
            flags: PixelFormatFlags::RGB | PixelFormatFlags::ALPHAPIXELS,
            rgb_bit_count: RgbBitCount::Count32,
            r_bit_mask: 0x0000_00ff,
            g_bit_mask: 0x0000_ff00,
            b_bit_mask: 0x00ff_0000,
            a_bit_mask: 0xff00_0000,
        }
        .into(),
        F::Bgra8Unorm => MaskPixelFormat {
            flags: PixelFormatFlags::RGB | PixelFormatFlags::ALPHAPIXELS,
            rgb_bit_count: RgbBitCount::Count32,
            r_bit_mask: 0x00ff_0000,
            g_bit_mask: 0x0000_ff00,
            b_bit_mask: 0x0000_00ff,
            a_bit_mask: 0xff00_0000,
        }
        .into(),
        F::Bc1Unorm => FourCC::DXT1.into(),
        F::Bc2Unorm => FourCC::DXT3.into(),
        F::Bc3Unorm => FourCC::DXT5.into(),
        F::Bc4Unorm => FourCC::BC4U.into(),
        F::Bc5Unorm => FourCC::ATI2.into(),
        _ => return None,
    })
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

    fn dds_bytes(header: &Header, data: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        header.write(&mut bytes).unwrap();
        bytes.extend_from_slice(data);
        bytes
    }

    fn legacy_mask_header(
        width: u32,
        height: u32,
        flags: PixelFormatFlags,
        bits: RgbBitCount,
        masks: [u32; 4],
    ) -> Header {
        Header::Dx9(Dx9Header::new_image(
            width,
            height,
            MaskPixelFormat {
                flags,
                rgb_bit_count: bits,
                r_bit_mask: masks[0],
                g_bit_mask: masks[1],
                b_bit_mask: masks[2],
                a_bit_mask: masks[3],
            }
            .into(),
        ))
    }

    #[test]
    fn dx10_one_dimensional_resource_dimension_roundtrips() {
        let mut header = Dx10Header::new_image(16, 1, DxgiFormat::R8G8B8A8_UNORM);
        header.resource_dimension = ResourceDimension::Texture1D;
        let original = dds_bytes(&Header::Dx10(header), &[0x7f; 16 * 4]);
        let texture = Texture::from_bytes(&original).unwrap();
        let saved = texture.to_bytes().unwrap();
        let roundtrip =
            Header::read(&mut Cursor::new(saved.as_slice()), &ParseOptions::default()).unwrap();

        assert_eq!(
            roundtrip.dx10().unwrap().resource_dimension,
            ResourceDimension::Texture1D
        );
        assert_eq!(texture.data, [0x7f; 16 * 4]);
    }

    #[test]
    fn bc6h_decompression_and_recompression_preserve_hdr_range() {
        let mut texture = Texture::create(TextureInfo {
            width: 4,
            height: 4,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R32G32B32A32Float,
            ..TextureInfo::default()
        })
        .unwrap();
        for pixel in texture.data.chunks_exact_mut(16) {
            pixel[..4].copy_from_slice(&4.0f32.to_le_bytes());
            pixel[4..8].copy_from_slice(&2.0f32.to_le_bytes());
            pixel[8..12].copy_from_slice(&1.0f32.to_le_bytes());
            pixel[12..16].copy_from_slice(&1.0f32.to_le_bytes());
        }
        assert_eq!(
            texture.mip_rgbaf32(0, 0).unwrap()[..4],
            [4.0, 2.0, 1.0, 1.0]
        );

        texture.convert(Format::Bc6hUf16).unwrap();
        texture.decompress().unwrap();
        assert_eq!(texture.format, Format::R32G32B32A32Float);
        assert!(rgba32f_red_max(&texture) > 1.0);

        texture.resize(2, 2).unwrap();
        assert_eq!(texture.format, Format::R32G32B32A32Float);
        assert!(rgba32f_red_max(&texture) > 1.0);

        texture.convert(Format::Bc6hUf16).unwrap();
        texture.decompress().unwrap();
        assert!(rgba32f_red_max(&texture) > 1.0);
    }

    fn rgba32f_red_max(texture: &Texture) -> f32 {
        texture
            .data
            .chunks_exact(16)
            .map(|pixel| f32::from_le_bytes(pixel[..4].try_into().unwrap()))
            .fold(f32::NEG_INFINITY, f32::max)
    }

    #[test]
    fn resizing_snorm_filters_signed_values() {
        let mut texture = Texture::create(TextureInfo {
            width: 4,
            height: 4,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8Snorm,
            ..TextureInfo::default()
        })
        .unwrap();
        for y in 0..4 {
            for x in 0..4 {
                texture.data[(y * 4 + x) as usize] = if (x + y) % 2 == 0 {
                    (-127i8) as u8
                } else {
                    127
                };
            }
        }

        texture.resize(2, 2).unwrap();

        assert_eq!(texture.format, Format::R8Snorm);
        assert!(texture.data.iter().all(|value| *value as i8 == 0));
    }

    #[test]
    fn volume_mips_decode_and_convert_in_mip_major_order() {
        let mut texture = Texture::create(TextureInfo {
            width: 8,
            height: 8,
            depth: 4,
            array_size: 1,
            mip_levels: 3,
            format: Format::R8Unorm,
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

        texture.convert(Format::Bc4Unorm).unwrap();
        texture.decompress().unwrap();
        assert_eq!(texture.format, Format::R8Unorm);
        assert_eq!(texture.data.len(), 256 + 32 + 4);
        for (mip, value) in [(0, 32), (1, 96), (2, 160)] {
            let decoded = texture.mip_rgba8(0, mip).unwrap();
            assert!(decoded
                .chunks_exact(4)
                .all(|pixel| pixel[0].abs_diff(value) <= 4));
        }
    }

    #[test]
    fn legacy_compatible_formats_use_directxtex_style_headers() {
        for (format, expected_flags, expected_fourcc) in [
            (Format::R8Unorm, PixelFormatFlags::LUMINANCE, None),
            (
                Format::Rgba8Unorm,
                PixelFormatFlags::RGB | PixelFormatFlags::ALPHAPIXELS,
                None,
            ),
            (
                Format::Bc1Unorm,
                PixelFormatFlags::FOURCC,
                Some(FourCC::DXT1),
            ),
            (
                Format::Bc2Unorm,
                PixelFormatFlags::FOURCC,
                Some(FourCC::DXT3),
            ),
            (
                Format::Bc3Unorm,
                PixelFormatFlags::FOURCC,
                Some(FourCC::DXT5),
            ),
            (
                Format::Bc4Unorm,
                PixelFormatFlags::FOURCC,
                Some(FourCC::BC4U),
            ),
            (
                Format::Bc5Unorm,
                PixelFormatFlags::FOURCC,
                Some(FourCC::ATI2),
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
            let header = texture.dds_header().unwrap();

            let legacy = header.dx9().expect("legacy DDS header");
            let actual_flags = match &legacy.pixel_format {
                Dx9PixelFormat::FourCC(_) => PixelFormatFlags::FOURCC,
                Dx9PixelFormat::Mask(mask) => mask.flags,
            };
            assert_eq!(actual_flags, expected_flags, "{format:?}");
            let actual_fourcc = match &legacy.pixel_format {
                Dx9PixelFormat::FourCC(fourcc) => Some(*fourcc),
                Dx9PixelFormat::Mask(_) => None,
            };
            assert_eq!(actual_fourcc, expected_fourcc, "{format:?}");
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
            format: Format::R8Unorm,
            ..TextureInfo::default()
        })
        .unwrap()
        .dds_header()
        .unwrap();
        let Dx9PixelFormat::Mask(mask) = &r8.dx9().unwrap().pixel_format else {
            panic!("R8 should use a legacy luminance mask")
        };
        assert_eq!(mask.rgb_bit_count, RgbBitCount::Count8);
        assert_eq!(mask.r_bit_mask, 0xff);
    }

    #[test]
    fn legacy_luminance_r8_dds_roundtrips() {
        let mut texture = Texture::create(TextureInfo {
            width: 8,
            height: 8,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8Unorm,
            ..TextureInfo::default()
        })
        .unwrap();
        for (index, pixel) in texture.data.iter_mut().enumerate() {
            *pixel = index as u8;
        }

        let saved = texture.to_bytes().unwrap();
        let loaded = Texture::from_bytes(&saved).unwrap();
        assert_eq!(loaded.format, Format::R8Unorm);
        assert_eq!(loaded.data, texture.data);
        assert_eq!(loaded.to_bytes().unwrap(), saved);
    }

    #[test]
    fn legacy_luminance_r16_remains_processable() {
        let header = legacy_mask_header(
            4,
            4,
            PixelFormatFlags::LUMINANCE,
            RgbBitCount::Count16,
            [0xffff, 0, 0, 0],
        );
        let texture = Texture::from_bytes(&dds_bytes(&header, &[0xff; 4 * 4 * 2])).unwrap();
        assert_eq!(texture.format, Format::R16Unorm);
        assert!(texture
            .mip_rgba8(0, 0)
            .unwrap()
            .chunks_exact(4)
            .all(|pixel| pixel == [255, 255, 255, 255]));
    }

    #[test]
    fn legacy_rgb24_is_normalized_to_rgba8() {
        let header = legacy_mask_header(
            1,
            1,
            PixelFormatFlags::RGB,
            RgbBitCount::Count24,
            [0xff00_00, 0x00ff_00, 0x0000_ff, 0],
        );
        let texture = Texture::from_bytes(&dds_bytes(&header, &[0x10, 0x20, 0x30])).unwrap();
        assert_eq!(texture.format, Format::Rgba8Unorm);
        assert_eq!(texture.data, [0x30, 0x20, 0x10, 0xff]);
    }

    #[test]
    fn unsupported_legacy_luminance_alpha_dds_roundtrips_unchanged() {
        let header = legacy_mask_header(
            4,
            4,
            PixelFormatFlags::LUMINANCE | PixelFormatFlags::ALPHAPIXELS,
            RgbBitCount::Count16,
            [0x00ff, 0, 0, 0xff00],
        );
        let payload = (0..4 * 4 * 2).map(|value| value as u8).collect::<Vec<_>>();
        let original = dds_bytes(&header, &payload);
        let texture = Texture::from_bytes(&original).unwrap();
        assert_eq!(texture.format, Format::Unknown);
        assert_eq!(texture.to_bytes().unwrap(), original);
        assert_eq!(texture.mip_rgba8(0, 0), Err(TextureError::BadInput));
    }

    #[test]
    fn unsupported_dxgi_surface_loads_and_saves_without_losing_bytes() {
        let header = Header::Dx10(Dx10Header::new_image(4, 4, DxgiFormat::R8G8B8A8_UINT));
        let payload = (0..4 * 4 * 4).map(|value| value as u8).collect::<Vec<_>>();
        let original = dds_bytes(&header, &payload);
        let texture = Texture::from_bytes(&original).unwrap();
        assert_eq!(texture.format, Format::Unknown);

        let saved = texture.to_bytes().unwrap();
        assert_eq!(saved, original);
        let roundtrip = Texture::from_bytes(&saved).unwrap();
        assert_eq!(roundtrip.format, Format::Unknown);
        assert_eq!(roundtrip.data, texture.data);
    }

    #[test]
    fn typeless_bc1_keeps_its_format_and_can_be_decompressed() {
        let header = Header::Dx10(Dx10Header::new_image(4, 4, DxgiFormat::BC1_TYPELESS));
        let original = dds_bytes(&header, &[0; 8]);
        let mut texture = Texture::from_bytes(&original).unwrap();

        assert_eq!(texture.format, Format::Bc1Typeless);
        let saved = texture.to_bytes().unwrap();
        let saved_header =
            Header::read(&mut Cursor::new(saved.as_slice()), &ParseOptions::default()).unwrap();
        assert_eq!(
            saved_header.dx10().unwrap().dxgi_format,
            DxgiFormat::BC1_TYPELESS
        );

        texture.decompress().unwrap();
        assert_eq!(texture.format, Format::Rgba8Unorm);
        assert_eq!(texture.data.len(), 4 * 4 * 4);
    }

    #[test]
    fn dx10_metadata_preserves_alpha_mode_and_cube_arrays() {
        let alpha_texture = Texture::create(TextureInfo {
            width: 8,
            height: 8,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::Rgba8Unorm,
            alpha_mode: AlphaMode::Opaque as u32,
            ..TextureInfo::default()
        })
        .unwrap();
        let alpha_dds = alpha_texture.dds_header().unwrap();
        assert_eq!(alpha_dds.dx10().unwrap().alpha_mode, AlphaMode::Opaque);

        let cube_array = Texture::create(TextureInfo {
            width: 4,
            height: 4,
            depth: 1,
            array_size: 2,
            mip_levels: 1,
            format: Format::Bc7Unorm,
            is_cubemap: 1,
            ..TextureInfo::default()
        })
        .unwrap();
        let cube_dds = cube_array.dds_header().unwrap();
        let header10 = cube_dds.dx10().unwrap();
        assert_eq!(header10.array_size, 2);
        assert!(header10.misc_flag.contains(MiscFlags::TEXTURE_CUBE));
        let cube_bytes = cube_array.to_bytes().unwrap();
        assert_eq!(Texture::from_bytes(&cube_bytes).unwrap().layers, 12);
    }

    #[test]
    fn transparent_alpha_updates_dds_alpha_mode() {
        let mut texture = Texture::create(TextureInfo {
            width: 4,
            height: 4,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::Rgba8Unorm,
            alpha_mode: AlphaMode::Opaque as u32,
            ..TextureInfo::default()
        })
        .unwrap();
        texture.data.fill(255);

        texture.make_transparent_alpha().unwrap();

        assert_eq!(texture.alpha_mode, AlphaMode::Straight as u32);
        let saved = texture.to_bytes().unwrap();
        let loaded = Texture::from_bytes(&saved).unwrap();
        assert_eq!(loaded.alpha_mode, AlphaMode::Straight as u32);
        assert!(!loaded.alpha_all_opaque().unwrap());
        assert!(loaded
            .mip_rgba8(0, 0)
            .unwrap()
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 0));
    }

    #[test]
    fn bc7_conversion_preserves_single_channel_brightness() {
        let mut texture = Texture::create(TextureInfo {
            width: 16,
            height: 16,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::R8Unorm,
            ..TextureInfo::default()
        })
        .unwrap();
        texture.data.fill(128);
        texture.convert(Format::Bc7Unorm).unwrap();
        let decoded = texture.mip_rgba8(0, 0).unwrap();
        let max_red_error = decoded
            .chunks_exact(4)
            .map(|pixel| pixel[0].abs_diff(128))
            .max()
            .unwrap();
        assert!(
            max_red_error <= 16,
            "BC7 changed constant red value by {max_red_error}"
        );
    }

    #[test]
    fn generated_mips_use_complete_chain_and_retain_layers() {
        let mut texture = Texture::create(TextureInfo {
            width: 8,
            height: 4,
            depth: 1,
            array_size: 2,
            mip_levels: 1,
            format: Format::R8Unorm,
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
            format: Format::Rgba8Unorm,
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
}
