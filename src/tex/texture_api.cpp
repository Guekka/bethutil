#include "rust_ffi.hpp"

#include <btu/tex/optimize.hpp>

#include <cstring>
#include <string_view>
#include <utility>

namespace btu::tex {
auto Settings::get(const Game game) noexcept -> Settings
{
    const bool modern_game = game == Game::SSE || game == Game::FO4 || game == Game::Starfield;
    return Settings{
        .game               = game,
        .compress           = modern_game,
        .resize             = std::monostate{},
        .mipmaps            = true,
        .landscape_textures = {},
    };
}

namespace {
[[nodiscard]] auto ffi_slice(std::string_view value) noexcept -> BtuTexSlice
{
    return {reinterpret_cast<const std::uint8_t *>(value.data()), value.size()};
}

[[nodiscard]] auto game_name(const Game game) noexcept -> std::string_view
{
    switch (game)
    {
        case Game::TES3: return "tes3";
        case Game::TES4: return "tes4";
        case Game::FNV: return "fnv";
        case Game::SLE: return "sle";
        case Game::SSE: return "sse";
        case Game::FO4: return "fo4";
        case Game::Starfield: return "starfield";
        case Game::Custom: return "custom";
    }
    return "custom";
}

[[nodiscard]] auto mode_name(const ProcessMode mode) noexcept -> std::string_view
{
    switch (mode)
    {
        case ProcessMode::Normal: return "normal";
        case ProcessMode::DryRun: return "dry_run";
        case ProcessMode::Forced: return "forced";
    }
    return "normal";
}

struct ResultGuard
{
    BtuTexResult *result;
    ~ResultGuard() { bethutil_tex_result_free(result); }
};

[[nodiscard]] auto text(const BtuTexBuffer &buffer) noexcept -> std::string_view
{
    if (buffer.data == nullptr)
        return {};
    return {reinterpret_cast<const char *>(buffer.data), buffer.len};
}
} // namespace

auto process_texture(const std::filesystem::path &relative_path,
                     const std::span<const std::byte> input,
                     const Settings &settings,
                     const ProcessMode mode) -> tl::expected<ProcessResult, std::string>
{
    const auto path         = relative_path.u8string();
    auto landscape_textures = std::vector<BtuTexSlice>{};
    landscape_textures.reserve(settings.landscape_textures.size());
    for (const auto &landscape : settings.landscape_textures)
        landscape_textures.push_back(
            {reinterpret_cast<const std::uint8_t *>(landscape.data()), landscape.size()});

    auto options = BtuTexOptions{
        .game                   = ffi_slice(game_name(settings.game)),
        .compress               = static_cast<std::uint8_t>(settings.compress),
        .mipmaps                = static_cast<std::uint8_t>(settings.mipmaps),
        .resize_kind            = {},
        .width                  = 0,
        .height                 = 0,
        .ratio                  = 0,
        .min_width              = 0,
        .min_height             = 0,
        .landscape_textures     = landscape_textures.data(),
        .landscape_textures_len = landscape_textures.size(),
        .mode                   = ffi_slice(mode_name(mode)),
    };

    if (std::holds_alternative<ResizeRatio>(settings.resize))
    {
        const auto &ratio   = std::get<ResizeRatio>(settings.resize);
        options.resize_kind = ffi_slice("ratio");
        options.ratio       = ratio.ratio;
        options.min_width   = ratio.min.w;
        options.min_height  = ratio.min.h;
    }
    else if (std::holds_alternative<Dimension>(settings.resize))
    {
        const auto &target  = std::get<Dimension>(settings.resize);
        options.resize_kind = ffi_slice("target");
        options.width       = target.w;
        options.height      = target.h;
    }
    else
    {
        options.resize_kind = ffi_slice("none");
    }

    const auto path_slice  = BtuTexSlice{reinterpret_cast<const std::uint8_t *>(path.data()), path.size()};
    const auto input_slice = BtuTexSlice{reinterpret_cast<const std::uint8_t *>(input.data()), input.size()};
    auto ffi_result        = BtuTexResult{};
    const auto initialized = bethutil_tex_process(path_slice, input_slice, &options, &ffi_result);
    const auto guard       = ResultGuard{&ffi_result};
    if (initialized == 0)
        return tl::make_unexpected("Rust texture backend could not initialize its result");

    if (text(ffi_result.status) == "error")
        return tl::make_unexpected(std::string(text(ffi_result.error)));

    auto result  = ProcessResult{};
    result.steps = text(ffi_result.steps);
    if (text(ffi_result.status) == "dry_run")
        result.status = ProcessStatus::DryRun;
    else if (text(ffi_result.status) == "processed")
    {
        result.status = ProcessStatus::Processed;
        result.data.resize(ffi_result.data.len);
        if (!result.data.empty())
            std::memcpy(result.data.data(), ffi_result.data.data, result.data.size());
    }
    else if (text(ffi_result.status) != "no_work")
        return tl::make_unexpected("Rust texture backend returned an unknown result");

    return result;
}
} // namespace btu::tex
