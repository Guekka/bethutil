#include <btu/tex/compression_device.hpp>
#include <btu/tex/dxtex.hpp>
#include <btu/tex/optimize.hpp>
#include <btu/tex/texture.hpp>

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdlib>
#include <filesystem>
#include <iomanip>
#include <iostream>
#include <string_view>
#include <utility>
#include <vector>

#if !defined(_WIN32)
#error "This benchmark must be built for Windows to exercise historical DirectXTex GPU compression."
#endif

namespace {
using namespace btu::tex;

struct ImageInfo
{
    std::size_t width{};
    std::size_t height{};
    std::size_t mip_levels{};
    DXGI_FORMAT format{};
};

struct Sample
{
    double wall_seconds{};
    double load_seconds{};
    double optimize_seconds{};
    double save_seconds{};
    OptimizationSteps steps{};
    ImageInfo input_info{};
    ImageInfo output_info{};
    bool decompression{};
    bool compression{};
};

auto image_info(const ScratchImage &image) -> ImageInfo
{
    const auto &metadata = image.GetMetadata();
    return ImageInfo{
        .width = metadata.width,
        .height = metadata.height,
        .mip_levels = metadata.mipLevels,
        .format = metadata.format,
    };
}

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
    for (std::size_t i = 0; i < samples.size(); ++i)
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
    sample.input_info = image_info(texture->get());
    sample.decompression = DirectX::IsCompressed(sample.input_info.format);

    started = std::chrono::steady_clock::now();
    sample.steps = compute_optimization_steps(*texture, settings);
    auto optimized = optimize(std::move(*texture), sample.steps, device);
    sample.optimize_seconds =
        std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
    if (!optimized)
        return tl::make_unexpected(optimized.error());
    sample.output_info = image_info(optimized->get());
    sample.compression = DirectX::IsCompressed(sample.steps.best_format)
                         && (sample.steps.convert || sample.decompression);

    started = std::chrono::steady_clock::now();
    if (auto saved = save(*optimized, output); !saved)
        return tl::make_unexpected(saved.error());
    sample.save_seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
    sample.wall_seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - wall_start).count();
    return sample;
}

void write_image_info(const ImageInfo &info)
{
    std::cout << "{\"width\":" << info.width << ",\"height\":" << info.height
              << ",\"mip_levels\":" << info.mip_levels
              << ",\"format\":" << static_cast<std::int32_t>(info.format) << '}';
}

void write_json_string(std::u8string_view value)
{
    std::cout << '"';
    for (const char8_t character : value)
    {
        const auto byte = static_cast<unsigned char>(character);
        switch (byte)
        {
            case '"': std::cout << "\\\""; break;
            case '\\': std::cout << "\\\\"; break;
            case '\b': std::cout << "\\b"; break;
            case '\f': std::cout << "\\f"; break;
            case '\n': std::cout << "\\n"; break;
            case '\r': std::cout << "\\r"; break;
            case '\t': std::cout << "\\t"; break;
            default:
                if (byte < 0x20)
                    std::cout << "\\u00" << std::hex << std::setw(2) << std::setfill('0')
                              << static_cast<unsigned>(byte) << std::dec << std::setfill(' ');
                else
                    std::cout << static_cast<char>(byte);
        }
    }
    std::cout << '"';
}
} // namespace

