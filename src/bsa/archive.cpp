#include "btu/bsa/archive.hpp"

#include "btu/bsa/error_code.hpp"
#include "btu/common/error.hpp"
#include "rust_ffi.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <limits>
#include <optional>
#include <ranges>
#include <string_view>
#include <utility>

namespace btu::bsa {
namespace ffi = detail::ffi;
namespace {

struct BufferOwner
{
    ffi::Buffer value{};
    ~BufferOwner() { ffi::bethutil_bsa_buffer_free(value); }
};

struct NameView
{
    std::string_view value;
    [[nodiscard]] auto name() const noexcept -> std::string_view { return value; }
};

[[nodiscard]] auto from_ffi_version(const ffi::ArchiveVersion version) noexcept
    -> std::optional<ArchiveVersion>
{
    switch (version)
    {
        case ffi::ArchiveVersion::Tes3: return ArchiveVersion::tes3;
        case ffi::ArchiveVersion::Tes4: return ArchiveVersion::tes4;
        case ffi::ArchiveVersion::Fo3: return ArchiveVersion::fo3;
        case ffi::ArchiveVersion::Tes5: return ArchiveVersion::tes5;
        case ffi::ArchiveVersion::Sse: return ArchiveVersion::sse;
        case ffi::ArchiveVersion::Fo4: return ArchiveVersion::fo4;
        case ffi::ArchiveVersion::Starfield: return ArchiveVersion::starfield;
    }
    return std::nullopt;
}

[[nodiscard]] auto to_ffi_version(const ArchiveVersion version) noexcept -> std::optional<ffi::ArchiveVersion>
{
    switch (version)
    {
        case ArchiveVersion::tes3: return ffi::ArchiveVersion::Tes3;
        case ArchiveVersion::tes4: return ffi::ArchiveVersion::Tes4;
        case ArchiveVersion::fo3: return ffi::ArchiveVersion::Fo3;
        case ArchiveVersion::tes5: return ffi::ArchiveVersion::Tes5;
        case ArchiveVersion::sse: return ffi::ArchiveVersion::Sse;
        case ArchiveVersion::fo4: return ffi::ArchiveVersion::Fo4;
        case ArchiveVersion::starfield: return ffi::ArchiveVersion::Starfield;
    }
    return std::nullopt;
}

[[nodiscard]] auto from_ffi_type(const ffi::ArchiveType type) noexcept -> std::optional<ArchiveType>
{
    switch (type)
    {
        case ffi::ArchiveType::Textures: return ArchiveType::Textures;
        case ffi::ArchiveType::Standard: return ArchiveType::Standard;
    }
    return std::nullopt;
}

[[nodiscard]] auto to_ffi_type(const ArchiveType type) noexcept -> ffi::ArchiveType
{
    switch (type)
    {
        case ArchiveType::Textures: return ffi::ArchiveType::Textures;
        case ArchiveType::Standard: return ffi::ArchiveType::Standard;
    }
    return ffi::ArchiveType::Standard;
}

[[nodiscard]] auto archive_read_error(const ffi::ArchiveError error) noexcept -> Error
{
    if (error == ffi::ArchiveError::UnknownFormat)
        return Error(BsaErr::UnknownFormat);
    if (error == ffi::ArchiveError::Unsupported)
        return Error(BsaErr::UnsupportedFormat);
    return Error(BsaErr::FailedToReadArchive);
}

[[nodiscard]] auto as_string_view(const std::span<const std::uint8_t> bytes) noexcept -> std::string_view
{
    if (bytes.empty())
        return {};
    return {reinterpret_cast<const char *>(bytes.data()), bytes.size()};
}

[[nodiscard]] auto decode_archive_paths(const ffi::Buffer buffer) -> std::optional<std::vector<std::string>>
{
    if (buffer.len != 0 && buffer.data == nullptr)
        return std::nullopt;

    const auto bytes    = buffer.len == 0 ? std::span<const std::uint8_t>{}
                                          : std::span<const std::uint8_t>{buffer.data, buffer.len};
    auto offset         = std::size_t{};
    const auto read_u32 = [&]() -> std::optional<std::uint32_t> {
        if (bytes.size() - offset < sizeof(std::uint32_t))
            return std::nullopt;
        const auto value = static_cast<std::uint32_t>(bytes[offset])
                           | (static_cast<std::uint32_t>(bytes[offset + 1]) << 8U)
                           | (static_cast<std::uint32_t>(bytes[offset + 2]) << 16U)
                           | (static_cast<std::uint32_t>(bytes[offset + 3]) << 24U);
        offset += sizeof(std::uint32_t);
        return value;
    };
    const auto read_component = [&]() -> std::optional<std::span<const std::uint8_t>> {
        const auto size = read_u32();
        if (!size || *size > bytes.size() - offset)
            return std::nullopt;
        const auto component = bytes.subspan(offset, *size);
        offset += *size;
        return component;
    };

    auto paths = std::vector<std::string>{};
    while (offset < bytes.size())
    {
        const auto style  = bytes[offset++];
        const auto parent = read_component();
        const auto name   = read_component();
        if (!parent || !name)
            return std::nullopt;

        auto relative_path = [&] {
            switch (style)
            {
                case 0: return virtual_to_local_path(NameView{as_string_view(*name)});
                case 1:
                    return virtual_to_local_path(NameView{as_string_view(*parent)},
                                                 NameView{as_string_view(*name)});
                case 2: return std::u8string(reinterpret_cast<const char8_t *>(name->data()), name->size());
                default: return std::u8string{};
            }
        }();
        if (style > 2 || relative_path.empty())
            return std::nullopt;
        paths.emplace_back(common::as_ascii_string(relative_path));
    }

    std::ranges::sort(paths);
    if (std::ranges::adjacent_find(paths) != paths.end())
        return std::nullopt;
    return paths;
}

[[nodiscard]] auto append_temporary_suffix(Path path) -> Path
{
    auto filename = path.filename().u8string();
    filename += u8".tmp";
    path.replace_filename(filename);
    return path;
}

[[nodiscard]] auto read_archive(const Path &path) noexcept -> tl::expected<Archive, Error>
{
    std::error_code error;
    if (!std::filesystem::exists(path, error) || error)
        return tl::make_unexpected(Error(error));

    const auto opened = ffi::bethutil_bsa_archive_open(ffi::path(path));
    if (opened.archive == nullptr)
    {
        auto paths = BufferOwner{opened.file_paths};
        return tl::make_unexpected(archive_read_error(opened.error));
    }

    const auto version      = from_ffi_version(opened.version);
    const auto archive_type = from_ffi_type(opened.archive_type);
    if (!version || !archive_type)
    {
        ffi::bethutil_bsa_archive_free(opened.archive);
        ffi::bethutil_bsa_buffer_free(opened.file_paths);
        return tl::make_unexpected(Error(BsaErr::FailedToReadArchive));
    }

    auto archive = detail::RustArchiveAccess::adopt(opened.archive,
                                                    *version,
                                                    *archive_type,
                                                    opened.file_size,
                                                    opened.file_paths);
    if (!archive)
        return tl::make_unexpected(Error(BsaErr::FailedToReadArchive));
    return std::move(*archive);
}

} // namespace

namespace detail {

auto RustArchiveAccess::paths(const ffi::Buffer file_paths) noexcept -> std::optional<std::vector<std::string>>
{
    struct BufferRelease
    {
        ffi::Buffer value;
        ~BufferRelease() { ffi::bethutil_bsa_buffer_free(value); }
    } buffer_release{file_paths};

    try
    {
        return decode_archive_paths(file_paths);
    }
    catch (const std::exception &)
    {
        return std::nullopt;
    }
    catch (...)
    {
        return std::nullopt;
    }
}

auto RustArchiveAccess::adopt(ffi::BsaArchive *handle,
                              const ArchiveVersion version,
                              const ArchiveType type,
                              const std::uint64_t file_size,
                              const ffi::Buffer file_paths) noexcept -> std::optional<Archive>
{
    struct ArchiveRelease
    {
        ffi::BsaArchive *value;
        ~ArchiveRelease() { ffi::bethutil_bsa_archive_free(value); }
        [[nodiscard]] auto release() noexcept -> ffi::BsaArchive * { return std::exchange(value, nullptr); }
    } archive_release{handle};

    auto files = paths(file_paths);
    if (!files)
        return std::nullopt;
    const auto max_size = static_cast<std::uint64_t>(std::numeric_limits<std::size_t>::max());
    const auto size     = file_size > max_size ? std::numeric_limits<std::size_t>::max()
                                               : static_cast<std::size_t>(file_size);
    return Archive(archive_release.release(), version, type, size, std::move(*files));
}

auto RustArchiveAccess::transform(Archive &archive,
                                  const ArchiveVersion target_version,
                                  const ffi::TransformFileCallback transform_file,
                                  void *context) noexcept -> tl::expected<bool, common::Error>
{
    const auto version = to_ffi_version(target_version);
    if (!version)
        return tl::make_unexpected(common::Error(BsaErr::FailedToReadFile));

    auto *handle = static_cast<ffi::BsaArchive *>(archive.rust_archive_);
    if (handle == nullptr)
        return tl::make_unexpected(common::Error(BsaErr::FailedToReadFile));

    const auto result = ffi::bethutil_bsa_archive_transform(handle, *version, transform_file, context);
    switch (result.error)
    {
        case ffi::ArchiveTransformError::None:
            archive.version_   = target_version;
            archive.file_size_ = result.file_size > std::numeric_limits<std::size_t>::max()
                                     ? std::numeric_limits<std::size_t>::max()
                                     : static_cast<std::size_t>(result.file_size);
            return result.files_changed != 0;
        case ffi::ArchiveTransformError::FailedToWrite:
            return tl::make_unexpected(common::Error(BsaErr::FailedToWriteFile));
        case ffi::ArchiveTransformError::FailedToRead:
        case ffi::ArchiveTransformError::Callback:
        case ffi::ArchiveTransformError::Panic:
            return tl::make_unexpected(common::Error(BsaErr::FailedToReadFile));
        case ffi::ArchiveTransformError::Cancelled:
            return tl::make_unexpected(common::Error(BsaErr::Unknown));
    }
    return tl::make_unexpected(common::Error(BsaErr::FailedToReadFile));
}

} // namespace detail

Archive::Archive(void *rust_archive,
                 const ArchiveVersion version,
                 const ArchiveType type,
                 const std::size_t file_size,
                 std::vector<std::string> files) noexcept
    : rust_archive_(rust_archive)
    , version_(version)
    , type_(type)
    , file_size_(file_size)
    , files_(std::move(files))
{
}

Archive::Archive(Archive &&other) noexcept
    : rust_archive_(std::exchange(other.rust_archive_, nullptr))
    , version_(other.version_)
    , type_(other.type_)
    , file_size_(other.file_size_)
    , files_(std::move(other.files_))
{
}

auto Archive::operator=(Archive &&other) noexcept -> Archive &
{
    if (this == &other)
        return *this;

    ffi::bethutil_bsa_archive_free(static_cast<ffi::BsaArchive *>(rust_archive_));
    rust_archive_ = std::exchange(other.rust_archive_, nullptr);
    version_      = other.version_;
    type_         = other.type_;
    file_size_    = other.file_size_;
    files_        = std::move(other.files_);
    return *this;
}

Archive::~Archive()
{
    ffi::bethutil_bsa_archive_free(static_cast<ffi::BsaArchive *>(rust_archive_));
}

auto Archive::read(Path path) noexcept -> tl::expected<Archive, common::Error>
{
    return read_archive(path);
}

auto Archive::set_version(const ArchiveVersion version) noexcept -> tl::expected<void, common::Error>
{
    if (version == version_)
        return {};
    auto result = detail::RustArchiveAccess::transform(*this, version, nullptr, nullptr);
    if (!result)
        return tl::make_unexpected(result.error());
    return {};
}

auto Archive::write(const Path &path) && noexcept -> bool
{
    try
    {
        if (!path.parent_path().empty())
            std::filesystem::create_directories(path.parent_path());

        std::error_code error;
        const bool replacing = std::filesystem::exists(path, error);
        if (error)
            return false;
        const auto output_path = append_temporary_suffix(path);

        auto *archive = static_cast<ffi::BsaArchive *>(std::exchange(rust_archive_, nullptr));
        if (archive == nullptr
            || ffi::bethutil_bsa_archive_write_path(archive, to_ffi_type(type_), ffi::path(output_path)) == 0)
        {
            std::filesystem::remove(output_path, error);
            return false;
        }

        std::filesystem::rename(output_path, path, error);
        if (!error)
            return true;

#ifdef _WIN32
        if (replacing)
        {
            error.clear();
            if (!std::filesystem::remove(path, error) || error)
            {
                std::filesystem::remove(output_path, error);
                return false;
            }
            std::filesystem::rename(output_path, path, error);
            return !error;
        }
#else
        static_cast<void>(replacing);
#endif

        std::filesystem::remove(output_path, error);
        return false;
    }
    catch (const std::exception &)
    {
        return false;
    }
}

} // namespace btu::bsa
