use ::dds::header::DxgiFormat;

pub use ::dds::Format;

mod dds;

#[cfg(test)]
mod tests;

pub(crate) use dds::processable_format;

/// Properties that `dds::Format` does not provide.
pub trait FormatExt {
    fn has_alpha(self) -> bool;
    fn is_compressed(self) -> bool;
    fn is_bc6(self) -> bool;
}

impl FormatExt for Format {
    fn has_alpha(self) -> bool {
        DxgiFormat::try_from(self).is_ok_and(DxgiFormat::has_alpha)
    }

    fn is_compressed(self) -> bool {
        use Format as F;

        matches!(
            self,
            F::BC1_UNORM
                | F::BC2_UNORM
                | F::BC3_UNORM
                | F::BC4_UNORM
                | F::BC4_SNORM
                | F::BC5_UNORM
                | F::BC5_SNORM
                | F::BC6H_UF16
                | F::BC6H_SF16
                | F::BC7_UNORM
                | F::ASTC_4X4_UNORM
                | F::ASTC_5X4_UNORM
                | F::ASTC_5X5_UNORM
                | F::ASTC_6X5_UNORM
                | F::ASTC_6X6_UNORM
                | F::ASTC_8X5_UNORM
                | F::ASTC_8X6_UNORM
                | F::ASTC_8X8_UNORM
                | F::ASTC_10X5_UNORM
                | F::ASTC_10X6_UNORM
                | F::ASTC_10X8_UNORM
                | F::ASTC_10X10_UNORM
                | F::ASTC_12X10_UNORM
                | F::ASTC_12X12_UNORM
        )
    }

    fn is_bc6(self) -> bool {
        matches!(self, Format::BC6H_UF16 | Format::BC6H_SF16)
    }
}

pub(crate) const fn from_dxgi(format: DxgiFormat) -> Option<Format> {
    if let DxgiFormat::R8G8_TYPELESS = format {
        // `dds` currently omits this typeless form, though it is processable as UNORM.
        return Some(Format::R8G8_UNORM);
    }

    Format::from_dxgi(format)
}

pub(crate) fn to_dxgi(format: Format) -> Option<DxgiFormat> {
    DxgiFormat::try_from(format).ok()
}
