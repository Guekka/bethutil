#pragma once

#include "btu/common/error.hpp"
#include "btu/common/path.hpp"

#include <nlohmann/json.hpp>
#include <tl/expected.hpp>

#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <vector>

namespace btu::bsa {
namespace detail {
struct RustArchiveAccess;
}

enum class Compression : std::uint8_t
{
    Yes,
    No,
};

template<class... Keys>
    requires requires(Keys... keys) { (std::string(keys.name()), ...); }
[[nodiscard]] auto virtual_to_local_path(const Keys &...a_keys) noexcept -> std::u8string
{
    std::u8string local;
    ((local += common::as_utf8(a_keys.name()), local += u8'/'), ...);
    local.pop_back();

    for (auto &c : local)
    {
        if (c == '\\' || c == '/')
        {
            c = Path::preferred_separator;
        }
    }
    common::make_valid(local, '_');
    return local;
}

enum class ArchiveType : std::uint8_t
{
    Textures,
    Standard,
};

enum class ArchiveVersion : std::uint32_t
{
    tes3,
    tes4,
    fo3,
    tes5,
    sse,
    fo4,
    starfield,
};

NLOHMANN_JSON_SERIALIZE_ENUM(ArchiveType,
                             {{ArchiveType::Textures, "textures"}, {ArchiveType::Standard, "standard"}})

NLOHMANN_JSON_SERIALIZE_ENUM(ArchiveVersion,
                             {
                                 {ArchiveVersion::tes3, "tes3"},
                                 {ArchiveVersion::tes4, "tes4"},
                                 {ArchiveVersion::fo3, "fo3"},
                                 {ArchiveVersion::tes5, "tes5"},
                                 {ArchiveVersion::sse, "sse"},
                                 {ArchiveVersion::fo4, "fo4"},
                                 {ArchiveVersion::starfield, "starfield"},
                             })

enum class TES4ArchiveType : std::uint16_t
{
    none = 0,
    meshes = 1u << 0u,
    textures = 1u << 1u,
    menus = 1u << 2u,
    sounds = 1u << 3u,
    voices = 1u << 4u,
    shaders = 1u << 5u,
    trees = 1u << 6u,
    fonts = 1u << 7u,
    misc = 1u << 8u,
};

class Archive final
{
public:
    Archive(const Archive &) = delete;
    auto operator=(const Archive &) -> Archive & = delete;
    Archive(Archive &&other) noexcept;
    auto operator=(Archive &&other) noexcept -> Archive &;
    ~Archive();

    [[nodiscard]] static auto read(Path path) noexcept -> tl::expected<Archive, common::Error>;
    [[nodiscard]] auto write(const Path &path) && noexcept -> bool;
    [[nodiscard]] auto set_version(ArchiveVersion version) noexcept -> tl::expected<void, common::Error>;
    [[nodiscard]] auto version() const noexcept -> ArchiveVersion { return version_; }
    [[nodiscard]] auto type() const noexcept -> ArchiveType { return type_; }
    [[nodiscard]] auto file_size() const noexcept -> std::size_t { return file_size_; }
    [[nodiscard]] auto files() const noexcept -> std::span<const std::string> { return files_; }

private:
    friend struct detail::RustArchiveAccess;
    Archive(void *rust_archive,
            ArchiveVersion version,
            ArchiveType type,
            std::size_t file_size,
            std::vector<std::string> files) noexcept;

    void *rust_archive_{};
    ArchiveVersion version_{};
    ArchiveType type_{};
    std::size_t file_size_{};
    std::vector<std::string> files_;
};

} // namespace btu::bsa
