use super::Format;
use ::dds::{header::DxgiFormat, Format as DdsFormat};

#[test]
fn format_properties_are_typed() {
    assert!(Format::Bc1Unorm.is_compressed());
    assert!(Format::Bc7Unorm.is_compressed());
    assert!(!Format::Rgba8Unorm.is_compressed());
    assert!(Format::Rgba8Unorm.has_alpha());
    assert!(Format::Ayuv.has_alpha());
    assert!(!Format::Bgrx8Unorm.has_alpha());
}

#[test]
fn dxgi_typeless_and_srgb_variants_normalize_to_dds_formats() {
    for (dxgi, expected) in [
        (DxgiFormat::BC1_TYPELESS, Format::Bc1Unorm),
        (DxgiFormat::BC1_UNORM_SRGB, Format::Bc1Unorm),
        (DxgiFormat::R8G8B8A8_TYPELESS, Format::Rgba8Unorm),
        (DxgiFormat::R8G8B8A8_UNORM_SRGB, Format::Rgba8Unorm),
    ] {
        let format = Format::from_dxgi(dxgi);

        assert_eq!(format, expected);
        assert_eq!(format.to_dxgi(), expected.to_dxgi());
    }

    // dds does not map this typeless format yet; bethutil preserves its
    // existing processable interpretation as RG8 UNORM.
    assert_eq!(
        Format::from_dxgi(DxgiFormat::R8G8_TYPELESS),
        Format::Rg8Unorm
    );
    assert_eq!(Format::Rg8Unorm.dds_format(), Some(DdsFormat::R8G8_UNORM));
}

#[test]
fn processing_support_remains_narrower_than_dds_format_mapping() {
    assert_eq!(Format::Bc1Unorm.dds_format(), Some(DdsFormat::BC1_UNORM));
    assert_eq!(Format::R8Unorm.dds_format(), Some(DdsFormat::R8_UNORM));
    assert_eq!(Format::Bgrx8Unorm.dds_format(), None);
}

#[test]
fn unsupported_dxgi_values_keep_their_identity_but_are_not_decoded() {
    let format = Format::from_dxgi(DxgiFormat::R8G8B8A8_UINT);

    assert_eq!(format.to_dxgi(), Some(DxgiFormat::R8G8B8A8_UINT));
    assert_eq!(format.dds_format(), None);
}
