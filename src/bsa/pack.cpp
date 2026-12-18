#include "btu/bsa/pack.hpp"

#include "rust_ffi.hpp"

#include <algorithm>
#include <filesystem>
#include <string>
#include <utility>

namespace btu::bsa {
namespace {

struct AllowedPaths
{
    std::vector<std::vector<detail::ffi::ByteSlice>> directories;
    std::vector<detail::ffi::AllowedPath> paths;

    explicit AllowedPaths(const std::vector<AllowedPath> &source)
    {
        directories.resize(source.size());
        paths.reserve(source.size());

        for (std::size_t i = 0; i < source.size(); ++i)
        {
            const auto &allowed = source[i];
            auto &dirs          = directories[i];
            dirs.reserve(allowed.directories.size());
            for (const auto &directory : allowed.directories)
                dirs.push_back(detail::ffi::bytes(directory));

            paths.push_back({
                .extension       = detail::ffi::bytes(allowed.extension),
                .directories     = dirs.data(),
                .directories_len = dirs.size(),
                .tes4_type_bits  = allowed.tes4_archive_type
                                       ? static_cast<std::uint16_t>(*allowed.tes4_archive_type)
                                       : std::uint16_t{},
            });
        }
    }
};

[[nodiscard]] auto to_ffi_version(const ArchiveVersion version) noexcept
    -> std::optional<detail::ffi::ArchiveVersion>
{
    switch (version)
    {
        case ArchiveVersion::tes3: return detail::ffi::ArchiveVersion::Tes3;
        case ArchiveVersion::tes4: return detail::ffi::ArchiveVersion::Tes4;
        case ArchiveVersion::fo3: return detail::ffi::ArchiveVersion::Fo3;
        case ArchiveVersion::tes5: return detail::ffi::ArchiveVersion::Tes5;
        case ArchiveVersion::sse: return detail::ffi::ArchiveVersion::Sse;
        case ArchiveVersion::fo4: return detail::ffi::ArchiveVersion::Fo4;
        case ArchiveVersion::starfield: return detail::ffi::ArchiveVersion::Starfield;
    }
    return std::nullopt;
}

[[nodiscard]] auto ffi_path_to_path(const detail::ffi::NativePath path) -> Path
{
#ifdef _WIN32
    const auto *data = reinterpret_cast<const wchar_t *>(path.data);
    return Path(std::wstring(data, path.len));
#else
    const auto *data = reinterpret_cast<const char *>(path.data);
    return Path(std::string(data == nullptr ? "" : data, path.len));
#endif
}

extern "C" auto allow_file_callback(void *context,
                                    const detail::ffi::NativePath root,
                                    const detail::ffi::NativePath file) noexcept -> std::uint8_t
{
    if (context == nullptr)
        return 1;

    try
    {
        const auto &settings = *static_cast<const PackSettings *>(context);
        if (!settings.allow_file_pred || !*settings.allow_file_pred)
            return 1;

        const auto root_path = ffi_path_to_path(root);
        const auto file_path = ffi_path_to_path(file);
        return (*settings.allow_file_pred)(root_path, fs::directory_entry(file_path)) ? 1 : 0;
    }
    catch (...)
    {
        // A C++ exception must not escape through the callback into Rust.
        return 0;
    }
}

struct PackInput
{
    AllowedPaths standard{std::vector<AllowedPath>{}};
    AllowedPaths texture{std::vector<AllowedPath>{}};
    AllowedPaths incompressible{std::vector<AllowedPath>{}};
    detail::ffi::PackSettings settings{};
    bool valid{true};

