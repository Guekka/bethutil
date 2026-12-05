#include "basisu_transcoder_internal.h"

#include <omp.h>
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <iterator>
#include <string>
#include <vector>

int main(int argc, char **argv)
{
    if (argc != 8)
    {
        std::cerr << "usage: bc7f_sweep <rgba> <width> <height> <threads> <level:0-2> <output> <samples>\n";
        return 2;
    }
    const std::string input_path = argv[1];
    const uint32_t width = static_cast<uint32_t>(std::stoul(argv[2]));
    const uint32_t height = static_cast<uint32_t>(std::stoul(argv[3]));
    const int threads = std::stoi(argv[4]);
    const int level = std::stoi(argv[5]);
    const std::string output_path = argv[6];
    const int samples = std::stoi(argv[7]);
    if (width % 4 || height % 4 || threads < 1 || level < 0 || level > 2 || samples < 1)
    {
        std::cerr << "invalid dimensions, thread count, level, or sample count\n";
        return 2;
    }

    std::ifstream input(input_path, std::ios::binary);
    std::vector<uint8_t> rgba((std::istreambuf_iterator<char>(input)), {});
    if (rgba.size() != static_cast<size_t>(width) * height * 4)
    {
        std::cerr << "input byte length does not match dimensions\n";
        return 2;
    }

    basist::bc7f::init();
    omp_set_dynamic(0);
    const uint32_t flags[] = {
        basist::bc7f::cPackBC7FlagDefault,
        basist::bc7f::cPackBC7FlagDefaultPartiallyAnalytical,
        basist::bc7f::cPackBC7FlagDefaultNonAnalytical,
    };
    const size_t blocks_w = width / 4;
    const size_t blocks_h = height / 4;
    const size_t block_count = blocks_w * blocks_h;
    std::vector<double> elapsed_ms;
    std::vector<uint8_t> last_output(block_count * 16);
    elapsed_ms.reserve(samples);

    for (int sample = 0; sample < samples + 1; ++sample)
    {
        const auto started = std::chrono::steady_clock::now();
        std::vector<uint8_t> output(block_count * 16);
#pragma omp parallel for num_threads(threads) schedule(static)
        for (long long block_id = 0; block_id < static_cast<long long>(block_count); ++block_id)
        {
            const size_t bx = static_cast<size_t>(block_id) % blocks_w;
            const size_t by = static_cast<size_t>(block_id) / blocks_w;
            basist::color_rgba block[16];
            for (size_t y = 0; y < 4; ++y)
            {
                for (size_t x = 0; x < 4; ++x)
                {
                    const size_t src = ((by * 4 + y) * width + bx * 4 + x) * 4;
                    auto &dst = block[y * 4 + x];
                    dst.r = rgba[src + 0];
                    dst.g = rgba[src + 1];
                    dst.b = rgba[src + 2];
                    dst.a = rgba[src + 3];
                }
            }
            basist::bc7f::fast_pack_bc7_auto_rgba(output.data() + static_cast<size_t>(block_id) * 16, block, flags[level]);
        }
        const auto ended = std::chrono::steady_clock::now();
        if (sample > 0)
        {
            elapsed_ms.push_back(std::chrono::duration<double, std::milli>(ended - started).count());
            last_output = std::move(output);
        }
    }

    std::sort(elapsed_ms.begin(), elapsed_ms.end());
    std::ofstream output(output_path, std::ios::binary);
    output.write(reinterpret_cast<const char *>(last_output.data()), static_cast<std::streamsize>(last_output.size()));
    if (!output)
    {
        std::cerr << "could not write output blocks\n";
        return 1;
    }
    std::cout << std::setprecision(7)
              << "{\"basis_version\":\"" << BASISD_VERSION_STRING
              << "\",\"encoder\":\"bc7f\",\"level\":" << level
              << ",\"threads\":" << threads << ",\"samples_ms\":[";
    for (size_t i = 0; i < elapsed_ms.size(); ++i)
    {
        if (i != 0)
            std::cout << ',';
        std::cout << elapsed_ms[i];
    }
    std::cout << "],\"median_ms\":" << elapsed_ms[elapsed_ms.size() / 2] << "}\n";
}
