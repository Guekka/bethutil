/* Copyright (C) 2021 Edgar B
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

#include <btu/common/filesystem.hpp>
#include <btu/tex/texture.hpp>

#include "rust_ffi.hpp"

#include <cstring>
#include <utility>

namespace btu::tex {
namespace detail {
auto rust_error(const std::int32_t status) noexcept -> Error
{
    switch (status)
    {
        case 1: return Error(TextureErr::Unknown);
        case 2: return Error(TextureErr::BadInput);
        case 3: return Error(TextureErr::MemoryAllocation);
        case 4: return Error(TextureErr::WriteFailure);
        case 5: return Error(TextureErr::ReadFailure);
        default: return Error(TextureErr::Unknown);
    }
}
} // namespace detail

namespace {
[[nodiscard]] auto check_rust_status(const std::int32_t status) noexcept -> ResultError
{
    if (status == 0)
        return {};
    return tl::make_unexpected(detail::rust_error(status));
}

struct RustBufferOwner
{
    detail::RustBuffer value{};

    ~RustBufferOwner() { btu_tex_buffer_free(&value); }
};

[[nodiscard]] auto copy_buffer(const detail::RustBuffer &buffer) -> std::vector<std::byte>
{
    if (buffer.len == 0)
        return {};
    if (buffer.data == nullptr)
        throw std::bad_alloc{};

    auto result = std::vector<std::byte>(buffer.len);
    std::memcpy(result.data(), buffer.data, buffer.len);
    return result;
}
} // namespace

Texture::Texture(Texture &&other) noexcept
    : tex_(std::exchange(other.tex_, nullptr))
    , load_path_(std::move(other.load_path_))
{
}

auto Texture::operator=(Texture &&other) noexcept -> Texture &
{
    if (this == &other)
        return *this;

    if (tex_ != nullptr)
        btu_tex_free(tex_);
    tex_       = std::exchange(other.tex_, nullptr);
    load_path_ = std::move(other.load_path_);
    return *this;
}

Texture::~Texture()
{
    if (tex_ != nullptr)
        btu_tex_free(tex_);
}

auto Texture::create(const TextureInfo info) noexcept -> tl::expected<Texture, Error>
{
    auto texture = Texture{};
    const auto status = btu_tex_create(detail::RustTextureInfo{
                                           .width      = info.width,
                                           .height     = info.height,
                                           .depth      = info.depth,
                                           .array_size = info.array_size,
                                           .mip_levels = info.mip_levels,
                                           .format     = static_cast<std::int32_t>(info.format),
                                           .alpha_mode = info.alpha_mode,
                                           .is_cubemap = static_cast<std::uint32_t>(info.is_cubemap),
                                       },
                                       &texture.tex_);
    if (status != 0)
        return tl::make_unexpected(detail::rust_error(status));
    return texture;
}

auto Texture::info() const noexcept -> TextureInfo
{
    if (tex_ == nullptr)
        return {};

    const auto rust_info = btu_tex_info(tex_);
    return TextureInfo{
        .width      = rust_info.width,
        .height     = rust_info.height,
        .depth      = rust_info.depth,
        .array_size = rust_info.array_size,
        .mip_levels = rust_info.mip_levels,
        .format     = static_cast<DXGI_FORMAT>(rust_info.format),
        .alpha_mode = rust_info.alpha_mode,
        .is_cubemap = rust_info.is_cubemap != 0,
    };
}

auto Texture::get_dimension() const noexcept -> Dimension
{
    const auto tex_info = info();
    return {.w = tex_info.width, .h = tex_info.height};
}

auto Texture::get_load_path() const noexcept -> const Path &
{
    return load_path_;
}

void Texture::set_load_path(Path path) noexcept
{
    load_path_ = std::move(path);
}

auto Texture::get_data() const noexcept -> tl::expected<std::vector<std::byte>, Error>
{
    if (tex_ == nullptr)
        return tl::make_unexpected(Error(TextureErr::BadInput));

    auto buffer = RustBufferOwner{};
    if (const auto status = btu_tex_copy_data(tex_, &buffer.value); status != 0)
        return tl::make_unexpected(detail::rust_error(status));

    try
    {
        return copy_buffer(buffer.value);
    }
    catch (const std::bad_alloc &)
    {
        return tl::make_unexpected(Error(TextureErr::MemoryAllocation));
    }
}

auto Texture::replace_data(const std::span<const std::byte> data) noexcept -> ResultError
{
    if (tex_ == nullptr)
        return tl::make_unexpected(Error(TextureErr::BadInput));

    const auto *bytes = reinterpret_cast<const std::uint8_t *>(data.data());
    return check_rust_status(btu_tex_replace_data(tex_, bytes, data.size()));
}

auto Texture::mip_rgba8(const std::uint32_t layer, const std::uint32_t mip) const noexcept
    -> tl::expected<std::vector<std::byte>, Error>
{
    if (tex_ == nullptr)
        return tl::make_unexpected(Error(TextureErr::BadInput));

    auto buffer = RustBufferOwner{};
    if (const auto status = btu_tex_mip_rgba8(tex_, layer, mip, &buffer.value); status != 0)
        return tl::make_unexpected(detail::rust_error(status));

    try
    {
        return copy_buffer(buffer.value);
    }
    catch (const std::bad_alloc &)
    {
        return tl::make_unexpected(Error(TextureErr::MemoryAllocation));
    }
}

auto Texture::mse(const Texture &other) const noexcept -> tl::expected<float, Error>
{
    if (tex_ == nullptr || other.tex_ == nullptr)
        return tl::make_unexpected(Error(TextureErr::BadInput));

    auto result = 0.0F;
    if (const auto status = btu_tex_mse(tex_, other.tex_, &result); status != 0)
        return tl::make_unexpected(detail::rust_error(status));
    return result;
}

auto Texture::alpha_all_opaque() const noexcept -> bool
{
    if (tex_ == nullptr)
        return false;

    auto opaque = std::uint8_t{};
    return btu_tex_alpha_all_opaque(tex_, &opaque) == 0 && opaque != 0;
}

auto Texture::decompress() noexcept -> ResultError
{
    if (tex_ == nullptr)
        return tl::make_unexpected(Error(TextureErr::BadInput));
    return check_rust_status(btu_tex_decompress(tex_));
}

auto Texture::make_transparent_alpha() noexcept -> ResultError
{
    if (tex_ == nullptr)
        return tl::make_unexpected(Error(TextureErr::BadInput));
    return check_rust_status(btu_tex_make_transparent_alpha(tex_));
}

auto Texture::convert(const DXGI_FORMAT format) noexcept -> ResultError
{
    if (tex_ == nullptr)
        return tl::make_unexpected(Error(TextureErr::BadInput));
    return check_rust_status(btu_tex_convert(tex_, static_cast<std::int32_t>(format)));
}

auto Texture::resize(const Dimension dim) noexcept -> ResultError
{
    if (tex_ == nullptr || dim.w > UINT32_MAX || dim.h > UINT32_MAX)
        return tl::make_unexpected(Error(TextureErr::BadInput));
    return check_rust_status(btu_tex_resize(tex_, static_cast<std::uint32_t>(dim.w),
                                            static_cast<std::uint32_t>(dim.h)));
}

auto Texture::generate_mipmaps() noexcept -> ResultError
{
    if (tex_ == nullptr)
        return tl::make_unexpected(Error(TextureErr::BadInput));
    return check_rust_status(btu_tex_generate_mipmaps(tex_));
}

auto Texture::operator==(const Texture &other) const noexcept -> bool
{
    if (load_path_ != other.load_path_)
        return false;
    if (tex_ == nullptr || other.tex_ == nullptr)
        return tex_ == other.tex_;
    return btu_tex_equal(tex_, other.tex_) != 0;
}

auto load(Path path) noexcept -> tl::expected<Texture, Error>
{
    auto data = common::read_file(path);
    if (!data)
        return tl::make_unexpected(data.error());
    return load(std::move(path), std::span<std::byte>{*data});
}

auto load(Path relative_path, const std::span<std::byte> data) noexcept -> tl::expected<Texture, Error>
{
    auto texture = Texture{};
    const auto *bytes = reinterpret_cast<const std::uint8_t *>(data.data());
    const auto status = btu_tex_load(bytes, data.size(), &texture.tex_);
    if (status != 0)
        return tl::make_unexpected(detail::rust_error(status));

    texture.set_load_path(std::move(relative_path));
    return texture;
}

auto save(const Texture &tex, const Path &path) noexcept -> ResultError
{
    auto data = save(tex);
    if (!data)
        return tl::make_unexpected(data.error());
    return common::write_file(path, *data);
}

auto save(const Texture &tex) noexcept -> tl::expected<std::vector<std::byte>, Error>
{
    if (tex.tex_ == nullptr)
        return tl::make_unexpected(Error(TextureErr::BadInput));

    auto buffer = RustBufferOwner{};
    if (const auto status = btu_tex_save(tex.tex_, &buffer.value); status != 0)
        return tl::make_unexpected(detail::rust_error(status));

    try
    {
        return copy_buffer(buffer.value);
    }
    catch (const std::bad_alloc &)
    {
        return tl::make_unexpected(Error(TextureErr::MemoryAllocation));
    }
}
} // namespace btu::tex
