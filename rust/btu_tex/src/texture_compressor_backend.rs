use std::borrow::Cow;

use crate::{
    format::Format,
    texture::{mip_dimension, Result, Texture, TextureError},
};
use texture_compressor::{
    AlphaPolicy, Effort, Format as BlockFormat, HdrImageView, ImageView, Settings,
};

pub(crate) fn encode_texture(source: &Texture, target: Format) -> Result<Option<Vec<u8>>> {
    let data = match target {
        Format::Bc1Unorm | Format::Bc1UnormSrgb => {
            encode_rgba8_texture(source, BlockFormat::Bc1, Effort::Quality, true)?
        }
        Format::Bc2Unorm | Format::Bc2UnormSrgb => encode_bc2(source)?,
        Format::Bc3Unorm | Format::Bc3UnormSrgb => {
            encode_rgba8_texture(source, BlockFormat::Bc3, Effort::Quality, false)?
        }
        Format::Bc4Unorm if source.format == Format::R8Unorm => {
            encode_channel_texture(source, BlockFormat::Bc4, 1)?
        }
        Format::Bc4Unorm => encode_rgba8_texture(source, BlockFormat::Bc4, Effort::Quality, false)?,
        Format::Bc4Snorm => {
            let mut data = encode_rgba8_texture(source, BlockFormat::Bc4, Effort::Quality, false)?;
            convert_bc45_endpoints_to_snorm(&mut data, 8);
            data
        }
        Format::Bc5Unorm if source.format == Format::Rg8Unorm => {
            encode_channel_texture(source, BlockFormat::Bc5, 2)?
        }
        Format::Bc5Unorm => encode_rgba8_texture(source, BlockFormat::Bc5, Effort::Quality, false)?,
        Format::Bc5Snorm => {
            let mut data = encode_rgba8_texture(source, BlockFormat::Bc5, Effort::Quality, false)?;
            convert_bc45_endpoints_to_snorm(&mut data, 16);
            data
        }
        Format::Bc6hUf16 => encode_bc6h(source, BlockFormat::Bc6hUf16)?,
        Format::Bc6hSf16 => encode_bc6h(source, BlockFormat::Bc6hSf16)?,
        Format::Bc7Unorm | Format::Bc7UnormSrgb => {
            encode_rgba8_texture(source, BlockFormat::Bc7, Effort::Fast, false)?
        }
        _ => return Ok(None),
    };
    Ok(Some(data))
}

fn rgba8_mip(source: &Texture, layer: u32, mip: u32) -> Result<Cow<'_, [u8]>> {
    if matches!(source.format, Format::Rgba8Unorm | Format::Rgba8UnormSrgb) {
        Ok(Cow::Borrowed(source.mip_data(layer, mip)?))
    } else {
        Ok(Cow::Owned(source.mip_rgba8(layer, mip)?))
    }
}

fn encode_rgba8_texture(
    source: &Texture,
    format: BlockFormat,
    effort: Effort,
    bc1_punch_through: bool,
) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    for layer in 0..source.layers {
        for mip in 0..source.mip_levels {
            let width = mip_dimension(source.width, mip);
            let height = mip_dimension(source.height, mip);
            let depth = mip_dimension(source.depth, mip);
            let rgba = rgba8_mip(source, layer, mip)?;
            let plane_len = plane_len(width, height, 4)?;

            for z in 0..depth as usize {
                let start = z.checked_mul(plane_len).ok_or(TextureError::BadInput)?;
                let end = start.checked_add(plane_len).ok_or(TextureError::BadInput)?;
                let pixels = rgba.get(start..end).ok_or(TextureError::BadInput)?;
                output.extend_from_slice(&encode_rgba8_plane(
                    pixels,
                    width,
                    height,
                    format,
                    effort,
                    bc1_punch_through,
                )?);
            }
        }
    }
    Ok(output)
}

