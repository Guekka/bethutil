use super::{from_dxgi, processable_format, to_dxgi, Format, FormatExt};
use ::dds::header::DxgiFormat;

#[test]
fn format_properties_are_typed() {
    assert!(Format::BC1_UNORM.is_compressed());
    assert!(Format::BC7_UNORM.is_compressed());
    assert!(!Format::R8G8B8A8_UNORM.is_compressed());
    assert!(Format::R8G8B8A8_UNORM.has_alpha());
    assert!(Format::AYUV.has_alpha());
    assert!(!Format::B8G8R8X8_UNORM.has_alpha());
}

#[test]
fn dxgi_typeless_and_srgb_variants_normalize_to_dds_formats() {
    for (dxgi, expected) in [
        (DxgiFormat::BC1_TYPELESS, Format::BC1_UNORM),
        (DxgiFormat::BC1_UNORM_SRGB, Format::BC1_UNORM),
        (DxgiFormat::R8G8B8A8_TYPELESS, Format::R8G8B8A8_UNORM),
        (DxgiFormat::R8G8B8A8_UNORM_SRGB, Format::R8G8B8A8_UNORM),
    ] {
        let format = from_dxgi(dxgi);

        assert_eq!(format, Some(expected));
        assert_eq!(format.and_then(to_dxgi), to_dxgi(expected));
    }

    // dds does not map this typeless format yet; the pipeline treats it as RG8 UNORM.
    assert_eq!(
        from_dxgi(DxgiFormat::R8G8_TYPELESS),
        Some(Format::R8G8_UNORM)
    );
}

#[test]
fn processing_support_is_narrower_than_dds_format_mapping() {
    assert_eq!(
        processable_format(Format::BC1_UNORM),
        Some(Format::BC1_UNORM)
    );
    assert_eq!(processable_format(Format::R8_UNORM), Some(Format::R8_UNORM));
    assert_eq!(
        processable_format(Format::R32G32B32_FLOAT),
        Some(Format::R32G32B32_FLOAT)
    );
    assert_eq!(processable_format(Format::B8G8R8X8_UNORM), None);
}

#[test]
fn unsupported_dxgi_values_have_no_dds_format() {
    assert_eq!(from_dxgi(DxgiFormat::R8G8B8A8_UINT), None);
}
