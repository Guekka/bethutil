use std::borrow::Cow;

use crate::{
    format::Format,
    texture::{mip_dimension, Result, Texture, TextureError},
};
use texture_compressor::{AlphaPolicy, Effort, Format as BlockFormat, ImageView, Settings};

pub(crate) fn encode_texture(source: &Texture, target: Format) -> Result<Option<Vec<u8>>> {
    let data = match target {
        Format::BC1_UNorm | Format::BC1_UNorm_sRGB => {
            encode_rgba8_texture(source, BlockFormat::Bc1, Effort::Quality, true)?
        }
        Format::BC3_UNorm | Format::BC3_UNorm_sRGB => {
            encode_rgba8_texture(source, BlockFormat::Bc3, Effort::Quality, false)?
        }
        Format::BC4_UNorm => {
            encode_rgba8_texture(source, BlockFormat::Bc4, Effort::Quality, false)?
        }
        Format::BC5_UNorm => {
            encode_rgba8_texture(source, BlockFormat::Bc5, Effort::Quality, false)?
        }
        Format::BC7_UNorm | Format::BC7_UNorm_sRGB => {
            encode_rgba8_texture(source, BlockFormat::Bc7, Effort::Fast, false)?
        }
        _ => return Ok(None),
    };
    Ok(Some(data))
}

fn rgba8_mip(source: &Texture, layer: u32, mip: u32) -> Result<Cow<'_, [u8]>> {
    if matches!(
        source.format,
        Format::R8G8B8A8_UNorm | Format::R8G8B8A8_UNorm_sRGB
    ) {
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
                let start = z.checked_mul(plane_len).ok_or(TextureError::SizeOverflow)?;
                let end = start
                    .checked_add(plane_len)
                    .ok_or(TextureError::SizeOverflow)?;
                let pixels = rgba.get(start..end).ok_or_else(|| {
                    TextureError::invalid_data(
                        "RGBA source data is shorter than its texture dimensions",
                    )
                })?;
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
        .ok_or(TextureError::SizeOverflow)?;
    let image = ImageView::rgba8(rgba, width, height, stride).map_err(|source| {
        TextureError::processing(format!("compress texture as {format:?}"), source)
    })?;
    let mut settings = Settings::new(format, effort);
    if bc1_punch_through && rgba.chunks_exact(4).any(|pixel| pixel[3] < 255) {
        settings = settings.with_alpha(AlphaPolicy::PunchThrough { threshold: 128 });
    }
    texture_compressor::encode_parallel(image, &settings).map_err(|source| {
        TextureError::processing(format!("compress texture as {format:?}"), source)
    })
}

fn plane_len(width: u32, height: u32, channels: usize) -> Result<usize> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(channels))
        .ok_or(TextureError::SizeOverflow)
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
            format: Format::R8G8B8A8_UNorm,
            alpha_mode: image_dds::ddsfile::AlphaMode::Unknown,
            is_cubemap: false,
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
        texture.convert(Format::BC1_UNorm).unwrap();
        let decoded = texture.mip_rgba8(0, 0).unwrap();

        for (index, pixel) in decoded.chunks_exact(4).enumerate() {
            let x = index as u32 % texture.width;
            let y = index as u32 / texture.width;
            assert_eq!(pixel[3], if (x + y) % 2 == 0 { 0 } else { 255 });
        }
    }

    #[test]
    fn bc3_conversion_preserves_varying_alpha_in_the_encoded_surface() {
        let mut texture = rgba_texture(|x, y| ((x * 11 + y * 7) & 255) as u8);
        let source = texture.data.clone();
        texture.convert(Format::BC3_UNorm).unwrap();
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
}