auto main(int argc, char **argv) -> int
{
    if (argc != 7)
    {
        std::cerr << "usage: historical_optimize_bench <input.dds> <output.dds> <runs> <warmups> <resize_width> <resize_height>\n";
        return EXIT_FAILURE;
    }

    const auto input = btu::Path(argv[1]);
    const auto output = btu::Path(argv[2]);
    const auto runs = static_cast<std::size_t>(std::strtoull(argv[3], nullptr, 10));
    const auto warmups = static_cast<std::size_t>(std::strtoull(argv[4], nullptr, 10));
    const auto resize_width = static_cast<std::size_t>(std::strtoull(argv[5], nullptr, 10));
    const auto resize_height = static_cast<std::size_t>(std::strtoull(argv[6], nullptr, 10));
    if (runs == 0 || resize_width == 0 || resize_height == 0)
    {
        std::cerr << "runs and resize dimensions must be greater than zero\n";
        return EXIT_FAILURE;
    }

    const auto &settings = Settings::get(btu::Game::SSE);
    auto benchmark_settings = settings;
    benchmark_settings.resize = Dimension{.w = resize_width, .h = resize_height};

    const auto device_init_start = std::chrono::steady_clock::now();
    // Keep the historical default device policy, but refuse to benchmark if
    // Direct3D did not expose an adapter: the CPU fallback is out of scope.
    auto device = CompressionDevice{CompressionMode::Automatic};
    const auto device_init_seconds =
        std::chrono::duration<double>(std::chrono::steady_clock::now() - device_init_start).count();
    if (device.list_adapters().empty())
    {
        std::cerr << "no Direct3D adapter found; refusing to run the CPU fallback\n";
        return EXIT_FAILURE;
    }
    auto samples = std::vector<Sample>{};
    samples.reserve(runs);
    auto last_sample = Sample{};

    for (std::size_t i = 0; i < warmups + runs; ++i)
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
    const auto &steps = last_sample.steps;
    std::cout << std::setprecision(9)
              << "{\"backend\":\"historical-cpp\",\"pipeline\":\"optimize-sse\",\"runs\":" << runs
              << ",\"warmups\":" << warmups << ",\"compression_device\":\"automatic\",\"adapter_count\":"
              << device.list_adapters().size() << ",\"compression_backend\":\"DirectXTex D3D11 GPU\",\"adapter_names\":[";
    for (std::size_t i = 0; i < device.list_adapters().size(); ++i)
    {
        if (i != 0)
            std::cout << ',';
        write_json_string(device.list_adapters()[i].name);
    }
    std::cout << "],\"device_init_seconds\":" << device_init_seconds << ",\"median_wall_seconds\":"
              << medians(samples, &Sample::wall_seconds) << ",\"median_phase_seconds\":{\"load\":"
              << medians(samples, &Sample::load_seconds) << ",\"compute_steps_and_optimize\":"
              << medians(samples, &Sample::optimize_seconds) << ",\"save\":"
              << medians(samples, &Sample::save_seconds) << "},\"input\":";
    write_image_info(last_sample.input_info);
    std::cout << ",\"output\":";
    write_image_info(last_sample.output_info);
    std::cout << ",\"effective_operations\":{\"decompression\":"
              << (last_sample.decompression ? "true" : "false") << ",\"resize\":"
              << (steps.resize ? "true" : "false") << ",\"mipmaps\":"
              << (steps.mipmaps ? "true" : "false") << ",\"compression\":"
              << (last_sample.compression ? "true" : "false") << "},\"wall_samples_seconds\":[";
    write_samples(samples, &Sample::wall_seconds);
    std::cout << "],\"phase_samples_seconds\":{\"load\":[";
    write_samples(samples, &Sample::load_seconds);
    std::cout << "],\"compute_steps_and_optimize\":[";
    write_samples(samples, &Sample::optimize_seconds);
    std::cout << "],\"save\":[";
    write_samples(samples, &Sample::save_seconds);
    std::cout << "]},\"optimization_steps\":{\"resize\":";
    if (steps.resize)
        std::cout << "{\"width\":" << steps.resize->w << ",\"height\":" << steps.resize->h << '}';
    else
        std::cout << "null";
    std::cout << ",\"add_transparent_alpha\":" << (steps.add_transparent_alpha ? "true" : "false")
              << ",\"mipmaps\":" << (steps.mipmaps ? "true" : "false")
              << ",\"best_format\":" << static_cast<std::int32_t>(steps.best_format)
              << ",\"convert\":" << (steps.convert ? "true" : "false") << "},\"output_bytes\":"
              << output_bytes << "}\n";
    return EXIT_SUCCESS;
}
