use image_dds::ImageFormat;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Unknown = 0,
    R32G32B32A32Float = 2,
    R32G32B32Float = 6,
    R16G16B16A16Float = 10,
    R16G16B16A16Unorm = 11,
    R16G16B16A16Snorm = 13,
    R32G32Float = 16,
    R10G10B10A2Unorm = 24,
    R11G11B10Float = 26,
    Rgba8Unorm = 28,
    Rgba8UnormSrgb = 29,
    Rgba8Snorm = 31,
    R16G16Float = 34,
    R16G16Unorm = 35,
    R32Float = 41,
    Rg8Unorm = 49,
    Rg8Snorm = 51,
    R16Float = 54,
    R16Unorm = 56,
    R16Snorm = 58,
    R8Unorm = 61,
    R8Snorm = 63,
    A8Unorm = 65,
    R9G9B9E5SharedExp = 67,
    R8G8B8G8Unorm = 68,
    G8R8G8B8Unorm = 69,
    Bc1Unorm = 71,
    Bc1UnormSrgb = 72,
    Bc2Unorm = 74,
    Bc2UnormSrgb = 75,
    Bc3Unorm = 77,
    Bc3UnormSrgb = 78,
    Bc4Unorm = 80,
    Bc4Snorm = 81,
    Bc5Unorm = 83,
    Bc5Snorm = 84,
    B5G6R5Unorm = 85,
    B5G5R5A1Unorm = 86,
    Bgra8Unorm = 87,
    Bgrx8Unorm = 88,
    R10G10B10XrBiasA2Unorm = 89,
    Bgra8UnormSrgb = 91,
    Bgrx8UnormSrgb = 93,
    Bc6hUf16 = 95,
    Bc6hSf16 = 96,
    Bc7Unorm = 98,
    Bc7UnormSrgb = 99,
    Ayuv = 100,
    Y410 = 101,
    Y416 = 102,
    Yuy2 = 107,
    Y210 = 108,
    Y216 = 109,
    B4G4R4A4Unorm = 115,
}

impl Format {
    pub fn from_raw(value: i32) -> Self {
        match value {
            1 => Self::R32G32B32A32Float,
            2 => Self::R32G32B32A32Float,
            5 => Self::R32G32B32Float,
            6 => Self::R32G32B32Float,
            9 => Self::R16G16B16A16Unorm,
            10 => Self::R16G16B16A16Float,
            11 => Self::R16G16B16A16Unorm,
            13 => Self::R16G16B16A16Snorm,
            15 => Self::R32G32Float,
            16 => Self::R32G32Float,
            19 => Self::R10G10B10A2Unorm,
            24 => Self::R10G10B10A2Unorm,
            26 => Self::R11G11B10Float,
            27 => Self::Rgba8Unorm,
            28 => Self::Rgba8Unorm,
            29 => Self::Rgba8UnormSrgb,
            31 => Self::Rgba8Snorm,
            33 => Self::R16G16Unorm,
            34 => Self::R16G16Float,
            35 => Self::R16G16Unorm,
            39 => Self::R32Float,
            41 => Self::R32Float,
            48 => Self::Rg8Unorm,
            49 => Self::Rg8Unorm,
            51 => Self::Rg8Snorm,
            53 => Self::R16Unorm,
            54 => Self::R16Float,
            56 => Self::R16Unorm,
            58 => Self::R16Snorm,
            60 => Self::R8Unorm,
            61 => Self::R8Unorm,
            63 => Self::R8Snorm,
            65 => Self::A8Unorm,
            67 => Self::R9G9B9E5SharedExp,
            68 => Self::R8G8B8G8Unorm,
            69 => Self::G8R8G8B8Unorm,
            70 | 71 => Self::Bc1Unorm,
            72 => Self::Bc1UnormSrgb,
            73 | 74 => Self::Bc2Unorm,
            75 => Self::Bc2UnormSrgb,
            76 | 77 => Self::Bc3Unorm,
            78 => Self::Bc3UnormSrgb,
            79 | 80 => Self::Bc4Unorm,
            81 => Self::Bc4Snorm,
            82 | 83 => Self::Bc5Unorm,
            84 => Self::Bc5Snorm,
            85 => Self::B5G6R5Unorm,
            86 => Self::B5G5R5A1Unorm,
            87 | 90 => Self::Bgra8Unorm,
            88 => Self::Bgrx8Unorm,
            89 => Self::R10G10B10XrBiasA2Unorm,
            91 => Self::Bgra8UnormSrgb,
            93 => Self::Bgrx8UnormSrgb,
            94 | 95 => Self::Bc6hUf16,
            96 => Self::Bc6hSf16,
            97 | 98 => Self::Bc7Unorm,
            99 => Self::Bc7UnormSrgb,
            100 => Self::Ayuv,
            101 => Self::Y410,
            102 => Self::Y416,
            107 => Self::Yuy2,
            108 => Self::Y210,
            109 => Self::Y216,
            115 => Self::B4G4R4A4Unorm,
            _ => Self::Unknown,
        }
    }

