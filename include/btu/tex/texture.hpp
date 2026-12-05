/* Copyright (C) 2021 Edgar B
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

#pragma once

#include "btu/common/path.hpp"
#include "btu/tex/detail/common.hpp"
#include "btu/tex/dimension.hpp"
#include "btu/tex/dxgi.hpp"

#include <filesystem>
#include <compare>
#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>

struct BtuTexTexture;

namespace btu::tex {
struct OptimizationSteps;
struct Settings;
class CompressionDevice;

[[maybe_unused]] constexpr auto canonize_path = common::make_path_canonizer(u8"textures/");

struct TextureInfo
{
    std::uint32_t width{};
    std::uint32_t height{};
    std::uint32_t depth{1};
    std::uint32_t array_size{1};
    std::uint32_t mip_levels{1};
    DXGI_FORMAT format{DXGI_FORMAT_UNKNOWN};
    std::uint32_t alpha_mode{};
    bool is_cubemap{};

    auto operator<=>(const TextureInfo &) const noexcept = default;
};

class Texture
{
public:
    Texture() noexcept = default;
    Texture(const Texture &) = delete;
    auto operator=(const Texture &) -> Texture & = delete;
    Texture(Texture &&other) noexcept;
    auto operator=(Texture &&other) noexcept -> Texture &;
    ~Texture();

    [[nodiscard]] static auto create(TextureInfo info) noexcept -> tl::expected<Texture, Error>;

    [[nodiscard]] auto info() const noexcept -> TextureInfo;
    [[nodiscard]] auto get_dimension() const noexcept -> Dimension;
    [[nodiscard]] auto get_load_path() const noexcept -> const Path &;
    void set_load_path(Path path) noexcept;

    [[nodiscard]] auto get_data() const noexcept -> tl::expected<std::vector<std::byte>, Error>;
    [[nodiscard]] auto replace_data(std::span<const std::byte> data) noexcept -> ResultError;
    [[nodiscard]] auto mip_rgba8(std::uint32_t layer, std::uint32_t mip) const noexcept
        -> tl::expected<std::vector<std::byte>, Error>;
    [[nodiscard]] auto mse(const Texture &other) const noexcept -> tl::expected<float, Error>;
    [[nodiscard]] auto alpha_all_opaque() const noexcept -> bool;

    [[nodiscard]] auto decompress() noexcept -> ResultError;
    [[nodiscard]] auto make_transparent_alpha() noexcept -> ResultError;
    [[nodiscard]] auto convert(DXGI_FORMAT format) noexcept -> ResultError;
    [[nodiscard]] auto resize(Dimension dim) noexcept -> ResultError;
    [[nodiscard]] auto generate_mipmaps() noexcept -> ResultError;

    [[nodiscard]] auto operator==(const Texture &other) const noexcept -> bool;

private:
    friend auto optimize(Texture &&file, OptimizationSteps steps, CompressionDevice &device) noexcept -> Result;
    friend auto compute_optimization_steps(const Texture &file, const Settings &settings) noexcept
        -> OptimizationSteps;

    friend auto load(Path path) noexcept -> tl::expected<Texture, Error>;
    friend auto load(Path relative_path, std::span<std::byte> data) noexcept
        -> tl::expected<Texture, Error>;
    friend auto save(const Texture &tex) noexcept -> tl::expected<std::vector<std::byte>, Error>;

    BtuTexTexture *tex_{};
    Path load_path_;
};

[[nodiscard]] auto load(Path path) noexcept -> tl::expected<Texture, Error>;
[[nodiscard]] auto load(Path relative_path,
                        std::span<std::byte> data) noexcept -> tl::expected<Texture, Error>;

[[nodiscard]] auto save(const Texture &tex, const Path &path) noexcept -> ResultError;
[[nodiscard]] auto save(const Texture &tex) noexcept -> tl::expected<std::vector<std::byte>, Error>;

} // namespace btu::tex
