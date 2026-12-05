/* Copyright (C) 2021 Edgar B
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

#include "./utils.hpp"

#include <btu/tex/dxgi.hpp>
#include <btu/tex/optimize.hpp>
#include <btu/tex/texture.hpp>

auto operator<<(std::ostream &os, const btu::tex::OptimizationSteps &s) -> std::ostream &
{
    const auto dim = s.resize.value_or(btu::tex::Dimension{});
    return os << "add_trans_alpha: " << s.add_transparent_alpha
              << ";format: " << btu::common::as_ascii(btu::tex::to_string(s.best_format)) << ""
              << ";mips: " << s.mipmaps << "; resize x:" << dim.w << " y:" << dim.h;
}

const auto no_explicit_sets = []() noexcept {
    auto sets          = btu::tex::Settings::get(btu::Game::SSE);
    sets.output_format = btu::tex::BestFormatFor{
        .uncompressed               = DXGI_FORMAT_R8G8B8A8_UNORM,
        .uncompressed_without_alpha = DXGI_FORMAT_R8G8B8A8_UNORM,
        .compressed                 = DXGI_FORMAT_BC7_UNORM,
        .compressed_without_alpha   = DXGI_FORMAT_BC5_UNORM,
    };
    sets.use_format_whitelist = false;
    sets.compress             = false;
    sets.mipmaps              = false;
    sets.resize               = std::monostate{};
    return sets;
}();

const auto resize_sets = []() noexcept {
    auto sets   = no_explicit_sets;
    sets.resize = btu::tex::util::ResizeRatio{.ratio = 7, .min = {128, 128}};
    return sets;
}();

const auto mipmaps_sets = []() noexcept {
    auto sets    = no_explicit_sets;
    sets.mipmaps = true;
    return sets;
}();

const auto compress_whitelist_mips_resize_sets = []() noexcept {
    auto sets                 = no_explicit_sets;
    sets.use_format_whitelist = true;
    sets.allowed_formats      = {DXGI_FORMAT_BC7_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM};
    sets.compress             = true;
    sets.mipmaps              = true;
    sets.resize               = btu::tex::util::ResizeRatio{.ratio = 7, .min = {128, 128}};
    return sets;
}();

const auto landscape_sets = [] {
    auto sets               = no_explicit_sets;
    sets.landscape_textures = {u8"landscape/file.dds"};
    return sets;
}();

constexpr auto bc5_512_no_mips_meta = [] {
    return btu::tex::TextureInfo{
        .width = 512,
        .height = 512,
        .depth = 1,
        .array_size = 1,
        .mip_levels = 1,
        .format = DXGI_FORMAT_BC5_UNORM,
    };
}();

constexpr auto r8g8b8a8_512_no_mips_meta = [] {
    auto info   = bc5_512_no_mips_meta;
    info.format = DXGI_FORMAT_R8G8B8A8_UNORM;
    return info;
}();

constexpr auto r8g8b8a8_512_with_mips_meta = [] {
    auto info      = bc5_512_no_mips_meta;
    info.mip_levels = 4;
    info.format    = DXGI_FORMAT_R8G8B8A8_UNORM;
    return info;
}();

constexpr auto bc7_512_no_mips_meta = [] {
    auto info   = bc5_512_no_mips_meta;
    info.format = DXGI_FORMAT_BC7_UNORM;
    return info;
}();

void add_opaque_alpha(btu::tex::Texture &tex)
{
    REQUIRE(!btu::tex::format_is_compressed(tex.info().format));
    auto data = tex.get_data();
    REQUIRE(data);
    std::fill(data->begin(), data->end(), std::byte{0xff});
    REQUIRE(tex.replace_data(*data));
    REQUIRE(tex.alpha_all_opaque());
}

auto generate_tex(const btu::tex::TextureInfo &info) -> btu::tex::Texture
{
    auto tex = btu::tex::Texture::create(info);
    REQUIRE(tex);
    return std::move(*tex);
}

[[nodiscard]] auto generate_opaque_tex(btu::tex::TextureInfo meta) -> btu::tex::Texture
{
    auto tex = generate_tex(meta);
    // if format does not have alpha, it's already opaque
    if (btu::tex::format_has_alpha(meta.format))
        add_opaque_alpha(tex);
    return tex;
}

[[nodiscard]] auto generate_landscape_tex(btu::tex::TextureInfo meta) -> btu::tex::Texture
{
    auto tex = generate_opaque_tex(meta);
    tex.set_load_path(u8"textures/landscape/file.dds");
    return tex;
}

using btu::tex::compute_optimization_steps, btu::tex::optimize;

TEST_CASE("compute_optimization_steps", "[src]")
{
    SECTION("bc5_512_no_mips_meta")
    {
        auto tex = generate_tex(bc5_512_no_mips_meta);
        auto res = compute_optimization_steps(tex, compress_whitelist_mips_resize_sets);
        CHECK(res.resize == btu::tex::Dimension{128, 128});
        CHECK_FALSE(res.add_transparent_alpha);
        CHECK(res.mipmaps);
        CHECK(res.best_format == compress_whitelist_mips_resize_sets.output_format.compressed_without_alpha);
        CHECK(res.convert);
    }
    SECTION("landscape texture")
    {
        auto tex = generate_landscape_tex(r8g8b8a8_512_no_mips_meta);

        auto res = compute_optimization_steps(tex, landscape_sets);
        CHECK(res.resize == std::nullopt);
        CHECK(res.add_transparent_alpha);
        CHECK_FALSE(res.mipmaps);
        CHECK(res.best_format == landscape_sets.output_format.uncompressed);
        CHECK_FALSE(res.convert);
    }
    SECTION("do not compress to same format as current")
    {
        auto tex       = generate_tex(bc7_512_no_mips_meta);
        auto sets      = compress_whitelist_mips_resize_sets;
        sets.resize    = {};
        const auto res = compute_optimization_steps(tex, sets);
        CHECK(res.resize == std::nullopt);
        CHECK_FALSE(res.add_transparent_alpha);
        CHECK(res.mipmaps);
        CHECK(res.best_format == sets.output_format.compressed);
        CHECK_FALSE(res.convert);
    }
    SECTION("do not recompress if already compressed")
    {
        auto tex      = generate_tex(bc5_512_no_mips_meta);
        auto sets     = landscape_sets;
        sets.compress = true;

        const auto res = compute_optimization_steps(tex, sets);
        CHECK(res.resize == std::nullopt);
        CHECK_FALSE(res.add_transparent_alpha);
        CHECK_FALSE(res.mipmaps);
        CHECK(res.best_format == sets.output_format.compressed_without_alpha);
        CHECK_FALSE(res.convert);
    }
    SECTION("best_format has alpha if add_transparent_alpha, even on texture without alpha")
    {
        auto tex = generate_landscape_tex(bc5_512_no_mips_meta);

        const auto res = compute_optimization_steps(tex, landscape_sets);
        CHECK(res.resize == std::nullopt);
        CHECK(res.add_transparent_alpha);
        CHECK_FALSE(res.mipmaps);
        CHECK(res.best_format == landscape_sets.output_format.compressed);
        CHECK_FALSE(res.convert);
    }
    SECTION("nothing to do for texture without alpha")
    {
        auto tex  = generate_opaque_tex(r8g8b8a8_512_no_mips_meta);
        auto sets = no_explicit_sets;

        const auto res = compute_optimization_steps(tex, sets);
        CHECK(res.resize == std::nullopt);
        CHECK_FALSE(res.add_transparent_alpha);
        CHECK_FALSE(res.mipmaps);
        CHECK(res.best_format == sets.output_format.uncompressed_without_alpha);
        CHECK_FALSE(res.convert);
    }
    SECTION("nothing to do for texture with alpha")
    {
        auto tex  = generate_tex(r8g8b8a8_512_no_mips_meta);
        auto sets = no_explicit_sets;

        const auto res = compute_optimization_steps(tex, sets);
        CHECK(res.resize == std::nullopt);
        CHECK_FALSE(res.add_transparent_alpha);
        CHECK_FALSE(res.mipmaps);
        CHECK(res.best_format == sets.output_format.uncompressed);
        CHECK_FALSE(res.convert);
    }
    SECTION("nothing to do for compressed texture")
    {
        auto tex  = generate_tex(bc7_512_no_mips_meta);
        auto sets = no_explicit_sets;

        const auto res = compute_optimization_steps(tex, sets);
        CHECK(res.resize == std::nullopt);
        CHECK_FALSE(res.add_transparent_alpha);
        CHECK_FALSE(res.mipmaps);
        CHECK(res.best_format == sets.output_format.compressed);
        CHECK_FALSE(res.convert);
    }
    SECTION("resizing texture without alpha keeps a format without alpha")
    {
        auto tex  = generate_opaque_tex(r8g8b8a8_512_no_mips_meta);
        auto sets = resize_sets;

        const auto res = compute_optimization_steps(tex, sets);
        CHECK(res.resize);
        CHECK_FALSE(res.add_transparent_alpha);
        CHECK_FALSE(res.mipmaps);
        CHECK(res.best_format == sets.output_format.uncompressed_without_alpha);
        CHECK_FALSE(res.convert);
    }
    SECTION("resizing always keeps mipmaps")
    {
        auto tex  = generate_tex(r8g8b8a8_512_with_mips_meta);
        auto sets = resize_sets;

        const auto res = compute_optimization_steps(tex, sets);
        CHECK(res.resize);
        CHECK_FALSE(res.add_transparent_alpha);
        CHECK(res.mipmaps);
        CHECK(res.best_format == sets.output_format.uncompressed);
        CHECK_FALSE(res.convert);
    }
    SECTION("resizing compressed texture keeps the compression")
    {
        auto tex  = generate_tex(bc7_512_no_mips_meta);
        auto sets = resize_sets;

        const auto res = compute_optimization_steps(tex, sets);
        CHECK(res.resize);
        CHECK_FALSE(res.add_transparent_alpha);
        CHECK_FALSE(res.mipmaps);
        CHECK(res.best_format == sets.output_format.compressed);
        CHECK_FALSE(res.convert);
    }
}

TEST_CASE("tex_optimize", "[src]")
{
    SECTION("full settings, uncompressed texture without alpha")
    {
        auto sets  = compress_whitelist_mips_resize_sets;
        auto tex   = generate_opaque_tex(r8g8b8a8_512_no_mips_meta);
        auto steps = compute_optimization_steps(tex, sets);
        auto res   = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res.has_value());

        const auto res_info = res->info();

        CHECK(res_info.width == 128);
        CHECK(res_info.height == 128);
        CHECK(res_info.depth == 1);
        CHECK(res_info.array_size == 1);
        CHECK(res_info.mip_levels == 8);
        CHECK(res_info.format == sets.output_format.compressed_without_alpha);
    }
    SECTION("full settings, uncompressed texture with alpha")
    {
        auto sets  = compress_whitelist_mips_resize_sets;
        auto tex   = generate_tex(r8g8b8a8_512_no_mips_meta);
        auto steps = compute_optimization_steps(tex, sets);
        auto res   = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res.has_value());

        const auto res_info = res->info();

        CHECK(res_info.width == 128);
        CHECK(res_info.height == 128);
        CHECK(res_info.depth == 1);
        CHECK(res_info.array_size == 1);
        CHECK(res_info.mip_levels == 8);
        CHECK(res_info.format == sets.output_format.compressed);
    }
    SECTION("full settings, compressed texture without alpha")
    {
        auto sets  = compress_whitelist_mips_resize_sets;
        auto tex   = generate_tex(bc5_512_no_mips_meta);
        auto steps = compute_optimization_steps(tex, sets);
        auto res   = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res.has_value());

        const auto res_info = res->info();

        CHECK(res_info.width == 128);
        CHECK(res_info.height == 128);
        CHECK(res_info.depth == 1);
        CHECK(res_info.array_size == 1);
        CHECK(res_info.mip_levels == 8);
        CHECK(res_info.format == sets.output_format.compressed_without_alpha);
    }
    SECTION("full settings, compressed texture with alpha")
    {
        auto sets  = compress_whitelist_mips_resize_sets;
        auto tex   = generate_tex(bc7_512_no_mips_meta);
        auto steps = compute_optimization_steps(tex, sets);
        auto res   = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res.has_value());

        const auto res_info = res->info();

        CHECK(res_info.width == 128);
        CHECK(res_info.height == 128);
        CHECK(res_info.depth == 1);
        CHECK(res_info.array_size == 1);
        CHECK(res_info.mip_levels == 8);
        CHECK(res_info.format == sets.output_format.compressed);
    }
    SECTION("resize compressed")
    {
        auto sets  = resize_sets;
        auto tex   = generate_tex(bc7_512_no_mips_meta);
        auto steps = compute_optimization_steps(tex, sets);
        auto res   = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res.has_value());

        const auto res_info = res->info();

        CHECK(res_info.width == 128);
        CHECK(res_info.height == 128);
        CHECK(res_info.depth == 1);
        CHECK(res_info.array_size == 1);
        CHECK(res_info.mip_levels == 1);
        CHECK(res_info.format == sets.output_format.compressed);
    }
    SECTION("resize uncompressed without alpha")
    {
        auto sets  = resize_sets;
        auto tex   = generate_opaque_tex(r8g8b8a8_512_no_mips_meta);
        auto steps = compute_optimization_steps(tex, sets);
        auto res   = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res.has_value());

        const auto res_info = res->info();

        CHECK(res_info.width == 128);
        CHECK(res_info.height == 128);
        CHECK(res_info.depth == 1);
        CHECK(res_info.array_size == 1);
        CHECK(res_info.mip_levels == 1);
        CHECK(res_info.format == sets.output_format.uncompressed_without_alpha);

        CHECK(res->alpha_all_opaque());
    }
    SECTION("resize uncompressed with alpha")
    {
        auto sets  = resize_sets;
        auto tex   = generate_tex(r8g8b8a8_512_no_mips_meta);
        auto steps = compute_optimization_steps(tex, sets);
        auto res   = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res.has_value());

        const auto res_info = res->info();

        CHECK(res_info.width == 128);
        CHECK(res_info.height == 128);
        CHECK(res_info.depth == 1);
        CHECK(res_info.array_size == 1);
        CHECK(res_info.mip_levels == 1);
        CHECK(res_info.format == sets.output_format.uncompressed);
        CHECK(!res->alpha_all_opaque());
    }
    SECTION("mipmaps uncompressed without alpha")
    {
        auto sets  = mipmaps_sets;
        auto tex   = generate_opaque_tex(r8g8b8a8_512_no_mips_meta);
        auto steps = compute_optimization_steps(tex, sets);
        auto res   = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res.has_value());

        const auto res_info = res->info();

        CHECK(res_info.width == 512);
        CHECK(res_info.height == 512);
        CHECK(res_info.depth == 1);
        CHECK(res_info.array_size == 1);
        CHECK(res_info.mip_levels == 10);
        CHECK(res_info.format == sets.output_format.uncompressed_without_alpha);

        CHECK(res->alpha_all_opaque());
    }
    SECTION("landscape texture")
    {
        auto tex   = generate_landscape_tex(r8g8b8a8_512_no_mips_meta);
        auto steps = compute_optimization_steps(tex, landscape_sets);
        auto res   = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res.has_value());

        const auto res_info = res->info();

        CHECK(res_info.width == 512);
        CHECK(res_info.height == 512);
        CHECK(res_info.depth == 1);
        CHECK(res_info.array_size == 1);
        CHECK(res_info.mip_levels == 1);
        CHECK(res_info.format == landscape_sets.output_format.uncompressed);

        CHECK(!res->alpha_all_opaque());
    }
    SECTION("fails to add transparent alpha to a format without alpha")
    {
        auto tex   = generate_landscape_tex(bc5_512_no_mips_meta);
        auto steps = compute_optimization_steps(tex, landscape_sets);
        steps.best_format = DXGI_FORMAT_BC5_UNORM; // no alpha
        const auto res    = optimize(std::move(tex), steps, compression_dev);
        REQUIRE_FALSE(res.has_value());
        CHECK(res.error() == btu::tex::TextureErr::BadInput);
    }
    SECTION("fails if output format would remove non-opaque alpha")
    {
        auto tex = generate_tex(r8g8b8a8_512_no_mips_meta);
        auto data = tex.get_data();
        REQUIRE(data);
        std::fill(data->begin(), data->end(), std::byte{0xff});
        (*data)[3] = std::byte{0x80};
        REQUIRE(tex.replace_data(*data));

        auto steps          = compute_optimization_steps(tex, no_explicit_sets);
        steps.best_format   = DXGI_FORMAT_BC5_UNORM; // no alpha
        steps.convert       = true;
        steps.add_transparent_alpha = false;
        const auto res = optimize(std::move(tex), steps, compression_dev);
        REQUIRE_FALSE(res.has_value());
        CHECK(res.error() == btu::tex::TextureErr::BadInput);
    }
    SECTION("expected_dir")
    {
        auto sets = compress_whitelist_mips_resize_sets;
        // go back to more common settings
        sets.output_format = btu::tex::Settings::get(btu::Game::SSE).output_format;
        // Change X8 to A8, as X8 is saved and loaded as A8 anyway, just without alpha bits.
        sets.output_format.uncompressed_without_alpha = DXGI_FORMAT_R8G8B8A8_UNORM;
        sets.resize                                   = btu::tex::Dimension{.w = 128, .h = 128};
        test_expected_dir(u8"optimize", [&](auto &&f) {
            const btu::tex::OptimizationSteps steps = btu::tex::compute_optimization_steps(f, sets);
            return btu::tex::optimize(std::forward<decltype(f)>(f), steps, compression_dev);
        });
    }
}

TEST_CASE("tex_optimize edge cases", "[src]")
{
    SECTION("tiny non-power-of-two input keeps alpha and builds its short mip chain")
    {
        auto info       = r8g8b8a8_512_no_mips_meta;
        info.width      = 3;
        info.height     = 2;
        auto tex        = generate_tex(info);
        auto sets       = no_explicit_sets;
        sets.compress   = true;
        sets.mipmaps    = true;
        const auto steps = compute_optimization_steps(tex, sets);

        CHECK(steps.best_format == sets.output_format.uncompressed);
        CHECK(steps.convert);
        CHECK(steps.mipmaps);

        auto res = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res);
        const auto res_info = res->info();
        CHECK(res_info.width == 3);
        CHECK(res_info.height == 2);
        CHECK(res_info.mip_levels == 2);
        CHECK(res_info.format == DXGI_FORMAT_R8G8B8A8_UNORM);
        CHECK_FALSE(res->alpha_all_opaque());

        const auto last_mip = res->mip_rgba8(0, 1);
        REQUIRE(last_mip);
        CHECK(last_mip->size() == 4);
    }
    SECTION("a small already-compressed block remains readable after optimization")
    {
        auto info   = bc5_512_no_mips_meta;
        info.width  = 2;
        info.height = 2;
        info.format = DXGI_FORMAT_BC1_UNORM;
        auto tex    = generate_tex(info);
        auto sets   = no_explicit_sets;
        sets.output_format.compressed_without_alpha = DXGI_FORMAT_BC1_UNORM;
        const auto steps = compute_optimization_steps(tex, sets);
        CHECK(steps.best_format == DXGI_FORMAT_BC1_UNORM);

        auto res = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res);
        const auto res_info = res->info();
        CHECK(res_info.width == 2);
        CHECK(res_info.height == 2);
        CHECK(res_info.mip_levels == 1);
        CHECK(res_info.format == DXGI_FORMAT_BC1_UNORM);
        const auto pixels = res->mip_rgba8(0, 0);
        REQUIRE(pixels);
        CHECK(pixels->size() == 2 * 2 * 4);
    }
    SECTION("odd dimensions stay uncompressed without changing source pixels")
    {
        auto info   = r8g8b8a8_512_no_mips_meta;
        info.width  = 7;
        info.height = 5;
        auto tex    = generate_tex(info);
        auto data   = tex.get_data();
        REQUIRE(data);
        for (std::size_t i = 0; i < data->size(); ++i)
            (*data)[i] = static_cast<std::byte>(i % 251);
        const auto original = *data;
        REQUIRE(tex.replace_data(*data));

        auto sets     = no_explicit_sets;
        sets.compress = true;
        const auto steps = compute_optimization_steps(tex, sets);
        CHECK(steps.best_format == sets.output_format.uncompressed);
        CHECK(steps.convert);

        auto res = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res);
        const auto res_info = res->info();
        CHECK(res_info.width == 7);
        CHECK(res_info.height == 5);
        CHECK(res_info.mip_levels == 1);
        CHECK(res_info.format == DXGI_FORMAT_R8G8B8A8_UNORM);
        const auto output = res->get_data();
        REQUIRE(output);
        CHECK(*output == original);
    }
    SECTION("resizing a partial existing mip chain regenerates all levels")
    {
        auto info         = r8g8b8a8_512_no_mips_meta;
        info.width        = 15;
        info.height       = 9;
        info.mip_levels   = 2;
        auto tex          = generate_tex(info);
        auto sets         = resize_sets;
        sets.resize       = btu::tex::Dimension{.w = 8, .h = 4};
        const auto steps  = compute_optimization_steps(tex, sets);

        REQUIRE(steps.resize);
        CHECK(*steps.resize == btu::tex::Dimension{8, 4});
        CHECK(steps.mipmaps);

        auto res = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res);
        const auto res_info = res->info();
        CHECK(res_info.width == 8);
        CHECK(res_info.height == 4);
        CHECK(res_info.mip_levels == 4);
        CHECK(res_info.format == DXGI_FORMAT_R8G8B8A8_UNORM);
        const auto last_mip = res->mip_rgba8(0, 3);
        REQUIRE(last_mip);
        CHECK(last_mip->size() == 4);
    }
    SECTION("a one-pixel image already has its complete mip chain")
    {
        auto info   = r8g8b8a8_512_no_mips_meta;
        info.width  = 1;
        info.height = 1;
        auto tex    = generate_tex(info);
        const auto steps = compute_optimization_steps(tex, mipmaps_sets);
        CHECK_FALSE(steps.mipmaps);

        auto res = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res);
        const auto res_info = res->info();
        CHECK(res_info.width == 1);
        CHECK(res_info.height == 1);
        CHECK(res_info.mip_levels == 1);
        CHECK(res_info.format == DXGI_FORMAT_R8G8B8A8_UNORM);
    }
    SECTION("opaque alpha metadata allows an alpha-free target")
    {
        auto info        = r8g8b8a8_512_no_mips_meta;
        info.width       = 4;
        info.height      = 4;
        info.alpha_mode  = 3;
        auto tex         = generate_tex(info);
        auto data        = tex.get_data();
        REQUIRE(data);
        (*data)[0] = std::byte{42};
        (*data)[3] = std::byte{0};
        REQUIRE(tex.replace_data(*data));

        auto sets = no_explicit_sets;
        sets.output_format.uncompressed_without_alpha = DXGI_FORMAT_R8_UNORM;
        const auto steps = compute_optimization_steps(tex, sets);
        CHECK(steps.best_format == DXGI_FORMAT_R8_UNORM);

        auto res = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res);
        const auto res_info = res->info();
        CHECK(res_info.format == DXGI_FORMAT_R8_UNORM);
        const auto output = res->get_data();
        REQUIRE(output);
        REQUIRE_FALSE(output->empty());
        CHECK((*output)[0] == std::byte{42});
    }
    SECTION("array textures preserve every layer through mip generation")
    {
        auto info       = r8g8b8a8_512_no_mips_meta;
        info.width      = 8;
        info.height     = 4;
        info.array_size = 2;
        auto tex        = generate_tex(info);
        const auto steps = compute_optimization_steps(tex, mipmaps_sets);

        auto res = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res);
        const auto res_info = res->info();
        CHECK(res_info.array_size == 2);
        CHECK_FALSE(res_info.is_cubemap);
        CHECK(res_info.mip_levels == 4);
        const auto last_layer_mip = res->mip_rgba8(1, 3);
        REQUIRE(last_layer_mip);
        CHECK(last_layer_mip->size() == 4);
    }
    SECTION("cubemap faces preserve their array shape through mip generation")
    {
        auto info          = r8g8b8a8_512_no_mips_meta;
        info.width         = 4;
        info.height        = 4;
        info.is_cubemap    = true;
        auto tex           = generate_tex(info);
        const auto steps   = compute_optimization_steps(tex, mipmaps_sets);

        auto res = optimize(std::move(tex), steps, compression_dev);
        REQUIRE(res);
        const auto res_info = res->info();
        CHECK(res_info.array_size == 1);
        CHECK(res_info.is_cubemap);
        CHECK(res_info.mip_levels == 3);
        const auto last_face_mip = res->mip_rgba8(5, 2);
        REQUIRE(last_face_mip);
        CHECK(last_face_mip->size() == 4);
    }
}
