#pragma once

#include <btu/common/json.hpp>
#include <btu/tex/dxgi.hpp>

#include <optional>
#include <string>

namespace btu::tex {
class Texture;

[[nodiscard]] constexpr auto format_is_compressed(DXGI_FORMAT format) noexcept -> bool
{
    switch (format)
    {
        case DXGI_FORMAT_BC1_TYPELESS:
        case DXGI_FORMAT_BC1_UNORM:
        case DXGI_FORMAT_BC1_UNORM_SRGB:
        case DXGI_FORMAT_BC2_TYPELESS:
        case DXGI_FORMAT_BC2_UNORM:
        case DXGI_FORMAT_BC2_UNORM_SRGB:
        case DXGI_FORMAT_BC3_TYPELESS:
        case DXGI_FORMAT_BC3_UNORM:
        case DXGI_FORMAT_BC3_UNORM_SRGB:
        case DXGI_FORMAT_BC4_TYPELESS:
        case DXGI_FORMAT_BC4_UNORM:
        case DXGI_FORMAT_BC4_SNORM:
        case DXGI_FORMAT_BC5_TYPELESS:
        case DXGI_FORMAT_BC5_UNORM:
        case DXGI_FORMAT_BC5_SNORM:
        case DXGI_FORMAT_BC6H_TYPELESS:
        case DXGI_FORMAT_BC6H_UF16:
        case DXGI_FORMAT_BC6H_SF16:
        case DXGI_FORMAT_BC7_TYPELESS:
        case DXGI_FORMAT_BC7_UNORM:
        case DXGI_FORMAT_BC7_UNORM_SRGB: return true;
        default: return false;
    }
}

[[nodiscard]] constexpr auto format_has_alpha(DXGI_FORMAT format) noexcept -> bool
{
    switch (format)
    {
        case DXGI_FORMAT_R10G10B10A2_TYPELESS:
        case DXGI_FORMAT_R10G10B10A2_UNORM:
        case DXGI_FORMAT_R10G10B10A2_UINT:
        case DXGI_FORMAT_R8G8B8A8_TYPELESS:
        case DXGI_FORMAT_R8G8B8A8_UNORM:
        case DXGI_FORMAT_R8G8B8A8_UNORM_SRGB:
        case DXGI_FORMAT_R8G8B8A8_UINT:
        case DXGI_FORMAT_R8G8B8A8_SNORM:
        case DXGI_FORMAT_R8G8B8A8_SINT:
        case DXGI_FORMAT_R16G16B16A16_TYPELESS:
        case DXGI_FORMAT_R16G16B16A16_FLOAT:
        case DXGI_FORMAT_R16G16B16A16_UNORM:
        case DXGI_FORMAT_R16G16B16A16_UINT:
        case DXGI_FORMAT_R16G16B16A16_SNORM:
        case DXGI_FORMAT_R16G16B16A16_SINT:
        case DXGI_FORMAT_R32G32B32A32_TYPELESS:
        case DXGI_FORMAT_R32G32B32A32_FLOAT:
        case DXGI_FORMAT_R32G32B32A32_UINT:
        case DXGI_FORMAT_R32G32B32A32_SINT:
        case DXGI_FORMAT_A8_UNORM:
        case DXGI_FORMAT_B5G5R5A1_UNORM:
        case DXGI_FORMAT_B8G8R8A8_UNORM:
        case DXGI_FORMAT_B8G8R8A8_UNORM_SRGB:
        case DXGI_FORMAT_B4G4R4A4_UNORM:
        case DXGI_FORMAT_BC1_TYPELESS:
        case DXGI_FORMAT_BC1_UNORM:
        case DXGI_FORMAT_BC1_UNORM_SRGB:
        case DXGI_FORMAT_BC2_TYPELESS:
        case DXGI_FORMAT_BC2_UNORM:
        case DXGI_FORMAT_BC2_UNORM_SRGB:
        case DXGI_FORMAT_BC3_TYPELESS:
        case DXGI_FORMAT_BC3_UNORM:
        case DXGI_FORMAT_BC3_UNORM_SRGB:
        case DXGI_FORMAT_BC7_TYPELESS:
        case DXGI_FORMAT_BC7_UNORM:
        case DXGI_FORMAT_BC7_UNORM_SRGB:
        case DXGI_FORMAT_AYUV:
        case DXGI_FORMAT_Y410:
        case DXGI_FORMAT_Y416: return true;
        default: return false;
    }
}

struct BestFormatFor
{
    DXGI_FORMAT uncompressed               = DXGI_FORMAT_R8G8B8A8_UNORM;
    DXGI_FORMAT uncompressed_without_alpha = DXGI_FORMAT_R8G8B8A8_UNORM;
    DXGI_FORMAT compressed                 = DXGI_FORMAT_BC7_UNORM;
    DXGI_FORMAT compressed_without_alpha   = DXGI_FORMAT_BC1_UNORM;
};

NLOHMANN_DEFINE_TYPE_NON_INTRUSIVE(
    BestFormatFor, uncompressed, uncompressed_without_alpha, compressed, compressed_without_alpha);

enum class TextureType : std::uint8_t
{
    Diffuse,
    Normal,
    Cube,
    Specular,
    Glow,
    Parallax,
    ModelSpaceNormal,
    Backlight,
    Skin,
    EnvironmentMask
};

NLOHMANN_JSON_SERIALIZE_ENUM(TextureType,
                             {{TextureType::Diffuse, "diffuse"},
                              {TextureType::Normal, "normal"},
                              {TextureType::Cube, "cube"},
                              {TextureType::Specular, "specular"},
                              {TextureType::Glow, "glow"},
                              {TextureType::Parallax, "parallax"},
                              {TextureType::ModelSpaceNormal, "model_space_normal"},
                              {TextureType::Backlight, "backlight"},
                              {TextureType::Skin, "skin"},
                              {TextureType::EnvironmentMask, "environment_mask"}});

struct GuessBestFormatArgs
{
    bool opaque_alpha     = false;
    bool allow_compressed = true;
    bool force_alpha      = false;
};

NLOHMANN_DEFINE_TYPE_NON_INTRUSIVE(GuessBestFormatArgs, opaque_alpha, allow_compressed, force_alpha);

/// Based on https://forums.nexusmods.com/index.php?/topic/476227-skyrim-nif-files-with-underscores/
auto guess_texture_type(std::u8string_view path) noexcept -> std::optional<TextureType>;

auto guess_best_format(DXGI_FORMAT current_format,
                       BestFormatFor formats,
                       const GuessBestFormatArgs &guess_params) noexcept -> DXGI_FORMAT;
} // namespace btu::tex