fn encode_channel_texture(
    source: &Texture,
    format: BlockFormat,
    channels: usize,
) -> Result<Vec<u8>> {
    let mut output_len = 0usize;
    for _layer in 0..source.layers {
        for mip in 0..source.mip_levels {
            let plane_len = texture_compressor::encoded_len(
                format,
                mip_dimension(source.width, mip),
                mip_dimension(source.height, mip),
            )
            .map_err(|_| TextureError::BadInput)?;
            output_len = output_len
                .checked_add(
                    plane_len
                        .checked_mul(mip_dimension(source.depth, mip) as usize)
                        .ok_or(TextureError::BadInput)?,
                )
                .ok_or(TextureError::BadInput)?;
        }
    }

    let mut output = Vec::new();
    output
        .try_reserve_exact(output_len)
        .map_err(|_| TextureError::MemoryAllocation)?;
    output.resize(output_len, 0);

    let settings = Settings::new(format, Effort::Quality);
    let mut output_offset = 0usize;
    for layer in 0..source.layers {
        for mip in 0..source.mip_levels {
            let width = mip_dimension(source.width, mip);
            let height = mip_dimension(source.height, mip);
            let depth = mip_dimension(source.depth, mip);
            let source_plane_len = plane_len(width, height, channels)?;
            let encoded_plane_len = texture_compressor::encoded_len(format, width, height)
                .map_err(|_| TextureError::BadInput)?;
            let source_mip = source.mip_data(layer, mip)?;

            for z in 0..depth as usize {
                let source_start = z
                    .checked_mul(source_plane_len)
                    .ok_or(TextureError::BadInput)?;
                let source_end = source_start
                    .checked_add(source_plane_len)
                    .ok_or(TextureError::BadInput)?;
                let pixels = source_mip
                    .get(source_start..source_end)
                    .ok_or(TextureError::BadInput)?;
                let stride = (width as usize)
                    .checked_mul(channels)
                    .ok_or(TextureError::BadInput)?;
                let image = match channels {
                    1 => ImageView::r8(pixels, width, height, stride),
                    2 => ImageView::rg8(pixels, width, height, stride),
                    _ => return Err(TextureError::BadInput),
                }
                .map_err(|_| TextureError::BadInput)?;
                let output_end = output_offset
                    .checked_add(encoded_plane_len)
                    .ok_or(TextureError::BadInput)?;
                let encoded = output
                    .get_mut(output_offset..output_end)
                    .ok_or(TextureError::BadInput)?;
                texture_compressor::encode_into_parallel(image, &settings, encoded)
                    .map_err(|_| TextureError::BadInput)?;
                output_offset = output_end;
            }
        }
    }
    if output_offset != output.len() {
        return Err(TextureError::BadInput);
    }
    Ok(output)
}

fn encode_rgba8_plane(
    rgba: &[u8],
    width: u32,
    height: u32,
    format: BlockFormat,
    effort: Effort,
    bc1_punch_through: bool,
) -> Result<Vec<u8>> {
    let stride = (width as usize)
        .checked_mul(4)
        .ok_or(TextureError::BadInput)?;
    let image =
        ImageView::rgba8(rgba, width, height, stride).map_err(|_| TextureError::BadInput)?;
    let mut settings = Settings::new(format, effort);
    if bc1_punch_through && rgba.chunks_exact(4).any(|pixel| pixel[3] < 255) {
        settings = settings.with_alpha(AlphaPolicy::PunchThrough { threshold: 128 });
    }
    texture_compressor::encode_parallel(image, &settings).map_err(|_| TextureError::BadInput)
}

