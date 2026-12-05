#include <btu/common/filesystem.hpp>
#include <btu/tex/compression_device.hpp>
#include <btu/tex/dxgi.hpp>
#include <btu/tex/functions.hpp>

#if defined(BETHUTIL_TEX_BENCH_BASIS_BC7F) && BETHUTIL_TEX_BENCH_BASIS_BC7F
#include "basisu_transcoder_internal.h"
#include <omp.h>
#endif

#include <algorithm>
#include <chrono>
#include <cstdlib>
#include <cstdint>
#include <ctime>
#include <iomanip>
#include <iostream>
#include <mutex>
#include <optional>
#include <string_view>
#include <vector>

#ifndef BETHUTIL_TEX_BENCH_MIPPLE
#define BETHUTIL_TEX_BENCH_MIPPLE 0
#endif
#ifndef BETHUTIL_TEX_BENCH_BASIS_BC7F
#define BETHUTIL_TEX_BENCH_BASIS_BC7F 0
#endif

namespace {
using namespace btu::tex;

#if BETHUTIL_TEX_BENCH_BASIS_BC7F
constexpr std::string_view backend = "basis-bc7f";
#elif BETHUTIL_TEX_BENCH_MIPPLE
constexpr std::string_view backend = "mipple";
#else
constexpr std::string_view backend = "rust-default";
#endif

struct MippleProfile
{
    double source_extract_seconds{};
    double surface_build_seconds{};
    double pipeline_encode_seconds{};
    double pipeline_base_seconds{};
    double output_append_seconds{};
};

#if BETHUTIL_TEX_BENCH_MIPPLE
extern "C" {
void btu_tex_mipple_profile_reset();
auto btu_tex_mipple_profile_get(MippleProfile *output) -> std::int32_t;
}
#endif

struct PhaseTimings
{
    double load_seconds{};
    double operation_seconds{};
    double save_seconds{};
};

#if BETHUTIL_TEX_BENCH_BASIS_BC7F
auto encode_basis_bc7f(Texture &&source) -> Result
{
    const auto info = source.info();
    if (info.depth != 1 || info.array_size != 1 || info.mip_levels != 1 || info.is_cubemap
        || info.width % 4 != 0 || info.height % 4 != 0)
        return tl::make_unexpected(Error(TextureErr::BadInput));

    const auto rgba = source.mip_rgba8(0, 0);
    if (!rgba)
        return tl::make_unexpected(rgba.error());

    const auto blocks_w = static_cast<std::size_t>(info.width / 4);
    const auto blocks_h = static_cast<std::size_t>(info.height / 4);
    const auto block_count = blocks_w * blocks_h;
    auto blocks = std::vector<std::byte>(block_count * 16);
    const auto *pixels = reinterpret_cast<const std::uint8_t *>(rgba->data());
    static auto init_flag = std::once_flag{};
    std::call_once(init_flag, [] { basist::bc7f::init(); });

    const auto *level_env = std::getenv("BTU_BASIS_BC7F_LEVEL");
    const auto level = std::clamp(std::atoi(level_env != nullptr ? level_env : "1"), 0, 2);
    const std::uint32_t flags[] = {
        basist::bc7f::cPackBC7FlagDefault,
        basist::bc7f::cPackBC7FlagDefaultPartiallyAnalytical,
        basist::bc7f::cPackBC7FlagDefaultNonAnalytical,
    };
    const auto threads = std::max(1, omp_get_max_threads());
#pragma omp parallel for num_threads(threads) schedule(static)
    for (auto block_id = 0LL; block_id < static_cast<long long>(block_count); ++block_id)
    {
        const auto bx = static_cast<std::size_t>(block_id) % blocks_w;
        const auto by = static_cast<std::size_t>(block_id) / blocks_w;
        basist::color_rgba block[16]{};
        for (std::size_t y = 0; y < 4; ++y)
        {
            for (std::size_t x = 0; x < 4; ++x)
            {
                const auto source_offset = ((by * 4 + y) * info.width + bx * 4 + x) * 4;
                auto &pixel = block[y * 4 + x];
                pixel.r = pixels[source_offset + 0];
                pixel.g = pixels[source_offset + 1];
                pixel.b = pixels[source_offset + 2];
                pixel.a = pixels[source_offset + 3];
            }
        }
        auto *output = reinterpret_cast<std::uint8_t *>(blocks.data())
                     + static_cast<std::size_t>(block_id) * 16;
        basist::bc7f::fast_pack_bc7_auto_rgba(output, block, flags[level]);
    }

    auto output_info = info;
    output_info.format = DXGI_FORMAT_BC7_UNORM;
    auto output = Texture::create(output_info);
    if (!output)
        return tl::make_unexpected(output.error());
    if (auto status = output->replace_data(std::span<const std::byte>(blocks)); !status)
        return tl::make_unexpected(status.error());
    return std::move(*output);
}
#endif

auto run_operation(std::string_view operation,
                   const btu::Path &input,
                   std::span<std::byte> bytes,
                   CompressionDevice &device,
                   PhaseTimings &timings,
                   [[maybe_unused]] std::optional<MippleProfile> &mipple_profile)
    -> tl::expected<std::vector<std::byte>, Error>
{
    auto started = std::chrono::steady_clock::now();
    auto loaded = load(input, bytes);
    timings.load_seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
    if (!loaded)
        return tl::make_unexpected(loaded.error());

#if BETHUTIL_TEX_BENCH_MIPPLE
    btu_tex_mipple_profile_reset();
#endif
    started = std::chrono::steady_clock::now();
    auto result = [&]() -> Result {
        if (operation == "roundtrip")
            return std::move(*loaded);
        if (operation == "decompress")
            return decompress(std::move(*loaded));
        if (operation == "resize")
        {
            const auto dim = loaded->get_dimension();
            return resize(std::move(*loaded), {std::max<size_t>(1, dim.w / 2), std::max<size_t>(1, dim.h / 2)});
        }
        if (operation == "mipmaps")
            return generate_mipmaps(std::move(*loaded));
        if (operation == "bc1")
            return convert(std::move(*loaded), DXGI_FORMAT_BC1_UNORM, device);
        if (operation == "bc2")
            return convert(std::move(*loaded), DXGI_FORMAT_BC2_UNORM, device);
        if (operation == "bc3")
            return convert(std::move(*loaded), DXGI_FORMAT_BC3_UNORM, device);
        if (operation == "bc4")
            return convert(std::move(*loaded), DXGI_FORMAT_BC4_UNORM, device);
        if (operation == "bc5")
            return convert(std::move(*loaded), DXGI_FORMAT_BC5_UNORM, device);
        if (operation == "bc6")
            return convert(std::move(*loaded), DXGI_FORMAT_BC6H_UF16, device);
        if (operation == "bc7")
            return convert(std::move(*loaded), DXGI_FORMAT_BC7_UNORM, device);
#if BETHUTIL_TEX_BENCH_BASIS_BC7F
        if (operation == "basis-bc7f")
            return encode_basis_bc7f(std::move(*loaded));
#endif
        return tl::make_unexpected(Error(TextureErr::BadInput));
    }();
    timings.operation_seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
    if (!result)
        return tl::make_unexpected(result.error());

#if BETHUTIL_TEX_BENCH_MIPPLE
    MippleProfile profile{};
    if (btu_tex_mipple_profile_get(&profile) == 1)
        mipple_profile = profile;
#endif

    started = std::chrono::steady_clock::now();
    auto output = save(*result);
    timings.save_seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
    return output;
}

auto median(std::vector<double> values) -> double
{
    std::ranges::sort(values);
    return values[values.size() / 2];
}
} // namespace

