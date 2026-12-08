use ::dds::{header::DxgiFormat, Format as DdsFormat};

mod dds;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FormatKind {
    Dds(DdsFormat),
    Unsupported(DxgiFormat),
}

/// A texture format normalized to the canonical format understood by `dds`.
/// Unsupported DXGI formats retain their typed identity for opaque roundtrips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Format(FormatKind);

impl Default for Format {
    fn default() -> Self {
        Self::Unknown
    }
}

#[allow(non_upper_case_globals)]
impl Format {
    pub const Unknown: Self = Self(FormatKind::Unsupported(DxgiFormat::UNKNOWN));

    pub const R32G32B32A32Float: Self = Self(FormatKind::Dds(DdsFormat::R32G32B32A32_FLOAT));
    pub const R32G32B32Float: Self = Self(FormatKind::Dds(DdsFormat::R32G32B32_FLOAT));
    pub const R16G16B16A16Float: Self = Self(FormatKind::Dds(DdsFormat::R16G16B16A16_FLOAT));
    pub const R16G16B16A16Unorm: Self = Self(FormatKind::Dds(DdsFormat::R16G16B16A16_UNORM));
    pub const R16G16B16A16Snorm: Self = Self(FormatKind::Dds(DdsFormat::R16G16B16A16_SNORM));
    pub const R32G32Float: Self = Self(FormatKind::Dds(DdsFormat::R32G32_FLOAT));
    pub const R10G10B10A2Unorm: Self = Self(FormatKind::Dds(DdsFormat::R10G10B10A2_UNORM));
    pub const R11G11B10Float: Self = Self(FormatKind::Dds(DdsFormat::R11G11B10_FLOAT));
    pub const Rgba8Unorm: Self = Self(FormatKind::Dds(DdsFormat::R8G8B8A8_UNORM));
    pub const Rgba8Snorm: Self = Self(FormatKind::Dds(DdsFormat::R8G8B8A8_SNORM));
    pub const R16G16Float: Self = Self(FormatKind::Dds(DdsFormat::R16G16_FLOAT));
    pub const R16G16Unorm: Self = Self(FormatKind::Dds(DdsFormat::R16G16_UNORM));
    pub const R16G16Snorm: Self = Self(FormatKind::Dds(DdsFormat::R16G16_SNORM));
    pub const R32Float: Self = Self(FormatKind::Dds(DdsFormat::R32_FLOAT));
    pub const Rg8Unorm: Self = Self(FormatKind::Dds(DdsFormat::R8G8_UNORM));
    pub const Rg8Snorm: Self = Self(FormatKind::Dds(DdsFormat::R8G8_SNORM));
    pub const R16Float: Self = Self(FormatKind::Dds(DdsFormat::R16_FLOAT));
    pub const R16Unorm: Self = Self(FormatKind::Dds(DdsFormat::R16_UNORM));
    pub const R16Snorm: Self = Self(FormatKind::Dds(DdsFormat::R16_SNORM));
    pub const R8Unorm: Self = Self(FormatKind::Dds(DdsFormat::R8_UNORM));
    pub const R8Snorm: Self = Self(FormatKind::Dds(DdsFormat::R8_SNORM));
    pub const A8Unorm: Self = Self(FormatKind::Dds(DdsFormat::A8_UNORM));
    pub const R9G9B9E5SharedExp: Self = Self(FormatKind::Dds(DdsFormat::R9G9B9E5_SHAREDEXP));
    pub const R8G8B8G8Unorm: Self = Self(FormatKind::Dds(DdsFormat::R8G8_B8G8_UNORM));
    pub const G8R8G8B8Unorm: Self = Self(FormatKind::Dds(DdsFormat::G8R8_G8B8_UNORM));
    pub const Bc1Unorm: Self = Self(FormatKind::Dds(DdsFormat::BC1_UNORM));
    pub const Bc2Unorm: Self = Self(FormatKind::Dds(DdsFormat::BC2_UNORM));
    pub const Bc3Unorm: Self = Self(FormatKind::Dds(DdsFormat::BC3_UNORM));
    pub const Bc4Unorm: Self = Self(FormatKind::Dds(DdsFormat::BC4_UNORM));
    pub const Bc4Snorm: Self = Self(FormatKind::Dds(DdsFormat::BC4_SNORM));
    pub const Bc5Unorm: Self = Self(FormatKind::Dds(DdsFormat::BC5_UNORM));
    pub const Bc5Snorm: Self = Self(FormatKind::Dds(DdsFormat::BC5_SNORM));
    pub const Bc6hUf16: Self = Self(FormatKind::Dds(DdsFormat::BC6H_UF16));
    pub const Bc6hSf16: Self = Self(FormatKind::Dds(DdsFormat::BC6H_SF16));
    pub const Bc7Unorm: Self = Self(FormatKind::Dds(DdsFormat::BC7_UNORM));
    pub const B5G6R5Unorm: Self = Self(FormatKind::Dds(DdsFormat::B5G6R5_UNORM));
    pub const B5G5R5A1Unorm: Self = Self(FormatKind::Dds(DdsFormat::B5G5R5A1_UNORM));
    pub const Bgra8Unorm: Self = Self(FormatKind::Dds(DdsFormat::B8G8R8A8_UNORM));
    pub const Bgrx8Unorm: Self = Self(FormatKind::Dds(DdsFormat::B8G8R8X8_UNORM));
    pub const R10G10B10XrBiasA2Unorm: Self =
        Self(FormatKind::Dds(DdsFormat::R10G10B10_XR_BIAS_A2_UNORM));
    pub const Ayuv: Self = Self(FormatKind::Dds(DdsFormat::AYUV));
    pub const Y410: Self = Self(FormatKind::Dds(DdsFormat::Y410));
    pub const Y416: Self = Self(FormatKind::Dds(DdsFormat::Y416));
    pub const Yuy2: Self = Self(FormatKind::Dds(DdsFormat::YUY2));
    pub const Y210: Self = Self(FormatKind::Dds(DdsFormat::Y210));
    pub const Y216: Self = Self(FormatKind::Dds(DdsFormat::Y216));
    pub const B4G4R4A4Unorm: Self = Self(FormatKind::Dds(DdsFormat::B4G4R4A4_UNORM));