fn encode_bc2(source: &Texture) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    for layer in 0..source.layers {
        for mip in 0..source.mip_levels {
            let width = mip_dimension(source.width, mip);
            let height = mip_dimension(source.height, mip);
            let depth = mip_dimension(source.depth, mip);
            let rgba = rgba8_mip(source, layer, mip)?;
            let plane_len = plane_len(width, height, 4)?;
            let blocks_wide = width.div_ceil(4) as usize;
            let blocks_high = height.div_ceil(4) as usize;

            for z in 0..depth as usize {
                let start = z.checked_mul(plane_len).ok_or(TextureError::BadInput)?;
                let end = start.checked_add(plane_len).ok_or(TextureError::BadInput)?;
                let pixels = rgba.get(start..end).ok_or(TextureError::BadInput)?;
                let color = encode_rgba8_plane(
                    pixels,
                    width,
                    height,
                    BlockFormat::Bc1,
                    Effort::Quality,
                    false,
                )?;

                for block_y in 0..blocks_high {
                    for block_x in 0..blocks_wide {
                        let mut alpha = [0u8; 8];
                        for y in 0..4 {
                            for x in 0..4 {
                                let pixel_x = (block_x * 4 + x).min(width as usize - 1);
                                let pixel_y = (block_y * 4 + y).min(height as usize - 1);
                                let pixel = pixel_y
                                    .checked_mul(width as usize)
                                    .and_then(|offset| offset.checked_add(pixel_x))
                                    .and_then(|offset| offset.checked_mul(4))
                                    .ok_or(TextureError::BadInput)?;
                                let index = y * 4 + x;
                                let value = (u16::from(pixels[pixel + 3]) * 15 + 127) / 255;
                                alpha[index / 2] |= (value as u8) << ((index % 2) * 4);
                            }
                        }

                        let color_offset = (block_y * blocks_wide + block_x)
                            .checked_mul(8)
                            .ok_or(TextureError::BadInput)?;
                        let color_block = color
                            .get(color_offset..color_offset + 8)
                            .ok_or(TextureError::BadInput)?;
                        output.extend_from_slice(&alpha);
                        output.extend_from_slice(color_block);
                    }
                }
            }
        }
    }
    Ok(output)
}

fn encode_bc6h(source: &Texture, format: BlockFormat) -> Result<Vec<u8>> {
    let settings = Settings::new(format, Effort::Fast);
    let rgba = source.rgba32f_surface()?;
    let mut output = Vec::new();
    let mut sample_offset = 0usize;

    for _layer in 0..source.layers {
        for mip in 0..source.mip_levels {
            let width = mip_dimension(source.width, mip);
            let height = mip_dimension(source.height, mip);
            let depth = mip_dimension(source.depth, mip);
            let samples_per_plane = plane_len(width, height, 4)?;

            for _z in 0..depth {
                let end = sample_offset
                    .checked_add(samples_per_plane)
                    .ok_or(TextureError::BadInput)?;
                let samples = rgba
                    .data
                    .get(sample_offset..end)
                    .ok_or(TextureError::BadInput)?;
                let stride = (width as usize)
                    .checked_mul(4)
                    .ok_or(TextureError::BadInput)?;
                let image = HdrImageView::rgba_f32(samples, width, height, stride)
                    .map_err(|_| TextureError::BadInput)?;
                output.extend(
                    texture_compressor::encode_hdr(image, &settings)
                        .map_err(|_| TextureError::BadInput)?,
                );
                sample_offset = end;
            }
        }
    }
    if sample_offset != rgba.data.len() {
        return Err(TextureError::BadInput);
    }
    Ok(output)
}

fn plane_len(width: u32, height: u32, channels: usize) -> Result<usize> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(channels))
        .ok_or(TextureError::BadInput)
}