    pub fn from_image_format(value: ImageFormat) -> Option<Self> {
        use ImageFormat as I;
        Some(match value {
            I::R8Unorm => Self::R8Unorm,
            I::R8Snorm => Self::R8Snorm,
            I::Rg8Unorm => Self::Rg8Unorm,
            I::Rg8Snorm => Self::Rg8Snorm,
            I::Rgba8Unorm => Self::Rgba8Unorm,
            I::Rgba8UnormSrgb => Self::Rgba8UnormSrgb,
            I::Rgba32Float => Self::R32G32B32A32Float,
            I::Rgba16Float => Self::R16G16B16A16Float,
            I::Bgr8Unorm => return None,
            I::Bgra8Unorm => Self::Bgra8Unorm,
            I::Bgra8UnormSrgb => Self::Bgra8UnormSrgb,
            I::Bgra4Unorm => Self::B4G4R4A4Unorm,
            I::BC1RgbaUnorm => Self::Bc1Unorm,
            I::BC1RgbaUnormSrgb => Self::Bc1UnormSrgb,
            I::BC2RgbaUnorm => Self::Bc2Unorm,
            I::BC2RgbaUnormSrgb => Self::Bc2UnormSrgb,
            I::BC3RgbaUnorm => Self::Bc3Unorm,
            I::BC3RgbaUnormSrgb => Self::Bc3UnormSrgb,
            I::BC4RUnorm => Self::Bc4Unorm,
            I::BC4RSnorm => Self::Bc4Snorm,
            I::BC5RgUnorm => Self::Bc5Unorm,
            I::BC5RgSnorm => Self::Bc5Snorm,
            I::BC6hRgbUfloat => Self::Bc6hUf16,
            I::BC6hRgbSfloat => Self::Bc6hSf16,
            I::BC7RgbaUnorm => Self::Bc7Unorm,
            I::BC7RgbaUnormSrgb => Self::Bc7UnormSrgb,
            I::Rgba8Snorm => Self::Rgba8Snorm,
            I::R16Unorm => Self::R16Unorm,
            I::R16Snorm => Self::R16Snorm,
            I::Rg16Unorm => Self::R16G16Unorm,
            I::Rgba16Unorm => Self::R16G16B16A16Unorm,
            I::Rgba16Snorm => Self::R16G16B16A16Snorm,
            I::R16Float => Self::R16Float,
            I::Rg16Float => Self::R16G16Float,
            I::R32Float => Self::R32Float,
            I::Rg32Float => Self::R32G32Float,
            I::Rgb32Float => Self::R32G32B32Float,
            I::Bgr5A1Unorm => Self::B5G5R5A1Unorm,
            _ => return None,
        })
    }

