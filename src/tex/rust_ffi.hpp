#pragma once

#include <btu/tex/detail/common.hpp>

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

struct RustDimension
{
    std::size_t w;
    std::size_t h;
};

struct RustBuffer
{
    std::uint8_t *data;
    std::size_t len;
    std::size_t capacity;
};

struct RustBestFormatFor
{
    std::int32_t uncompressed;
    std::int32_t uncompressed_without_alpha;
    std::int32_t compressed;
    std::int32_t compressed_without_alpha;
};

struct RustStringView
{
    const std::uint8_t *data;
    std::size_t len;
};

struct RustSettingsView
{
    std::uint8_t game;
    std::uint8_t compress;
    std::uint8_t resize_kind;
    std::uint8_t resize_ratio;
    std::size_t resize_width;
    std::size_t resize_height;
    std::size_t resize_min_width;
    std::size_t resize_min_height;
    std::uint8_t mipmaps;
    std::uint8_t use_format_whitelist;
    const std::int32_t *allowed_formats;
    std::size_t allowed_formats_len;
    RustBestFormatFor output_format;
    const RustStringView *landscape_textures;
    std::size_t landscape_textures_len;
};

struct RustSettingsOutput
{
    std::uint8_t game;
    std::uint8_t compress;
    std::uint8_t resize_kind;
    std::uint8_t resize_ratio;
    std::size_t resize_width;
    std::size_t resize_height;
    std::size_t resize_min_width;
    std::size_t resize_min_height;
    std::uint8_t mipmaps;
    std::uint8_t use_format_whitelist;
    std::int32_t allowed_formats[8];
    std::size_t allowed_formats_len;
    RustBestFormatFor output_format;
};

struct RustOptimizationSteps
{
    std::uint8_t has_resize;
    std::size_t resize_width;
    std::size_t resize_height;
    std::uint8_t add_transparent_alpha;
    std::uint8_t mipmaps;
    std::int32_t best_format;
    std::uint8_t convert;
};

struct RustCrunchInfo
{
    std::size_t width;
    std::size_t height;
    std::uint32_t mip_levels;
    std::int32_t format;
    std::uint8_t is_packed;
    std::uint8_t has_alpha;
};

struct RustCrunchPolicy
{
    float gamma;
    std::uint8_t srgb;
    std::uint8_t perceptual;
    std::uint8_t endpoint_caching;
    std::uint32_t helper_threads;
};

using RustCrunchOperation = std::int32_t (*)(void *context,
                                              std::uint8_t operation,
                                              std::size_t width,
                                              std::size_t height,
                                              std::int32_t format);

[[nodiscard]] auto rust_error(std::int32_t status) noexcept -> Error;
} // namespace btu::tex::detail

extern "C" {
auto btu_tex_load(const std::uint8_t *data, std::size_t len, BtuTexTexture **output) -> std::int32_t;
auto btu_tex_create(btu::tex::detail::RustTextureInfo info, BtuTexTexture **output) -> std::int32_t;
auto btu_tex_settings_default(std::uint8_t game, btu::tex::detail::RustSettingsOutput *output)
    -> std::int32_t;
auto btu_tex_crunch_policy(std::uint8_t texture_type,
                           btu::tex::detail::RustCrunchPolicy *output) -> std::int32_t;
auto btu_tex_compute_optimization_steps(const BtuTexTexture *texture,
                                        const std::uint8_t *path,
                                        std::size_t path_len,
                                        const btu::tex::detail::RustSettingsView *settings,
                                        btu::tex::detail::RustOptimizationSteps *output) -> std::int32_t;
auto btu_tex_apply_optimization(BtuTexTexture *texture,
                                const btu::tex::detail::RustOptimizationSteps *steps) -> std::int32_t;
auto btu_tex_compute_crunch_optimization_steps(btu::tex::detail::RustCrunchInfo info,
                                               const std::uint8_t *path,
                                               std::size_t path_len,
                                               const btu::tex::detail::RustSettingsView *settings,
                                               btu::tex::detail::RustOptimizationSteps *output)
    -> std::int32_t;
auto btu_tex_apply_crunch_optimization(btu::tex::detail::RustCrunchInfo info,
                                       const btu::tex::detail::RustOptimizationSteps *steps,
                                       void *context,
                                       btu::tex::detail::RustCrunchOperation operation)
    -> std::int32_t;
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
auto btu_tex_dimension_is_pow2(std::size_t value) -> std::uint8_t;
auto btu_tex_dimension_upper_pow2(std::size_t value) -> std::size_t;
auto btu_tex_dimension_nearest_pow2(std::size_t value) -> std::size_t;
auto btu_tex_dimension_sanitize(std::size_t width,
                                std::size_t height,
                                std::uint8_t ratio_threshold,
                                std::uint8_t pow2_threshold) -> btu::tex::detail::RustDimension;
auto btu_tex_dimension_scale_fit(std::size_t number,
                                 std::size_t target,
                                 std::size_t number2,
                                 std::size_t *output_number,
                                 std::size_t *output_number2) -> std::int32_t;
auto btu_tex_dimension_compute_resize(std::size_t width,
                                      std::size_t height,
                                      std::size_t target_width,
                                      std::size_t target_height) -> btu::tex::detail::RustDimension;
auto btu_tex_dimension_compute_resize_ratio(std::size_t width,
                                            std::size_t height,
                                            std::uint8_t ratio,
                                            std::size_t min_width,
                                            std::size_t min_height) -> btu::tex::detail::RustDimension;
auto btu_tex_optimal_mip_count(std::size_t width, std::size_t height) -> std::size_t;
auto btu_tex_format_is_compressed(std::int32_t format) -> std::uint8_t;
auto btu_tex_format_has_alpha(std::int32_t format) -> std::uint8_t;
auto btu_tex_guess_best_format(std::int32_t current_format,
                               std::int32_t uncompressed,
                               std::int32_t uncompressed_without_alpha,
                               std::int32_t compressed,
                               std::int32_t compressed_without_alpha,
                               std::uint8_t opaque_alpha,
                               std::uint8_t allow_compressed,
                               std::uint8_t force_alpha) -> std::int32_t;
auto btu_tex_guess_texture_type(const std::uint8_t *data, std::size_t len) -> std::int32_t;
void btu_tex_buffer_free(btu::tex::detail::RustBuffer *buffer);
}