    PackInput(const PackSettings &source, void *callback_context)
        : standard(source.game_settings.standard_files)
        , texture(source.game_settings.texture_files)
        , incompressible(source.game_settings.incompressible_files)
    {
        const auto version = to_ffi_version(source.game_settings.version);
        if (!version)
        {
            valid = false;
            return;
        }

        settings.input_dir                = detail::ffi::path(source.input_dir);
        settings.version                  = *version;
        settings.max_size                 = source.game_settings.max_size;
        settings.has_texture_version      = source.game_settings.has_texture_version ? 1 : 0;
        settings.compress                 = source.compress == Compression::Yes ? 1 : 0;
        settings.standard_files           = standard.paths.data();
        settings.standard_files_len       = standard.paths.size();
        settings.texture_files            = texture.paths.data();
        settings.texture_files_len        = texture.paths.size();
        settings.incompressible_files     = incompressible.paths.data();
        settings.incompressible_files_len = incompressible.paths.size();
        settings.allow_file    = source.allow_file_pred && *source.allow_file_pred ? allow_file_callback
                                                                                   : nullptr;
        settings.allow_context = callback_context;
    }
};

struct PackerOwner
{
    detail::ffi::BsaPacker *value{};
    ~PackerOwner() { detail::ffi::bethutil_bsa_pack_free(value); }
};

[[nodiscard]] auto from_ffi_version(const detail::ffi::ArchiveVersion version) noexcept
    -> std::optional<ArchiveVersion>
{
    switch (version)
    {
        case detail::ffi::ArchiveVersion::Tes3: return ArchiveVersion::tes3;
        case detail::ffi::ArchiveVersion::Tes4: return ArchiveVersion::tes4;
        case detail::ffi::ArchiveVersion::Fo3: return ArchiveVersion::fo3;
        case detail::ffi::ArchiveVersion::Tes5: return ArchiveVersion::tes5;
        case detail::ffi::ArchiveVersion::Sse: return ArchiveVersion::sse;
        case detail::ffi::ArchiveVersion::Fo4: return ArchiveVersion::fo4;
        case detail::ffi::ArchiveVersion::Starfield: return ArchiveVersion::starfield;
    }
    return std::nullopt;
}

[[nodiscard]] auto from_ffi_type(const detail::ffi::ArchiveType type) noexcept -> std::optional<ArchiveType>
{
    switch (type)
    {
        case detail::ffi::ArchiveType::Textures: return ArchiveType::Textures;
        case detail::ffi::ArchiveType::Standard: return ArchiveType::Standard;
    }
    return std::nullopt;
}

[[nodiscard]] auto path_from_utf8(const std::string &value) -> Path
{
#ifdef _WIN32
    return Path(std::u8string(reinterpret_cast<const char8_t *>(value.data()), value.size()));
#else
    return Path(value);
#endif
}

} // namespace

auto list_pack_preview(const PackSettings &settings) noexcept -> PackPreview
{
    try
    {
        auto input = PackInput(settings, const_cast<PackSettings *>(&settings));
        if (!input.valid)
            return {};
        auto output = detail::ffi::PackPreviewOutput{};
        if (detail::ffi::bethutil_bsa_pack_preview(&input.settings, &output) == 0)
        {
            detail::ffi::bethutil_bsa_buffer_free(output.standard_files);
            detail::ffi::bethutil_bsa_buffer_free(output.texture_files);
            return {};
        }

        auto get_paths = [](const detail::ffi::Buffer buffer) -> std::optional<std::vector<Path>> {
            auto encoded_paths = detail::RustArchiveAccess::paths(buffer);
            if (!encoded_paths)
                return std::nullopt;
            auto paths = std::vector<Path>{};
            paths.reserve(encoded_paths->size());
            for (const auto &path : *encoded_paths)
                paths.emplace_back(path_from_utf8(path));
            return paths;
        };

        auto standard_files = get_paths(output.standard_files);
        auto texture_files  = get_paths(output.texture_files);
        if (!standard_files || !texture_files)
            return {};

        return {
            .standard_files = std::move(*standard_files),
            .texture_files  = std::move(*texture_files),
        };
    }
    catch (...)
    {
        return {};
    }
}

auto pack(PackSettings settings) noexcept -> flux::generator<Archive &&>
{
    auto input = PackInput(settings, &settings);
    if (!input.valid)
        co_return;
    auto owner = PackerOwner{detail::ffi::bethutil_bsa_pack_create(&input.settings)};
    if (owner.value == nullptr)
        co_return;

    while (true)
    {
        const auto next = detail::ffi::bethutil_bsa_pack_next(owner.value);
        if (next.status == detail::ffi::PackNextStatus::End)
        {
            detail::ffi::bethutil_bsa_archive_free(next.archive);
            detail::ffi::bethutil_bsa_buffer_free(next.file_paths);
            co_return;
        }
        if (next.status != detail::ffi::PackNextStatus::Archive || next.archive == nullptr)
        {
            detail::ffi::bethutil_bsa_archive_free(next.archive);
            detail::ffi::bethutil_bsa_buffer_free(next.file_paths);
            co_return;
        }

        const auto version = from_ffi_version(next.version);
        const auto type    = from_ffi_type(next.archive_type);
        if (!version || !type)
        {
            detail::ffi::bethutil_bsa_archive_free(next.archive);
            detail::ffi::bethutil_bsa_buffer_free(next.file_paths);
            co_return;
        }

        auto archive = detail::RustArchiveAccess::adopt(next.archive,
                                                        *version,
                                                        *type,
                                                        next.file_size,
                                                        next.file_paths);
        if (!archive)
            co_return;
        co_yield std::move(*archive);
    }
}

} // namespace btu::bsa
