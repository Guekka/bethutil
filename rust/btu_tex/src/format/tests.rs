use super::Format;
use ::dds::{header::DxgiFormat, Format as DdsFormat};

#[test]
fn format_properties_are_typed() {
    assert!(Format::Bc1Typeless.is_compressed());
    assert!(Format::Bc7Unorm.is_compressed());
    assert!(!Format::Rgba8Unorm.is_compressed());
    assert!(Format::Rgba8Unorm.has_alpha());
    assert!(Format::Ayuv.has_alpha());
    assert!(!Format::Bgrx8Unorm.has_alpha());
}

#[test]
fn typeless_dxgi_formats_remain_typed_and_convertible() {
    assert_eq!(
        Format::from_dxgi(DxgiFormat::BC1_TYPELESS),
        Format::Bc1Typeless
    );
    assert_eq!(
        Format::Bc1Typeless.to_dxgi(),
        Some(DxgiFormat::BC1_TYPELESS)
    );
    assert_eq!(Format::Bc1Typeless.dds_format(), Some(DdsFormat::BC1_UNORM));
    assert_eq!(Format::R8Typeless.dds_format(), Some(DdsFormat::R8_UNORM));
    assert_eq!(
        Format::Rg8Typeless.dds_format(),
        Some(DdsFormat::R8G8_UNORM)
    );
    assert_eq!(Format::Bgrx8Unorm.dds_format(), None);
}

#[test]
fn unsupported_dxgi_values_keep_their_identity_but_are_not_decoded() {
    let format = Format::from_dxgi(DxgiFormat::R8G8B8A8_UINT);

    assert_eq!(format.to_dxgi(), Some(DxgiFormat::R8G8B8A8_UINT));
    assert_eq!(format.dds_format(), None);
}
