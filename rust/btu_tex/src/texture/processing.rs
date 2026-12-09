use crate::format::{processable_format, Format, FormatExt};
use ::dds::header::AlphaMode;

use super::{Result, Texture, TextureError};

impl Texture {
    pub(super) fn set_format(&mut self, format: Format) {
        self.format = format;
    }
    pub fn alpha_all_opaque(&self) -> Result<bool> {
        let format = processable_format(self.format).ok_or(TextureError::BadInput)?;
        if !format.has_alpha()
            || AlphaMode::try_from(self.alpha_mode).ok() == Some(AlphaMode::Opaque)
        {
            return Ok(true);
        }
        if format == Format::A8_UNORM {
            return Ok(self.data.iter().all(|alpha| *alpha == 255));
        }
        Ok(self
            .rgba8_surface()?
            .chunks_exact(4)
            .all(|pixel| pixel[3] == 255))
    }

    pub(crate) fn alpha_all_opaque_at_mip(&self, mip: u32) -> Result<bool> {
        let format = processable_format(self.format).ok_or(TextureError::BadInput)?;
        if mip >= self.mip_levels {
            return Err(TextureError::BadInput);
        }
        if !format.has_alpha()
            || AlphaMode::try_from(self.alpha_mode).ok() == Some(AlphaMode::Opaque)
        {
            return Ok(true);
        }
        if format == Format::A8_UNORM {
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

    pub(super) fn decompress_top_mips(&mut self, mip_levels: u32) -> Result<()> {
        let format = processable_format(self.format).ok_or(TextureError::BadInput)?;
        if !format.is_compressed() {
            return Err(TextureError::BadInput);
        }
        if mip_levels == 0 || mip_levels > self.mip_levels {
            return Err(TextureError::BadInput);
        }
        if format.is_bc6() {
            self.data = self.rgba32f_surface_mips(mip_levels)?;
            self.set_format(Format::R32G32B32A32_FLOAT);
            self.mip_levels = mip_levels;
            return Ok(());
        }
        let surface = self.rgba8_surface_mips(mip_levels)?;
        match format {
            Format::BC4_UNORM => {
                self.data = surface.chunks_exact(4).map(|p| p[0]).collect();
                self.set_format(Format::R8_UNORM);
            }
            Format::BC5_UNORM => {
                self.data = surface.chunks_exact(4).flat_map(|p| [p[0], p[1]]).collect();
                self.set_format(Format::R8G8_UNORM);
            }
            _ => {
                self.data = surface;
                self.set_format(Format::R8G8B8A8_UNORM);
            }
        }
        self.mip_levels = mip_levels;
        Ok(())
    }

    pub fn make_transparent_alpha(&mut self) -> Result<()> {
        let format = processable_format(self.format).ok_or(TextureError::BadInput)?;
        if !format.has_alpha() {
            return Err(TextureError::BadInput);
        }
        if format == Format::A8_UNORM {
            self.data.fill(0);
            self.set_format(Format::A8_UNORM);
            self.alpha_mode = AlphaMode::Straight as u32;
            return Ok(());
        }
        let mut surface = self.rgba8_surface()?;
        for pixel in surface.chunks_exact_mut(4) {
            pixel[3] = 0;
        }
        self.data = surface;
        self.set_format(Format::R8G8B8A8_UNORM);
        self.alpha_mode = AlphaMode::Straight as u32;
        Ok(())
    }

    pub fn convert(&mut self, target: Format) -> Result<()> {
        let current = processable_format(self.format).ok_or(TextureError::BadInput)?;
        let target = processable_format(target).ok_or(TextureError::BadInput)?;
        if current == target {
            return Ok(());
        }
        if current.is_compressed() && (self.width < 4 || self.height < 4) {
            return Err(TextureError::BadInput);
        }

        if target.is_compressed() {
            self.data = crate::texture_compressor_backend::encode_texture(self, target)?;
            self.set_format(target);
            return Ok(());
        }

        let rgba = self.rgba8_surface()?;
        self.data = encode_uncompressed(target, &rgba)?;
        self.set_format(target);
        Ok(())
    }
}

fn encode_uncompressed(target: Format, rgba: &[u8]) -> Result<Vec<u8>> {
    let pixels = rgba.chunks_exact(4);
    let mut output = Vec::with_capacity(rgba.len());
    match target {
        Format::R8_UNORM | Format::R8_SNORM => {
            output.extend(pixels.map(|pixel| pixel[0]));
        }
        Format::R8G8_UNORM | Format::R8G8_SNORM => {
            for pixel in pixels {
                output.extend_from_slice(&pixel[..2]);
            }
        }
        Format::R8G8B8A8_UNORM | Format::R8G8B8A8_SNORM => {
            output.extend_from_slice(rgba);
        }
        Format::B8G8R8A8_UNORM => {
            for pixel in pixels {
                output.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
        _ => return Err(TextureError::BadInput),
    }
    Ok(output)
}
