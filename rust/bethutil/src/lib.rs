pub mod common;
pub mod dimension;
pub mod format;
pub mod game;
pub mod optimize;
pub mod texture;
mod texture_compressor_backend;

pub use common::{MESHES_PREFIX, NormalizedPath, TEXTURES_PREFIX};
pub use format::{Format, FormatExt};
pub use game::Game;
pub use optimize::{
    BestFormatFor, OptimizationSteps, ResizeSpec, Settings, TextureType, compute_texture_steps,
    guess_texture_type, optimize_texture,
};
pub use texture::{Texture, TextureError, TextureInfo, mip_count, mip_dimension};
