#include "btu/tex/optimize.hpp"

#include "btu/tex/crunch_functions.hpp"
#include "btu/tex/texture.hpp"
#include "rust_ffi.hpp"

#include <array>
#include <exception>
#include <utility>

namespace btu::tex {
namespace {
using detail::RustBestFormatFor;
using detail::RustCrunchInfo;
using detail::RustOptimizationSteps;
using detail::RustSettingsOutput;
using detail::RustSettingsView;
using detail::RustStringView;

struct RustSettingsViewOwner
{
    std::vector<std::int32_t> allowed_formats;
    std::vector<RustStringView> landscape_textures;
    RustSettingsView view{};
};

[[nodiscard]] auto to_rust_steps(const OptimizationSteps &steps) noexcept -> RustOptimizationSteps
{
    auto result = RustOptimizationSteps{};
    if (steps.resize)
    {
        result.has_resize = 1;
        result.resize_width = steps.resize->w;
        result.resize_height = steps.resize->h;
    }
    result.add_transparent_alpha = static_cast<std::uint8_t>(steps.add_transparent_alpha);
    result.mipmaps = static_cast<std::uint8_t>(steps.mipmaps);
    result.best_format = static_cast<std::int32_t>(steps.best_format);
    result.convert = static_cast<std::uint8_t>(steps.convert);
    return result;
}

[[nodiscard]] auto from_rust_steps(const RustOptimizationSteps &steps) noexcept -> OptimizationSteps
{
    const auto resize = steps.has_resize != 0
                            ? std::optional<Dimension>{{steps.resize_width, steps.resize_height}}
                            : std::nullopt;
    return OptimizationSteps{
        .resize = resize,
        .add_transparent_alpha = steps.add_transparent_alpha != 0,
        .mipmaps = steps.mipmaps != 0,
        .best_format = static_cast<DXGI_FORMAT>(steps.best_format),
        .convert = steps.convert != 0,
    };
}

[[nodiscard]] auto rust_best_format_for(const BestFormatFor &formats) noexcept -> RustBestFormatFor
{
    return {
        .uncompressed = static_cast<std::int32_t>(formats.uncompressed),
        .uncompressed_without_alpha = static_cast<std::int32_t>(formats.uncompressed_without_alpha),
        .compressed = static_cast<std::int32_t>(formats.compressed),
        .compressed_without_alpha = static_cast<std::int32_t>(formats.compressed_without_alpha),
    };
}

[[nodiscard]] auto rust_settings_view(const Settings &settings) -> RustSettingsViewOwner
{
    auto owner = RustSettingsViewOwner{};
    owner.allowed_formats.reserve(settings.allowed_formats.size());
    for (const auto format : settings.allowed_formats)
        owner.allowed_formats.push_back(static_cast<std::int32_t>(format));

    owner.landscape_textures.reserve(settings.landscape_textures.size());
    for (const auto &path : settings.landscape_textures)
    {
        owner.landscape_textures.push_back({
            reinterpret_cast<const std::uint8_t *>(path.data()), path.size()});
    }

    auto resize_kind = std::uint8_t{};
    auto resize_ratio = std::uint8_t{};
    auto resize_width = size_t{};
    auto resize_height = size_t{};
    auto resize_min_width = size_t{};
    auto resize_min_height = size_t{};
    if (const auto *ratio = std::get_if<util::ResizeRatio>(&settings.resize))
    {
        resize_kind = 1;
        resize_ratio = ratio->ratio;
        resize_min_width = ratio->min.w;
        resize_min_height = ratio->min.h;
    }
    else if (const auto *target = std::get_if<Dimension>(&settings.resize))
    {
        resize_kind = 2;
        resize_width = target->w;
        resize_height = target->h;
    }

    owner.view = RustSettingsView{
        .game = static_cast<std::uint8_t>(settings.game),
        .compress = static_cast<std::uint8_t>(settings.compress),
        .resize_kind = resize_kind,
        .resize_ratio = resize_ratio,
        .resize_width = resize_width,
        .resize_height = resize_height,
        .resize_min_width = resize_min_width,
        .resize_min_height = resize_min_height,
        .mipmaps = static_cast<std::uint8_t>(settings.mipmaps),
        .use_format_whitelist = static_cast<std::uint8_t>(settings.use_format_whitelist),
        .allowed_formats = owner.allowed_formats.data(),
        .allowed_formats_len = owner.allowed_formats.size(),
        .output_format = rust_best_format_for(settings.output_format),
        .landscape_textures = owner.landscape_textures.data(),
        .landscape_textures_len = owner.landscape_textures.size(),
    };
    return owner;
}

[[nodiscard]] auto from_rust_settings(const RustSettingsOutput &settings) -> Settings
{
    if (settings.allowed_formats_len > std::size(settings.allowed_formats))
        std::terminate();

    auto resize = std::variant<std::monostate, util::ResizeRatio, Dimension>{};
    switch (settings.resize_kind)
    {
        case 0: break;
        case 1:
            resize = util::ResizeRatio{
                settings.resize_ratio,
                Dimension{settings.resize_min_width, settings.resize_min_height}};
            break;
        case 2: resize = Dimension{settings.resize_width, settings.resize_height}; break;
        default: std::terminate();
    }

    auto allowed_formats = std::vector<DXGI_FORMAT>{};
    allowed_formats.reserve(settings.allowed_formats_len);
    for (std::size_t index = 0; index < settings.allowed_formats_len; ++index)
        allowed_formats.push_back(static_cast<DXGI_FORMAT>(settings.allowed_formats[index]));

    return Settings{
        .game = static_cast<Game>(settings.game),
        .compress = settings.compress != 0,
        .resize = resize,
        .mipmaps = settings.mipmaps != 0,
        .use_format_whitelist = settings.use_format_whitelist != 0,
        .allowed_formats = std::move(allowed_formats),
        .output_format = BestFormatFor{
            .uncompressed = static_cast<DXGI_FORMAT>(settings.output_format.uncompressed),
            .uncompressed_without_alpha =
                static_cast<DXGI_FORMAT>(settings.output_format.uncompressed_without_alpha),
            .compressed = static_cast<DXGI_FORMAT>(settings.output_format.compressed),
            .compressed_without_alpha =
                static_cast<DXGI_FORMAT>(settings.output_format.compressed_without_alpha),
        },
        .landscape_textures = {},
    };
}

[[nodiscard]] auto default_settings(Game game) -> Settings
{
    auto output = RustSettingsOutput{};
    const auto status = btu_tex_settings_default(static_cast<std::uint8_t>(game), &output);
    if (status != 0)
        std::terminate();
    return from_rust_settings(output);
}

[[nodiscard]] auto crunch_info(const CrunchTexture &file) noexcept -> RustCrunchInfo
{
    const auto &texture = file.get();
    const auto dim = file.get_dimension();
    return {
        .width = dim.w,
        .height = dim.h,
        .mip_levels = texture.get_num_levels(),
        .format = static_cast<std::int32_t>(file.get_format_as_dxgi()),
        .is_packed = static_cast<std::uint8_t>(texture.is_packed()),
        .has_alpha = static_cast<std::uint8_t>(texture.has_alpha()),
    };
}

[[nodiscard]] auto path_bytes(const Path &path) -> std::u8string
{
    return path.u8string();
}
} // namespace

extern "C" auto btu_tex_crunch_operation(void *context,
                                          const std::uint8_t operation,
                                          const std::size_t width,
                                          const std::size_t height,
                                          const std::int32_t format) -> std::int32_t
{
    if (context == nullptr)
        return 2;

    auto &file = *static_cast<CrunchTexture *>(context);
    auto result = [&]() -> ResultCrunch {
        switch (operation)
        {
            case 0: return resize(std::move(file), Dimension{width, height});
            case 1: return generate_mipmaps(std::move(file));
            case 2: return convert(std::move(file), static_cast<DXGI_FORMAT>(format));
            default: return tl::make_unexpected(Error(TextureErr::BadInput));
        }
    }();

    if (!result)
        return 1;
    file = std::move(*result);
    return 0;
}

auto Settings::get(const Game game) noexcept -> const Settings &
{
    static const auto defaults = [] {
        auto values = std::array<Settings, 8>{};
        for (std::size_t index = 0; index < values.size(); ++index)
            values[index] = default_settings(static_cast<Game>(index));
        return values;
    }();

    const auto index = static_cast<std::size_t>(game);
    return defaults[index < defaults.size() ? index : 0];
}

auto optimize(Texture &&file, OptimizationSteps steps, [[maybe_unused]] CompressionDevice &device) noexcept
    -> Result
{
    const auto rust_steps = to_rust_steps(steps);
    const auto status = btu_tex_apply_optimization(file.tex_, &rust_steps);
    if (status != 0)
        return tl::make_unexpected(detail::rust_error(status));
    return std::move(file);
}

auto optimize(CrunchTexture &&file,
              OptimizationSteps steps,
              [[maybe_unused]] CompressionDevice &device) noexcept -> ResultCrunch
{
    const auto info = crunch_info(file);
    const auto rust_steps = to_rust_steps(steps);
    const auto status = btu_tex_apply_crunch_optimization(
        info, &rust_steps, &file, &btu_tex_crunch_operation);
    if (status != 0)
        return tl::make_unexpected(detail::rust_error(status));
    return std::move(file);
}

auto compute_optimization_steps(const Texture &file, const Settings &settings) noexcept
    -> OptimizationSteps
{
    auto path = path_bytes(file.get_load_path());
    auto owner = rust_settings_view(settings);
    auto output = RustOptimizationSteps{};
    const auto status = btu_tex_compute_optimization_steps(
        file.tex_, reinterpret_cast<const std::uint8_t *>(path.data()), path.size(), &owner.view, &output);
    if (status != 0)
        return {};
    return from_rust_steps(output);
}

auto compute_optimization_steps(const CrunchTexture &file, const Settings &settings) noexcept
    -> OptimizationSteps
{
    auto path = path_bytes(file.get_load_path());
    auto owner = rust_settings_view(settings);
    auto output = RustOptimizationSteps{};
    const auto status = btu_tex_compute_crunch_optimization_steps(
        crunch_info(file),
        reinterpret_cast<const std::uint8_t *>(path.data()),
        path.size(),
        &owner.view,
        &output);
    if (status != 0)
        return {};
    return from_rust_steps(output);
}
} // namespace btu::tex
