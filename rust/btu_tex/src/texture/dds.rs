use std::io::{Cursor, Write};
use std::path::Path;

use crate::format::Format;
use ::dds::{
    header::{
        AlphaMode, Caps, Caps2, DdsFlags, Dx10Header, Dx9Header, Dx9PixelFormat, DxgiFormat,
        FourCC, Header, MaskPixelFormat, MiscFlags, ParseOptions, PixelFormatFlags, RawHeader,
        ResourceDimension, RgbBitCount,
    },
    ColorFormat, Format as DdsFormat, PixelInfo, Size,
};

use super::surface::decode_subresources;
use super::{mip_count, mip_dimension, Result, Texture, TextureError, TextureInfo};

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

    pub(super) fn dds_header(&self) -> Result<Header> {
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

pub(super) fn format_data_size(
    format: DdsFormat,
    width: u32,
    height: u32,
    depth: u32,
) -> Option<usize> {
    if width == 0 || height == 0 || depth == 0 {
        return None;
    }
    let bytes = PixelInfo::from(format).surface_bytes(Size::new(width, height))?;
    usize::try_from(bytes).ok()?.checked_mul(depth as usize)
}

pub(super) fn texture_data_size(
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
