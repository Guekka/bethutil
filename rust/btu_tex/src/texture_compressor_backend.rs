use std::borrow::Cow;

use crate::{
    format::Format,
    texture::{mip_dimension, Result, Texture, TextureError},
};
use texture_compressor::{Effort, Format as CompressedFormat, ImageView, Settings};

pub(crate) fn encode_texture(source: &Texture, target: Format) -> Result<Option<Vec<u8>>> {
    if !matches!(target, Format::Bc7Unorm | Format::Bc7UnormSrgb) || source.depth != 1 {
        return Ok(None);
    }

    let settings = Settings::new(CompressedFormat::Bc7, Effort::Fast);
    let mut data = Vec::new();
    for layer in 0..source.layers {
        for mip in 0..source.mip_levels {
            let width = mip_dimension(source.width, mip);
            let height = mip_dimension(source.height, mip);
            let rgba = match source.format {
                Format::Rgba8Unorm | Format::Rgba8UnormSrgb => {
                    Cow::Borrowed(source.mip_data(layer, mip)?)
                }
                _ => Cow::Owned(source.mip_rgba8(layer, mip)?),
            };
            let stride = usize::try_from(width)
                .ok()
                .and_then(|width| width.checked_mul(4))
                .ok_or(TextureError::BadInput)?;
            let image = ImageView::rgba8(rgba.as_ref(), width, height, stride)
                .map_err(|_| TextureError::BadInput)?;
            let blocks = texture_compressor::encode_parallel(image, &settings)
                .map_err(|_| TextureError::BadInput)?;
            data.extend_from_slice(&blocks);
        }
    }
    Ok(Some(data))
}