    /// Normalize typeless and sRGB variants through `dds`' public DXGI mapping.
    pub const fn from_dxgi(value: DxgiFormat) -> Self {
        if let DxgiFormat::R8G8_TYPELESS = value {
            // `dds` currently omits this typeless form, though it is processable as UNORM.
            return Self(FormatKind::Dds(DdsFormat::R8G8_UNORM));
        }

        match DdsFormat::from_dxgi(value) {
            Some(format) => Self(FormatKind::Dds(format)),
            None => Self(FormatKind::Unsupported(value)),
        }
    }

    pub fn to_dxgi(self) -> Option<DxgiFormat> {
        match self.0 {
            FormatKind::Dds(format) => DxgiFormat::try_from(format).ok(),
            FormatKind::Unsupported(DxgiFormat::UNKNOWN) => None,
            FormatKind::Unsupported(format) => Some(format),
        }
    }

    fn known_dds_format(self) -> Option<DdsFormat> {
        match self.0 {
            FormatKind::Dds(format) => Some(format),
            FormatKind::Unsupported(_) => None,
        }
    }

    pub fn has_alpha(self) -> bool {
        self.to_dxgi().map_or(false, DxgiFormat::has_alpha)
    }

    pub const fn is_compressed(self) -> bool {
        use DdsFormat as D;

        matches!(
            self.0,
            FormatKind::Dds(
                D::BC1_UNORM
                    | D::BC2_UNORM
                    | D::BC3_UNORM
                    | D::BC4_UNORM
                    | D::BC4_SNORM
                    | D::BC5_UNORM
                    | D::BC5_SNORM
                    | D::BC6H_UF16
                    | D::BC6H_SF16
                    | D::BC7_UNORM
                    | D::ASTC_4X4_UNORM
                    | D::ASTC_5X4_UNORM
                    | D::ASTC_5X5_UNORM
                    | D::ASTC_6X5_UNORM
                    | D::ASTC_6X6_UNORM
                    | D::ASTC_8X5_UNORM
                    | D::ASTC_8X6_UNORM
                    | D::ASTC_8X8_UNORM
                    | D::ASTC_10X5_UNORM
                    | D::ASTC_10X6_UNORM
                    | D::ASTC_10X8_UNORM
                    | D::ASTC_10X10_UNORM
                    | D::ASTC_12X10_UNORM
                    | D::ASTC_12X12_UNORM
            )
        )
    }

    pub const fn is_bc4(self) -> bool {
        matches!(
            self.0,
            FormatKind::Dds(DdsFormat::BC4_UNORM | DdsFormat::BC4_SNORM)
        )
    }

    pub const fn is_bc5(self) -> bool {
        matches!(
            self.0,
            FormatKind::Dds(DdsFormat::BC5_UNORM | DdsFormat::BC5_SNORM)
        )
    }

    pub const fn is_bc6(self) -> bool {
        matches!(
            self.0,
            FormatKind::Dds(DdsFormat::BC6H_UF16 | DdsFormat::BC6H_SF16)
        )
    }
}
