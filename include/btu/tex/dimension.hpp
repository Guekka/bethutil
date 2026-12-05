#pragma once

#include "btu/tex/detail/common.hpp"
#include "btu/tex/detail/formats_string.hpp"

#include <btu/common/json.hpp>

namespace btu::tex {

struct Dimension
{
    size_t w;
    size_t h;
    auto operator<=>(const Dimension &) const noexcept = default;
};

NLOHMANN_DEFINE_TYPE_NON_INTRUSIVE(Dimension, w, h)

namespace util {
struct ResizeRatio
{
    uint8_t ratio;
    Dimension min;
};

NLOHMANN_DEFINE_TYPE_NON_INTRUSIVE(ResizeRatio, ratio, min)

[[nodiscard]] auto is_pow2(size_t num) noexcept -> bool;
[[nodiscard]] auto upper_pow2(size_t num) noexcept -> size_t;
[[nodiscard]] auto nearest_pow2(size_t num) noexcept -> size_t;
[[nodiscard]] auto sanitize_dimensions(Dimension dim,
                                       uint8_t ratio_threshold = 3,
                                       uint8_t pow2_threshold = 3) noexcept -> Dimension;
void scale_fit(size_t &number, size_t target, size_t &number2) noexcept;
[[nodiscard]] auto compute_resize_dimension(Dimension dim, Dimension target) noexcept -> Dimension;
[[nodiscard]] auto compute_resize_dimension(Dimension dim, ResizeRatio args) noexcept -> Dimension;
} // namespace util
} // namespace btu::tex
