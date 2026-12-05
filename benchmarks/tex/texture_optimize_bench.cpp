#include <btu/tex/compression_device.hpp>
#include <btu/tex/dxgi.hpp>
#include <btu/tex/optimize.hpp>
#include <btu/tex/texture.hpp>

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdlib>
#include <filesystem>
#include <iomanip>
#include <iostream>
#include <optional>
#include <utility>
#include <vector>

#ifndef BETHUTIL_TEX_BENCH_MIPPLE
#define BETHUTIL_TEX_BENCH_MIPPLE 0
#endif

namespace {
using namespace btu::tex;

struct Sample
{
    double wall_seconds{};
    double load_seconds{};
    double optimize_seconds{};
    double save_seconds{};
    OptimizationSteps steps{};
    TextureInfo input_info{};
    TextureInfo output_info{};
    bool decompression{};
    bool compression{};
};

auto median(std::vector<double> values) -> double
{
    std::ranges::sort(values);
    const auto middle = values.size() / 2;
    if (values.size() % 2 != 0)
        return values[middle];
    return (values[middle - 1] + values[middle]) / 2.0;
}

auto medians(const std::vector<Sample> &samples, double Sample::*field) -> double
{
    auto values = std::vector<double>{};
    values.reserve(samples.size());
    for (const auto &sample : samples)
        values.push_back(sample.*field);
    return median(std::move(values));
}

void write_samples(const std::vector<Sample> &samples, double Sample::*field)
{
    for (size_t i = 0; i < samples.size(); ++i)
    {
        if (i != 0)
            std::cout << ',';
        std::cout << samples[i].*field;
    }
}

auto run_once(const btu::Path &input,
              const btu::Path &output,
              CompressionDevice &device,
              const Settings &settings) -> tl::expected<Sample, Error>
{
    auto sample = Sample{};
    const auto wall_start = std::chrono::steady_clock::now();

    auto started = std::chrono::steady_clock::now();
    auto texture = load(input);
    sample.load_seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
    if (!texture)
        return tl::make_unexpected(texture.error());
    sample.input_info = texture->info();
    sample.decompression = format_is_compressed(sample.input_info.format);

    started = std::chrono::steady_clock::now();
    sample.steps = compute_optimization_steps(*texture, settings);
    auto optimized = optimize(std::move(*texture), sample.steps, device);
    sample.optimize_seconds =
        std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
    if (!optimized)
        return tl::make_unexpected(optimized.error());
    sample.output_info = optimized->info();
    // optimize() decompresses BCn input before any requested processing, so it must
    // convert a compressed target back from the intermediate uncompressed surface.
    sample.compression = format_is_compressed(sample.steps.best_format)
                         && (sample.steps.convert || sample.decompression);

    started = std::chrono::steady_clock::now();
    if (auto saved = save(*optimized, output); !saved)
        return tl::make_unexpected(saved.error());
    sample.save_seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
    sample.wall_seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - wall_start).count();
    return sample;
}
} // namespace

