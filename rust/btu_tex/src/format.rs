mod dds;
mod dxgi;

#[cfg(test)]
mod tests;

/// A texture format recognized by bethutil-tex.
///
/// Typeless DXGI variants stay distinct so whitelist checks and untouched DDS
/// roundtrips preserve the format selected by the input file. Operations use
/// the corresponding typed image format where one is available.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Format {
    #[default]
    Unknown,
    R32G32B32A32Typeless,
    R32G32B32A32Float,
    R32G32B32Typeless,
    R32G32B32Float,
    R16G16B16A16Typeless,
    R16G16B16A16Float,
    R16G16B16A16Unorm,
    R16G16B16A16Snorm,
    R32G32Typeless,
    R32G32Float,
    R10G10B10A2Typeless,
    R10G10B10A2Unorm,
    R11G11B10Float,
    Rgba8Typeless,
    Rgba8Unorm,
    Rgba8UnormSrgb,
    Rgba8Snorm,
    R16G16Typeless,
    R16G16Float,
    R16G16Unorm,
    R16G16Snorm,
    R32Typeless,
    R32Float,
    Rg8Typeless,
    Rg8Unorm,
    Rg8Snorm,
    R16Typeless,
    R16Float,
    R16Unorm,
    R16Snorm,
    R8Typeless,
    R8Unorm,
    R8Snorm,
    A8Unorm,
    R9G9B9E5SharedExp,
    R8G8B8G8Unorm,
    G8R8G8B8Unorm,
    Bc1Typeless,
    Bc1Unorm,
    Bc1UnormSrgb,
    Bc2Typeless,
    Bc2Unorm,
    Bc2UnormSrgb,
    Bc3Typeless,
    Bc3Unorm,
    Bc3UnormSrgb,
    Bc4Typeless,
    Bc4Unorm,
    Bc4Snorm,
    Bc5Typeless,
    Bc5Unorm,
    Bc5Snorm,
    B5G6R5Unorm,
    B5G5R5A1Unorm,
    Bgra8Typeless,
    Bgra8Unorm,
    Bgrx8Typeless,
    Bgrx8Unorm,
    R10G10B10XrBiasA2Unorm,
    Bgra8UnormSrgb,
    Bgrx8UnormSrgb,
    Bc6hTypeless,
    Bc6hUf16,
    Bc6hSf16,
    Bc7Typeless,
    Bc7Unorm,
    Bc7UnormSrgb,
    Ayuv,
    Y410,
    Y416,
    Yuy2,
    Y210,
    Y216,
    B4G4R4A4Unorm,
}
impl Format {
    pub const fn is_compressed(self) -> bool {
        matches!(
            self,
            Self::Bc1Typeless
                | Self::Bc1Unorm
                | Self::Bc1UnormSrgb
                | Self::Bc2Typeless
                | Self::Bc2Unorm
                | Self::Bc2UnormSrgb
                | Self::Bc3Typeless
                | Self::Bc3Unorm
                | Self::Bc3UnormSrgb
                | Self::Bc4Typeless
                | Self::Bc4Unorm
                | Self::Bc4Snorm
                | Self::Bc5Typeless
                | Self::Bc5Unorm
                | Self::Bc5Snorm
                | Self::Bc6hTypeless
                | Self::Bc6hUf16
                | Self::Bc6hSf16
                | Self::Bc7Typeless
                | Self::Bc7Unorm
                | Self::Bc7UnormSrgb
        )
    }

    pub const fn has_alpha(self) -> bool {
        matches!(
            self,
            Self::R32G32B32A32Typeless
                | Self::R32G32B32A32Float
                | Self::R16G16B16A16Typeless
                | Self::R16G16B16A16Float
                | Self::R16G16B16A16Unorm
                | Self::R16G16B16A16Snorm
                | Self::R10G10B10A2Typeless
                | Self::R10G10B10A2Unorm
                | Self::Rgba8Typeless
                | Self::Rgba8Unorm
                | Self::Rgba8UnormSrgb
                | Self::Rgba8Snorm
                | Self::A8Unorm
                | Self::Bc1Typeless
                | Self::Bc1Unorm
                | Self::Bc1UnormSrgb
                | Self::Bc2Typeless
                | Self::Bc2Unorm
                | Self::Bc2UnormSrgb
                | Self::Bc3Typeless
                | Self::Bc3Unorm
                | Self::Bc3UnormSrgb
                | Self::B5G5R5A1Unorm
                | Self::Bgra8Typeless
                | Self::Bgra8Unorm
                | Self::Bgra8UnormSrgb
                | Self::Bc7Typeless
                | Self::Bc7Unorm
                | Self::Bc7UnormSrgb
                | Self::Ayuv
                | Self::Y410
                | Self::Y416
                | Self::B4G4R4A4Unorm
        )
    }

    pub const fn is_bc4(self) -> bool {
        matches!(self, Self::Bc4Typeless | Self::Bc4Unorm | Self::Bc4Snorm)
    }

    pub const fn is_bc5(self) -> bool {
        matches!(self, Self::Bc5Typeless | Self::Bc5Unorm | Self::Bc5Snorm)
    }

    pub const fn is_bc6(self) -> bool {
        matches!(self, Self::Bc6hTypeless | Self::Bc6hUf16 | Self::Bc6hSf16)
    }
}
