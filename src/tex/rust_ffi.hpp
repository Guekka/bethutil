#pragma once

#include <cstddef>
#include <cstdint>

extern "C"
{
    struct BtuTexSlice
    {
        const std::uint8_t *data;
        std::size_t len;
    };

    struct BtuTexBuffer
    {
        std::uint8_t *data;
        std::size_t len;
    };

    struct BtuTexOptions
    {
        BtuTexSlice game;
        std::uint8_t compress;
        std::uint8_t mipmaps;
        BtuTexSlice resize_kind;
        std::size_t width;
        std::size_t height;
        std::uint8_t ratio;
        std::size_t min_width;
        std::size_t min_height;
        const BtuTexSlice *landscape_textures;
        std::size_t landscape_textures_len;
        BtuTexSlice mode;
    };

    struct BtuTexResult
    {
        BtuTexBuffer status;
        BtuTexBuffer data;
        BtuTexBuffer steps;
        BtuTexBuffer error;
    };

    auto bethutil_tex_process(BtuTexSlice path,
                              BtuTexSlice input,
                              const BtuTexOptions *options,
                              BtuTexResult *result) -> std::uint8_t;
    void bethutil_tex_result_free(BtuTexResult *result);
}
