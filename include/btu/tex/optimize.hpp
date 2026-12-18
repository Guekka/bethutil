#pragma once

#include <btu/common/games.hpp>
#include <btu/common/json.hpp>
#include <tl/expected.hpp>

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <span>
#include <string>
#include <variant>
#include <vector>

namespace btu::tex {
struct Dimension
{
    std::size_t w{};
    std::size_t h{};
    auto operator<=>(const Dimension &) const noexcept = default;
};

NLOHMANN_DEFINE_TYPE_NON_INTRUSIVE(Dimension, w, h)

struct ResizeRatio
{
    std::uint8_t ratio{};
    Dimension min;
};

NLOHMANN_DEFINE_TYPE_NON_INTRUSIVE(ResizeRatio, ratio, min)

using ResizeSpec = std::variant<std::monostate, ResizeRatio, Dimension>;

struct Settings
{
    [[nodiscard]] static auto get(Game game) noexcept -> Settings;

    Game game{Game::SSE};
    bool compress{};
    ResizeSpec resize;
    bool mipmaps{true};
    std::vector<std::u8string> landscape_textures;
};

NLOHMANN_DEFINE_TYPE_NON_INTRUSIVE(Settings, game, compress, resize, mipmaps, landscape_textures)

enum class ProcessMode : std::uint8_t
{
    Normal,
    DryRun,
    Forced,
};

enum class ProcessStatus : std::uint8_t
{
    NoWork,
    DryRun,
    Processed,
};

struct ProcessResult
{
    ProcessStatus status{ProcessStatus::NoWork};
    std::vector<std::byte> data;
    std::string steps;
};

/// Runs the Rust-backed DDS pipeline used by CAO.
///
/// The returned steps are suitable for logging, and processed output is empty
/// for a no-op or dry run.
[[nodiscard]] auto process_texture(const std::filesystem::path &relative_path,
                                   std::span<const std::byte> input,
                                   const Settings &settings,
                                   ProcessMode mode) -> tl::expected<ProcessResult, std::string>;
} // namespace btu::tex
