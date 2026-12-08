use ::dds::header::DxgiFormat;

mod dds;

#[cfg(test)]
mod tests;

/// A texture format with its exact DXGI identity.
///
/// `dds::Format::from_dxgi` normalizes typeless and sRGB variants for decoding.
/// This wrapper keeps the original DXGI value so DDS roundtrips retain it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Format(DxgiFormat);

impl Default for Format {
    fn default() -> Self {
        Self::Unknown
    }
}

#[allow(non_upper_case_globals)]
impl Format {
    pub const Unknown: Self = Self(DxgiFormat::UNKNOWN);
    pub const R32G32B32A32Typeless: Self = Self(DxgiFormat::R32G32B32A32_TYPELESS);
    pub const R32G32B32A32Float: Self = Self(DxgiFormat::R32G32B32A32_FLOAT);
    pub const R32G32B32Typeless: Self = Self(DxgiFormat::R32G32B32_TYPELESS);
    pub const R32G32B32Float: Self = Self(DxgiFormat::R32G32B32_FLOAT);
    pub const R16G16B16A16Typeless: Self = Self(DxgiFormat::R16G16B16A16_TYPELESS);
    pub const R16G16B16A16Float: Self = Self(DxgiFormat::R16G16B16A16_FLOAT);
    pub const R16G16B16A16Unorm: Self = Self(DxgiFormat::R16G16B16A16_UNORM);
    pub const R16G16B16A16Snorm: Self = Self(DxgiFormat::R16G16B16A16_SNORM);
    pub const R32G32Typeless: Self = Self(DxgiFormat::R32G32_TYPELESS);
    pub const R32G32Float: Self = Self(DxgiFormat::R32G32_FLOAT);
    pub const R10G10B10A2Typeless: Self = Self(DxgiFormat::R10G10B10A2_TYPELESS);
    pub const R10G10B10A2Unorm: Self = Self(DxgiFormat::R10G10B10A2_UNORM);
    pub const R11G11B10Float: Self = Self(DxgiFormat::R11G11B10_FLOAT);
    pub const Rgba8Typeless: Self = Self(DxgiFormat::R8G8B8A8_TYPELESS);
    pub const Rgba8Unorm: Self = Self(DxgiFormat::R8G8B8A8_UNORM);
    pub const Rgba8UnormSrgb: Self = Self(DxgiFormat::R8G8B8A8_UNORM_SRGB);
    pub const Rgba8Snorm: Self = Self(DxgiFormat::R8G8B8A8_SNORM);
    pub const R16G16Typeless: Self = Self(DxgiFormat::R16G16_TYPELESS);
    pub const R16G16Float: Self = Self(DxgiFormat::R16G16_FLOAT);
    pub const R16G16Unorm: Self = Self(DxgiFormat::R16G16_UNORM);
    pub const R16G16Snorm: Self = Self(DxgiFormat::R16G16_SNORM);
    pub const R32Typeless: Self = Self(DxgiFormat::R32_TYPELESS);
    pub const R32Float: Self = Self(DxgiFormat::R32_FLOAT);
    pub const Rg8Typeless: Self = Self(DxgiFormat::R8G8_TYPELESS);
    pub const Rg8Unorm: Self = Self(DxgiFormat::R8G8_UNORM);
    pub const Rg8Snorm: Self = Self(DxgiFormat::R8G8_SNORM);
    pub const R16Typeless: Self = Self(DxgiFormat::R16_TYPELESS);
    pub const R16Float: Self = Self(DxgiFormat::R16_FLOAT);
    pub const R16Unorm: Self = Self(DxgiFormat::R16_UNORM);
    pub const R16Snorm: Self = Self(DxgiFormat::R16_SNORM);
    pub const R8Typeless: Self = Self(DxgiFormat::R8_TYPELESS);
    pub const R8Unorm: Self = Self(DxgiFormat::R8_UNORM);
    pub const R8Snorm: Self = Self(DxgiFormat::R8_SNORM);
    pub const A8Unorm: Self = Self(DxgiFormat::A8_UNORM);
    pub const R9G9B9E5SharedExp: Self = Self(DxgiFormat::R9G9B9E5_SHAREDEXP);
    pub const R8G8B8G8Unorm: Self = Self(DxgiFormat::R8G8_B8G8_UNORM);
    pub const G8R8G8B8Unorm: Self = Self(DxgiFormat::G8R8_G8B8_UNORM);
    pub const Bc1Typeless: Self = Self(DxgiFormat::BC1_TYPELESS);
    pub const Bc1Unorm: Self = Self(DxgiFormat::BC1_UNORM);
    pub const Bc1UnormSrgb: Self = Self(DxgiFormat::BC1_UNORM_SRGB);
    pub const Bc2Typeless: Self = Self(DxgiFormat::BC2_TYPELESS);
    pub const Bc2Unorm: Self = Self(DxgiFormat::BC2_UNORM);
    pub const Bc2UnormSrgb: Self = Self(DxgiFormat::BC2_UNORM_SRGB);
    pub const Bc3Typeless: Self = Self(DxgiFormat::BC3_TYPELESS);
    pub const Bc3Unorm: Self = Self(DxgiFormat::BC3_UNORM);
    pub const Bc3UnormSrgb: Self = Self(DxgiFormat::BC3_UNORM_SRGB);
    pub const Bc4Typeless: Self = Self(DxgiFormat::BC4_TYPELESS);
    pub const Bc4Unorm: Self = Self(DxgiFormat::BC4_UNORM);
    pub const Bc4Snorm: Self = Self(DxgiFormat::BC4_SNORM);
    pub const Bc5Typeless: Self = Self(DxgiFormat::BC5_TYPELESS);
    pub const Bc5Unorm: Self = Self(DxgiFormat::BC5_UNORM);
    pub const Bc5Snorm: Self = Self(DxgiFormat::BC5_SNORM);
    pub const B5G6R5Unorm: Self = Self(DxgiFormat::B5G6R5_UNORM);
    pub const B5G5R5A1Unorm: Self = Self(DxgiFormat::B5G5R5A1_UNORM);
    pub const Bgra8Typeless: Self = Self(DxgiFormat::B8G8R8A8_TYPELESS);
    pub const Bgra8Unorm: Self = Self(DxgiFormat::B8G8R8A8_UNORM);
    pub const Bgrx8Typeless: Self = Self(DxgiFormat::B8G8R8X8_TYPELESS);
    pub const Bgrx8Unorm: Self = Self(DxgiFormat::B8G8R8X8_UNORM);
    pub const R10G10B10XrBiasA2Unorm: Self = Self(DxgiFormat::R10G10B10_XR_BIAS_A2_UNORM);
    pub const Bgra8UnormSrgb: Self = Self(DxgiFormat::B8G8R8A8_UNORM_SRGB);
    pub const Bgrx8UnormSrgb: Self = Self(DxgiFormat::B8G8R8X8_UNORM_SRGB);
    pub const Bc6hTypeless: Self = Self(DxgiFormat::BC6H_TYPELESS);
    pub const Bc6hUf16: Self = Self(DxgiFormat::BC6H_UF16);
    pub const Bc6hSf16: Self = Self(DxgiFormat::BC6H_SF16);
    pub const Bc7Typeless: Self = Self(DxgiFormat::BC7_TYPELESS);
    pub const Bc7Unorm: Self = Self(DxgiFormat::BC7_UNORM);
    pub const Bc7UnormSrgb: Self = Self(DxgiFormat::BC7_UNORM_SRGB);
    pub const Ayuv: Self = Self(DxgiFormat::AYUV);
    pub const Y410: Self = Self(DxgiFormat::Y410);
    pub const Y416: Self = Self(DxgiFormat::Y416);
    pub const Yuy2: Self = Self(DxgiFormat::YUY2);
    pub const Y210: Self = Self(DxgiFormat::Y210);
    pub const Y216: Self = Self(DxgiFormat::Y216);
    pub const B4G4R4A4Unorm: Self = Self(DxgiFormat::B4G4R4A4_UNORM);

