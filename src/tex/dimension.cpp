#include <btu/tex/dimension.hpp>
#include <btu/tex/functions.hpp>

#include "rust_ffi.hpp"

namespace btu::tex {
namespace {
[[nodiscard]] auto from_rust(detail::RustDimension dim) noexcept -> Dimension
{
    return {.w = dim.w, .h = dim.h};
}
} // namespace

namespace util {
auto is_pow2(const size_t num) noexcept -> bool
{
    return btu_tex_dimension_is_pow2(num) != 0;
}

auto upper_pow2(const size_t num) noexcept -> size_t
{
    return btu_tex_dimension_upper_pow2(num);
}

auto nearest_pow2(const size_t num) noexcept -> size_t
{
    return btu_tex_dimension_nearest_pow2(num);
}

auto sanitize_dimensions(const Dimension dim,
                         const std::uint8_t ratio_threshold,
                         const std::uint8_t pow2_threshold) noexcept -> Dimension
{
    return from_rust(btu_tex_dimension_sanitize(dim.w, dim.h, ratio_threshold, pow2_threshold));
}

void scale_fit(size_t &number, const size_t target, size_t &number2) noexcept
{
    auto scaled_number = size_t{};
    auto scaled_number2 = size_t{};
    if (btu_tex_dimension_scale_fit(number, target, number2, &scaled_number, &scaled_number2) == 0)
    {
        number = scaled_number;
        number2 = scaled_number2;
    }
}

auto compute_resize_dimension(const Dimension dim, const Dimension target) noexcept -> Dimension
{
    return from_rust(btu_tex_dimension_compute_resize(dim.w, dim.h, target.w, target.h));
}

auto compute_resize_dimension(const Dimension dim, const ResizeRatio args) noexcept -> Dimension
{
    return from_rust(btu_tex_dimension_compute_resize_ratio(
        dim.w, dim.h, args.ratio, args.min.w, args.min.h));
}
} // namespace util

auto optimal_mip_count(const Dimension dim) noexcept -> size_t
{
    return btu_tex_optimal_mip_count(dim.w, dim.h);
}
} // namespace btu::tex