    pub fn image_format(self) -> Option<ImageFormat> {
        use Format as F;
        Some(match self {
            F::R8Unorm => ImageFormat::R8Unorm,
            F::R8Snorm => ImageFormat::R8Snorm,
            F::Rg8Unorm => ImageFormat::Rg8Unorm,
            F::Rg8Snorm => ImageFormat::Rg8Snorm,
            F::Rgba8Unorm => ImageFormat::Rgba8Unorm,
            F::Rgba8UnormSrgb => ImageFormat::Rgba8UnormSrgb,
            F::Rgba8Snorm => ImageFormat::Rgba8Snorm,
            F::R32G32B32A32Float => ImageFormat::Rgba32Float,
            F::R16G16B16A16Float => ImageFormat::Rgba16Float,
            F::R16Unorm => ImageFormat::R16Unorm,
            F::R16Snorm => ImageFormat::R16Snorm,
            F::R16Float => ImageFormat::R16Float,
            F::R16G16Unorm => ImageFormat::Rg16Unorm,
            F::R16G16Float => ImageFormat::Rg16Float,
            F::R16G16B16A16Unorm => ImageFormat::Rgba16Unorm,
            F::R16G16B16A16Snorm => ImageFormat::Rgba16Snorm,
            F::R32Float => ImageFormat::R32Float,
            F::R32G32Float => ImageFormat::Rg32Float,
            F::R32G32B32Float => ImageFormat::Rgb32Float,
            F::Bgra8Unorm => ImageFormat::Bgra8Unorm,
            F::Bgra8UnormSrgb => ImageFormat::Bgra8UnormSrgb,
            F::B4G4R4A4Unorm => ImageFormat::Bgra4Unorm,
            F::B5G5R5A1Unorm => ImageFormat::Bgr5A1Unorm,
            F::Bc1Unorm => ImageFormat::BC1RgbaUnorm,
            F::Bc1UnormSrgb => ImageFormat::BC1RgbaUnormSrgb,
            F::Bc2Unorm => ImageFormat::BC2RgbaUnorm,
            F::Bc2UnormSrgb => ImageFormat::BC2RgbaUnormSrgb,
            F::Bc3Unorm => ImageFormat::BC3RgbaUnorm,
            F::Bc3UnormSrgb => ImageFormat::BC3RgbaUnormSrgb,
            F::Bc4Unorm => ImageFormat::BC4RUnorm,
            F::Bc4Snorm => ImageFormat::BC4RSnorm,
            F::Bc5Unorm => ImageFormat::BC5RgUnorm,
            F::Bc5Snorm => ImageFormat::BC5RgSnorm,
            F::Bc6hUf16 => ImageFormat::BC6hRgbUfloat,
            F::Bc6hSf16 => ImageFormat::BC6hRgbSfloat,
            F::Bc7Unorm => ImageFormat::BC7RgbaUnorm,
            F::Bc7UnormSrgb => ImageFormat::BC7RgbaUnormSrgb,
            _ => return None,
        })
    }

    pub fn is_compressed(self) -> bool {
        matches!(
            self,
            Self::Bc1Unorm
                | Self::Bc1UnormSrgb
                | Self::Bc2Unorm
                | Self::Bc2UnormSrgb
                | Self::Bc3Unorm
                | Self::Bc3UnormSrgb
                | Self::Bc4Unorm
                | Self::Bc4Snorm
                | Self::Bc5Unorm
                | Self::Bc5Snorm
                | Self::Bc6hUf16
                | Self::Bc6hSf16
                | Self::Bc7Unorm
                | Self::Bc7UnormSrgb
        )
    }

    pub fn has_alpha(self) -> bool {
        matches!(
            self,
            Self::Rgba8Unorm
                | Self::Rgba8UnormSrgb
                | Self::Rgba8Snorm
                | Self::R32G32B32A32Float
                | Self::R16G16B16A16Float
                | Self::R16G16B16A16Unorm
                | Self::R16G16B16A16Snorm
                | Self::Bgra8Unorm
                | Self::Bgra8UnormSrgb
                | Self::B4G4R4A4Unorm
                | Self::B5G5R5A1Unorm
                | Self::Bc1Unorm
                | Self::Bc1UnormSrgb
                | Self::Bc2Unorm
                | Self::Bc2UnormSrgb
                | Self::Bc3Unorm
                | Self::Bc3UnormSrgb
                | Self::Bc7Unorm
                | Self::Bc7UnormSrgb
        )
    }

    pub fn is_bc4(self) -> bool {
        matches!(self, Self::Bc4Unorm | Self::Bc4Snorm)
    }

    pub fn is_bc5(self) -> bool {
        matches!(self, Self::Bc5Unorm | Self::Bc5Snorm)
    }

    pub fn is_bc6(self) -> bool {
        matches!(self, Self::Bc6hUf16 | Self::Bc6hSf16)
    }
}