    /// Keep a typed DXGI format without translating or normalizing it.
    pub const fn from_dxgi(value: DxgiFormat) -> Self {
        Self(value)
    }

    pub(crate) const fn dxgi_format(self) -> DxgiFormat {
        self.0
    }

    /// Return the exact DXGI value, or `None` for the unknown sentinel.
    pub const fn to_dxgi(self) -> Option<DxgiFormat> {
        match self.0 {
            DxgiFormat::UNKNOWN => None,
            value => Some(value),
        }
    }

    pub const fn has_alpha(self) -> bool {
        self.0.has_alpha()
    }

    pub const fn is_bc4(self) -> bool {
        matches!(
            self.0,
            DxgiFormat::BC4_TYPELESS | DxgiFormat::BC4_UNORM | DxgiFormat::BC4_SNORM
        )
    }

    pub const fn is_bc5(self) -> bool {
        matches!(
            self.0,
            DxgiFormat::BC5_TYPELESS | DxgiFormat::BC5_UNORM | DxgiFormat::BC5_SNORM
        )
    }

    pub const fn is_bc6(self) -> bool {
        matches!(
            self.0,
            DxgiFormat::BC6H_TYPELESS | DxgiFormat::BC6H_UF16 | DxgiFormat::BC6H_SF16
        )
    }
}
