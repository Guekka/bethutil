use fast_image_resize::{
    images::{Image, ImageRef},
    FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer,
};
use rayon::prelude::*;

use super::dds::texture_data_size;
use super::{mip_count, Result, Texture, TextureError};
use crate::format::Format;
use ::dds::header::ResourceDimension;

impl Texture {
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
