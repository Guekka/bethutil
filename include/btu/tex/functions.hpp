#pragma once

#include "btu/tex/detail/common.hpp"
#include "btu/tex/detail/formats_string.hpp"
#include "btu/tex/dimension.hpp"
#include "btu/tex/texture.hpp"

#include <btu/tex/compression_device.hpp>

namespace btu::tex {
[[nodiscard]] auto decompress(Texture &&file) -> Result;
[[nodiscard]] auto make_transparent_alpha(Texture &&file) -> Result;
[[nodiscard]] auto convert(Texture &&file, DXGI_FORMAT format, CompressionDevice &dev) -> Result;

[[nodiscard]] auto optimal_mip_count(Dimension dim) noexcept -> size_t;

[[nodiscard]] auto generate_mipmaps(Texture &&file) -> Result;
[[nodiscard]] auto resize(Texture &&file, Dimension dim) -> Result;
} // namespace btu::tex
