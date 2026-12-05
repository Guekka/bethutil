#pragma once

#include <cstddef>
#include <cstdint>

struct BtuTexTexture;

namespace btu::tex::detail {
struct RustTextureInfo
{
    std::uint32_t width;
    std::uint32_t height;
    std::uint32_t depth;
    std::uint32_t array_size;
    std::uint32_t mip_levels;
    std::int32_t format;
    std::uint32_t alpha_mode;
    std::uint32_t is_cubemap;
};

struct RustBuffer
{
    std::uint8_t *data;
    std::size_t len;
    std::size_t capacity;
};
} // namespace btu::tex::detail

extern "C" {
auto btu_tex_load(const std::uint8_t *data, std::size_t len, BtuTexTexture **output) -> std::int32_t;
auto btu_tex_create(btu::tex::detail::RustTextureInfo info, BtuTexTexture **output) -> std::int32_t;
void btu_tex_free(BtuTexTexture *texture);
auto btu_tex_info(const BtuTexTexture *texture) -> btu::tex::detail::RustTextureInfo;
auto btu_tex_equal(const BtuTexTexture *lhs, const BtuTexTexture *rhs) -> std::uint8_t;
auto btu_tex_copy_data(const BtuTexTexture *texture, btu::tex::detail::RustBuffer *output) -> std::int32_t;
auto btu_tex_replace_data(BtuTexTexture *texture, const std::uint8_t *data, std::size_t len) -> std::int32_t;
auto btu_tex_mip_rgba8(const BtuTexTexture *texture,
                       std::uint32_t layer,
                       std::uint32_t mip,
                       btu::tex::detail::RustBuffer *output) -> std::int32_t;
auto btu_tex_alpha_all_opaque(const BtuTexTexture *texture, std::uint8_t *output) -> std::int32_t;
auto btu_tex_save(const BtuTexTexture *texture, btu::tex::detail::RustBuffer *output) -> std::int32_t;
auto btu_tex_decompress(BtuTexTexture *texture) -> std::int32_t;
auto btu_tex_make_transparent_alpha(BtuTexTexture *texture) -> std::int32_t;
auto btu_tex_convert(BtuTexTexture *texture, std::int32_t format) -> std::int32_t;
auto btu_tex_resize(BtuTexTexture *texture, std::uint32_t width, std::uint32_t height) -> std::int32_t;
auto btu_tex_generate_mipmaps(BtuTexTexture *texture) -> std::int32_t;
auto btu_tex_mse(const BtuTexTexture *lhs, const BtuTexTexture *rhs, float *output) -> std::int32_t;
void btu_tex_buffer_free(btu::tex::detail::RustBuffer *buffer);
}
