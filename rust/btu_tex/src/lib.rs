pub mod common;
pub mod dimension;
pub mod format;
pub mod game;
pub mod optimize;
pub mod texture;
mod texture_compressor_backend;

pub use common::{NormalizedPath, MESHES_PREFIX, TEXTURES_PREFIX};
pub use format::{Format, FormatExt};
pub use game::Game;
pub use optimize::{
    compute_texture_steps, guess_texture_type, optimize_texture, BestFormatFor, OptimizationSteps,
    ResizeSpec, Settings, TextureType,
};
pub use texture::{mip_count, mip_dimension, Texture, TextureError, TextureInfo};
