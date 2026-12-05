#include <btu/tex/formats.hpp>

#include "rust_ffi.hpp"

namespace btu::tex {
auto format_is_compressed(const DXGI_FORMAT format) noexcept -> bool
{
    return btu_tex_format_is_compressed(static_cast<std::int32_t>(format)) != 0;
}

auto format_has_alpha(const DXGI_FORMAT format) noexcept -> bool
{
    return btu_tex_format_has_alpha(static_cast<std::int32_t>(format)) != 0;
}

auto guess_texture_type(const std::u8string_view path) noexcept -> std::optional<TextureType>
{
    const auto *bytes = reinterpret_cast<const std::uint8_t *>(path.data());
    const auto value = btu_tex_guess_texture_type(bytes, path.size());
    if (value < 0 || value > static_cast<std::int32_t>(TextureType::EnvironmentMask))
        return std::nullopt;
    return static_cast<TextureType>(value);
}

auto guess_best_format(const DXGI_FORMAT current_format,
                       const BestFormatFor formats,
                       const GuessBestFormatArgs &guess_params) noexcept -> DXGI_FORMAT
{
    return static_cast<DXGI_FORMAT>(btu_tex_guess_best_format(
        static_cast<std::int32_t>(current_format),
        static_cast<std::int32_t>(formats.uncompressed),
        static_cast<std::int32_t>(formats.uncompressed_without_alpha),
        static_cast<std::int32_t>(formats.compressed),
        static_cast<std::int32_t>(formats.compressed_without_alpha),
        static_cast<std::uint8_t>(guess_params.opaque_alpha),
        static_cast<std::uint8_t>(guess_params.allow_compressed),
        static_cast<std::uint8_t>(guess_params.force_alpha)));
}
} // namespace btu::tex
