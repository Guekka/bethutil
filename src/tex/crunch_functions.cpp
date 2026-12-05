#include <btu/tex/crunch_functions.hpp>
#include <btu/tex/formats.hpp>
#include <crunch/crnlib.h>

#include "rust_ffi.hpp"

#include <algorithm>

namespace btu::tex {
using crnlib::dxt_image;
using crnlib::pixel_format;

static auto crunch_policy(const CrunchTexture &file) -> tl::expected<detail::RustCrunchPolicy, Error>
{
    auto policy = detail::RustCrunchPolicy{};
    if (const auto status = btu_tex_crunch_policy(static_cast<std::uint8_t>(file.get_texture_type()), &policy);
        status != 0)
        return tl::make_unexpected(detail::rust_error(status));
    return policy;
}

static void set_gamma_correction(mipmapped_texture::resample_params &params,
                                 const detail::RustCrunchPolicy &policy)
{
    params.m_gamma = policy.gamma;
    params.m_srgb = policy.srgb != 0;
}

auto resize(CrunchTexture &&file, const Dimension dim) -> ResultCrunch
{
    const auto policy = crunch_policy(file);
    if (!policy)
        return tl::make_unexpected(policy.error());

    // Resizes the input texture. If compressed, automatically decompresses it. Removes mipmaps.
    mipmapped_texture::resample_params res_params;
    res_params.m_filter_scale  = 1.0F;
    res_params.m_multithreaded = true;

    set_gamma_correction(res_params, *policy);

    const auto success = file.get().resize(static_cast<crnlib::uint>(dim.w),
                                           static_cast<crnlib::uint>(dim.h),
                                           res_params);
    if (!success)
    {
        // No error information is propagated from Crunch.
        return tl::make_unexpected(error_from_hresult(E_UNEXPECTED));
    }

    return std::move(file);
}

auto generate_mipmaps(CrunchTexture &&file) -> ResultCrunch
{
    const auto policy = crunch_policy(file);
    if (!policy)
        return tl::make_unexpected(policy.error());

    mipmapped_texture::generate_mipmap_params gen_params;
    gen_params.m_multithreaded = true;
    gen_params.m_max_mips      = cCRNMaxLevels;
    gen_params.m_min_mip_size  = 1;

    set_gamma_correction(gen_params, *policy);

    if (const auto success = file.get().generate_mipmaps(gen_params, true); !success)
    {
        // No error information is propagated from Crunch.
        return tl::make_unexpected(error_from_hresult(E_UNEXPECTED));
    }

    return std::move(file);
}

auto convert(CrunchTexture &&file, const DXGI_FORMAT format) -> ResultCrunch
{
    const auto policy = crunch_policy(file);
    if (!policy)
        return tl::make_unexpected(policy.error());

    pixel_format crunch_format{};
    switch (format)
    {
        case DXGI_FORMAT_BC1_UNORM: crunch_format = pixel_format::PIXEL_FMT_DXT1; break;
        case DXGI_FORMAT_BC3_UNORM: crunch_format = pixel_format::PIXEL_FMT_DXT5; break;
        case DXGI_FORMAT_B8G8R8X8_UNORM: crunch_format = pixel_format::PIXEL_FMT_R8G8B8; break;
        case DXGI_FORMAT_B8G8R8A8_UNORM:
        case DXGI_FORMAT_R8G8B8A8_UNORM: crunch_format = pixel_format::PIXEL_FMT_A8R8G8B8; break;
        default: return tl::make_unexpected(Error(TextureErr::BadInput));
    }

    // Rust selects quality policy; this adapter only applies those values to crnlib.
    dxt_image::pack_params pack_params;
    pack_params.m_num_helper_threads = static_cast<crnlib::uint>(policy->helper_threads);
    pack_params.m_endpoint_caching = policy->endpoint_caching != 0;
    pack_params.m_perceptual = policy->perceptual != 0;

    const auto success = file.get().convert(crunch_format, pack_params);
    if (!success)
    {
        // No error information is propagated from Crunch.
        return tl::make_unexpected(error_from_hresult(E_UNEXPECTED));
    }

    return std::move(file);
}
} // namespace btu::tex