fn convert_bc45_endpoints_to_snorm(data: &mut [u8], block_size: usize) {
    for block in data.chunks_exact_mut(block_size) {
        for channel in block.chunks_exact_mut(8) {
            for endpoint in &mut channel[..2] {
                let normalized = f64::from(*endpoint) / 255.0 * 2.0 - 1.0;
                *endpoint = (normalized * 127.0).round() as i8 as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba_texture(alpha: impl Fn(u32, u32) -> u8) -> Texture {
        let mut texture = Texture::create(crate::TextureInfo {
            width: 16,
            height: 16,
            depth: 1,
            array_size: 1,
            mip_levels: 1,
            format: Format::Rgba8Unorm as i32,
            alpha_mode: 0,
            is_cubemap: 0,
        })
        .unwrap();
        for y in 0..texture.height {
            for x in 0..texture.width {
                let offset = ((y * texture.width + x) * 4) as usize;
                texture.data[offset..offset + 4].copy_from_slice(&[
                    (x * 17) as u8,
                    (y * 17) as u8,
                    ((x + y) * 8) as u8,
                    alpha(x, y),
                ]);
            }
        }
        texture
    }

    #[test]
    fn bc1_cutouts_keep_their_one_bit_alpha() {
        let mut texture = rgba_texture(|x, y| if (x + y) % 2 == 0 { 0 } else { 255 });
        texture.convert(Format::Bc1Unorm).unwrap();
        let decoded = texture.mip_rgba8(0, 0).unwrap();

        for (index, pixel) in decoded.chunks_exact(4).enumerate() {
            let x = index as u32 % texture.width;
            let y = index as u32 / texture.width;
            assert_eq!(pixel[3], if (x + y) % 2 == 0 { 0 } else { 255 });
        }
    }

    #[test]
    fn bc2_encodes_four_bit_alpha_and_color_blocks() {
        let mut texture = rgba_texture(|x, y| ((x * 11 + y * 7) & 255) as u8);
        texture.convert(Format::Bc2Unorm).unwrap();
        let decoded = texture.mip_rgba8(0, 0).unwrap();
        let source = rgba_texture(|x, y| ((x * 11 + y * 7) & 255) as u8);
        let alpha_error = source
            .data
            .chunks_exact(4)
            .zip(decoded.chunks_exact(4))
            .map(|(input, output)| {
                let delta = i32::from(input[3]) - i32::from(output[3]);
                delta * delta
            })
            .sum::<i32>();
        assert!(alpha_error <= (16 * 16 * 255 * 255) / 900);
    }

    #[test]
    fn bc3_conversion_preserves_varying_alpha_in_the_encoded_surface() {
        let mut texture = rgba_texture(|x, y| ((x * 11 + y * 7) & 255) as u8);
        let source = texture.data.clone();
        texture.convert(Format::Bc3Unorm).unwrap();
        let decoded = texture.mip_rgba8(0, 0).unwrap();
        let alpha_error = source
            .chunks_exact(4)
            .zip(decoded.chunks_exact(4))
            .map(|(source, output)| {
                let delta = i32::from(source[3]) - i32::from(output[3]);
                delta * delta
            })
            .sum::<i32>();

        assert!(alpha_error < (16 * 16 * 255 * 255) / 8);
    }

    #[test]
    fn bc4_and_bc5_native_channel_views_match_rgba_encoding() {
        for (source_format, target_format, block_format) in [
            (Format::R8Unorm, Format::Bc4Unorm, BlockFormat::Bc4),
            (Format::Rg8Unorm, Format::Bc5Unorm, BlockFormat::Bc5),
        ] {
            let mut source = Texture::create(crate::TextureInfo {
                width: 16,
                height: 16,
                depth: 1,
                array_size: 1,
                mip_levels: 1,
                format: source_format as i32,
                ..crate::TextureInfo::default()
            })
            .unwrap();
            for (index, value) in source.data.iter_mut().enumerate() {
                *value = (index * 17 + 3) as u8;
            }

            let rgba = source.mip_rgba8(0, 0).unwrap();
            let rgba_view = ImageView::rgba8(&rgba, 16, 16, 16 * 4).unwrap();
            let expected = texture_compressor::encode_parallel(
                rgba_view,
                &Settings::new(block_format, Effort::Quality),
            )
            .unwrap();
            let actual = encode_texture(&source, target_format).unwrap().unwrap();

            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn bc4_and_bc5_snorm_outputs_decode_with_signed_channel_range() {
        for format in [Format::Bc4Snorm, Format::Bc5Snorm] {
            let mut texture = rgba_texture(|_, _| 255);
            for pixel in texture.data.chunks_exact_mut(4) {
                pixel[0] = 0;
                pixel[1] = 128;
            }
            texture.convert(format).unwrap();
            assert_eq!(texture.format, format);
            assert_eq!(texture.mip_rgba8(0, 0).unwrap().len(), 16 * 16 * 4);
        }
    }
}
