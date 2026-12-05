#include <btu/tex/compression_device.hpp>
#include <btu/tex/functions.hpp>

namespace btu::tex {
auto decompress(Texture &&file) -> Result
{
    if (auto result = file.decompress(); !result)
        return tl::make_unexpected(result.error());
    return std::move(file);
}

auto make_transparent_alpha(Texture &&file) -> Result
{
    if (auto result = file.make_transparent_alpha(); !result)
        return tl::make_unexpected(result.error());
    return std::move(file);
}

auto convert(Texture &&file,
             const DXGI_FORMAT format,
             [[maybe_unused]] CompressionDevice &dev) -> Result
{
    if (auto result = file.convert(format); !result)
        return tl::make_unexpected(result.error());
    return std::move(file);
}

auto generate_mipmaps(Texture &&file) -> Result
{
    if (auto result = file.generate_mipmaps(); !result)
        return tl::make_unexpected(result.error());
    return std::move(file);
}

auto resize(Texture &&file, const Dimension dim) -> Result
{
    if (auto result = file.resize(dim); !result)
        return tl::make_unexpected(result.error());
    return std::move(file);
}
} // namespace btu::tex
