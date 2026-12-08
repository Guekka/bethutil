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
        Some(Format::Bc1Typeless)
    );
    assert_eq!(
        Format::Bc1Typeless.to_dxgi(),
        Some(DxgiFormat::BC1_TYPELESS)
    );
    assert_eq!(Format::Bc1Typeless.dds_format(), Some(DdsFormat::BC1_UNORM));
    assert_eq!(Format::R8Typeless.dds_format(), Some(DdsFormat::R8_UNORM));
    assert_eq!(Format::Bgrx8Unorm.dds_format(), None);
}