auto main(int argc, char **argv) -> int
{
    if (argc < 5 || argc > 6)
    {
        std::cerr << "usage: texture_api_bench <roundtrip|decompress|resize|mipmaps|bc1|bc2|bc3|bc4|bc5|bc6|bc7|basis-bc7f> <input.dds> <runs> <warmups> [output.dds]\n";
        return EXIT_FAILURE;
    }

    const std::string_view operation = argv[1];
    const btu::Path input             = argv[2];
    const auto runs                  = static_cast<size_t>(std::strtoull(argv[3], nullptr, 10));
    const auto warmups               = static_cast<size_t>(std::strtoull(argv[4], nullptr, 10));
    const auto output                = argc == 6 ? btu::Path(argv[5]) : btu::Path{};
    if (runs == 0)
    {
        std::cerr << "runs must be greater than zero\n";
        return EXIT_FAILURE;
    }

    auto input_data = btu::common::read_file(input);
    if (!input_data)
    {
        std::cerr << input_data.error() << '\n';
        return EXIT_FAILURE;
    }

    CompressionDevice device{CompressionMode::CpuOnly};
    std::vector<double> wall_samples;
    std::vector<double> cpu_samples;
    std::vector<double> load_samples;
    std::vector<double> operation_samples;
    std::vector<double> save_samples;
#if BETHUTIL_TEX_BENCH_MIPPLE
    std::vector<MippleProfile> mipple_profiles;
#endif
    std::vector<std::byte> last_output;
    wall_samples.reserve(runs);
    cpu_samples.reserve(runs);
    load_samples.reserve(runs);
    operation_samples.reserve(runs);
    save_samples.reserve(runs);

    for (size_t i = 0; i < warmups + runs; ++i)
    {
        const auto cpu_start = std::clock();
        const auto start = std::chrono::steady_clock::now();
        auto timings = PhaseTimings{};
        auto profile = std::optional<MippleProfile>{};
        auto data = run_operation(operation, input, *input_data, device, timings, profile);
        const auto end = std::chrono::steady_clock::now();
        const auto cpu_end = std::clock();
        if (!data)
        {
            std::cerr << data.error() << '\n';
            return EXIT_FAILURE;
        }
        if (i >= warmups)
        {
            wall_samples.push_back(std::chrono::duration<double>(end - start).count());
            cpu_samples.push_back(static_cast<double>(cpu_end - cpu_start) / CLOCKS_PER_SEC);
            load_samples.push_back(timings.load_seconds);
            operation_samples.push_back(timings.operation_seconds);
            save_samples.push_back(timings.save_seconds);
#if BETHUTIL_TEX_BENCH_MIPPLE
            if (profile)
                mipple_profiles.push_back(*profile);
#endif
        }
        last_output = std::move(*data);
    }

    const double median_wall = median(wall_samples);
    const double median_cpu  = median(cpu_samples);
    if (!output.empty())
    {
        if (auto res = btu::common::write_file(output, last_output); !res)
        {
            std::cerr << res.error() << '\n';
            return EXIT_FAILURE;
        }
    }

    std::cout << std::setprecision(9) << "{\"backend\":\"" << backend << "\",\"operation\":\""
              << operation << "\",\"runs\":" << runs << ",\"warmups\":" << warmups
              << ",\"median_wall_seconds\":" << median_wall
              << ",\"median_process_cpu_seconds\":" << median_cpu << ",\"wall_samples_seconds\":[";
    for (size_t i = 0; i < wall_samples.size(); ++i)
    {
        if (i != 0)
            std::cout << ',';
        std::cout << wall_samples[i];
    }
    std::cout << "],\"process_cpu_samples_seconds\":[";
    for (size_t i = 0; i < cpu_samples.size(); ++i)
    {
        if (i != 0)
            std::cout << ',';
        std::cout << cpu_samples[i];
    }
    std::cout << "],\"phase_median_seconds\":{\"load\":" << median(load_samples)
              << ",\"operation\":" << median(operation_samples)
              << ",\"save\":" << median(save_samples) << "},\"phase_samples_seconds\":{\"load\":[";
    const auto write_samples = [](const std::vector<double> &samples) {
        for (size_t i = 0; i < samples.size(); ++i)
        {
            if (i != 0)
                std::cout << ',';
            std::cout << samples[i];
        }
    };
    write_samples(load_samples);
    std::cout << "],\"operation\":[";
    write_samples(operation_samples);
    std::cout << "],\"save\":[";
    write_samples(save_samples);
    std::cout << "]},\"mipple_profile_median_seconds\":";
#if BETHUTIL_TEX_BENCH_MIPPLE
    if (mipple_profiles.empty())
    {
        std::cout << "null";
    }
    else
    {
        const auto profile_median = [&](double MippleProfile::*field) {
            std::vector<double> values;
            values.reserve(mipple_profiles.size());
            for (const auto &profile : mipple_profiles)
                values.push_back(profile.*field);
            return median(std::move(values));
        };
        std::cout << "{\"source_extract\":"
                  << profile_median(&MippleProfile::source_extract_seconds)
                  << ",\"surface_build\":"
                  << profile_median(&MippleProfile::surface_build_seconds)
                  << ",\"pipeline_encode\":"
                  << profile_median(&MippleProfile::pipeline_encode_seconds)
                  << ",\"pipeline_base_encode\":"
                  << profile_median(&MippleProfile::pipeline_base_seconds)
                  << ",\"output_append\":"
                  << profile_median(&MippleProfile::output_append_seconds) << '}';
    }
#else
    std::cout << "null";
#endif
    std::cout << ",\"output_bytes\":" << last_output.size() << "}\n";
    return EXIT_SUCCESS;
}