auto main(int argc, char **argv) -> int
{
    if (argc != 5 && argc != 7)
    {
        std::cerr << "usage: texture_optimize_bench <input.dds> <output.dds> <runs> <warmups> [resize_width resize_height]\n";
        return EXIT_FAILURE;
    }

    const auto input = btu::Path(argv[1]);
    const auto output = btu::Path(argv[2]);
    const auto runs = static_cast<size_t>(std::strtoull(argv[3], nullptr, 10));
    const auto warmups = static_cast<size_t>(std::strtoull(argv[4], nullptr, 10));
    const auto resize_width = argc == 7 ? static_cast<size_t>(std::strtoull(argv[5], nullptr, 10)) : 0;
    const auto resize_height = argc == 7 ? static_cast<size_t>(std::strtoull(argv[6], nullptr, 10)) : 0;
    if (runs == 0)
    {
        std::cerr << "runs must be greater than zero\n";
        return EXIT_FAILURE;
    }

    const auto &settings = Settings::get(btu::Game::SSE);
    auto benchmark_settings = settings;
    if (argc == 7)
    {
        if (resize_width == 0 || resize_height == 0)
        {
            std::cerr << "resize dimensions must be greater than zero\n";
            return EXIT_FAILURE;
        }
        benchmark_settings.resize = Dimension{.w = resize_width, .h = resize_height};
    }
    auto device = CompressionDevice{CompressionMode::CpuOnly};
    auto samples = std::vector<Sample>{};
    samples.reserve(runs);
    auto last_sample = std::optional<Sample>{};

    for (size_t i = 0; i < warmups + runs; ++i)
    {
        auto sample = run_once(input, output, device, benchmark_settings);
        if (!sample)
        {
            std::cerr << sample.error() << '\n';
            return EXIT_FAILURE;
        }
        if (i >= warmups)
            samples.push_back(*sample);
        last_sample = std::move(*sample);
    }

    const auto output_bytes = std::filesystem::file_size(output);
    std::cout << std::setprecision(9)
              << "{\"backend\":\"" << (BETHUTIL_TEX_BENCH_MIPPLE ? "mipple" : "rust-fast")
              << "\",\"pipeline\":\"optimize-sse\",\"runs\":" << runs
              << ",\"warmups\":" << warmups << ",\"median_wall_seconds\":"
              << medians(samples, &Sample::wall_seconds) << ",\"median_phase_seconds\":{\"load\":"
              << medians(samples, &Sample::load_seconds) << ",\"compute_steps_and_optimize\":"
              << medians(samples, &Sample::optimize_seconds) << ",\"save\":"
              << medians(samples, &Sample::save_seconds) << "},\"input\":{\"width\":"
              << last_sample->input_info.width << ",\"height\":" << last_sample->input_info.height
              << ",\"mip_levels\":" << last_sample->input_info.mip_levels
              << ",\"format\":" << static_cast<std::int32_t>(last_sample->input_info.format)
              << "},\"output\":{\"width\":" << last_sample->output_info.width
              << ",\"height\":" << last_sample->output_info.height
              << ",\"mip_levels\":" << last_sample->output_info.mip_levels
              << ",\"format\":" << static_cast<std::int32_t>(last_sample->output_info.format)
              << "},\"effective_operations\":{\"decompression\":"
              << (last_sample->decompression ? "true" : "false") << ",\"resize\":"
              << (last_sample->steps.resize ? "true" : "false") << ",\"mipmaps\":"
              << (last_sample->steps.mipmaps ? "true" : "false") << ",\"compression\":"
              << (last_sample->compression ? "true" : "false") << "},\"wall_samples_seconds\":[";
    write_samples(samples, &Sample::wall_seconds);
    std::cout << "],\"phase_samples_seconds\":{\"load\":[";
    write_samples(samples, &Sample::load_seconds);
    std::cout << "],\"compute_steps_and_optimize\":[";
    write_samples(samples, &Sample::optimize_seconds);
    std::cout << "],\"save\":[";
    write_samples(samples, &Sample::save_seconds);
    const auto &steps = last_sample->steps;
    std::cout << "]},\"optimization_steps\":{\"resize\":";
    if (steps.resize)
        std::cout << "{\"width\":" << steps.resize->w << ",\"height\":" << steps.resize->h << '}';
    else
        std::cout << "null";
    std::cout << ",\"add_transparent_alpha\":" << (steps.add_transparent_alpha ? "true" : "false")
              << ",\"mipmaps\":" << (steps.mipmaps ? "true" : "false")
              << ",\"best_format\":" << static_cast<std::int32_t>(steps.best_format)
              << ",\"convert\":" << (steps.convert ? "true" : "false")
              << "},\"output_bytes\":" << output_bytes << "}\n";
    return EXIT_SUCCESS;
}
