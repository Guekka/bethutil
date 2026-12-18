#pragma once

#include <btu/bsa/archive.hpp>

#include <cstddef>
#include <cstdint>
#include <string_view>
#include <vector>

// Borrowed inputs are valid for the duration of a call. Rust-owned handles and
// buffers are released with their matching free function. Archive writes
// consume the archive handle. NativePath is UTF-16 on Windows and native bytes
// on Unix; no C++ containers cross this boundary.
namespace btu::bsa::detail::ffi {

enum class ArchiveVersion : std::uint32_t
{
    Tes3      = 0,
    Tes4      = 1,
    Fo3       = 2,
    Tes5      = 3,
    Sse       = 4,
    Fo4       = 5,
    Starfield = 6,
};

enum class ArchiveType : std::uint32_t
{
    Textures = 0,
    Standard = 1,
};

enum class ArchiveError : std::uint32_t
{
    None          = 0,
    UnknownFormat = 1,
    FailedToRead  = 2,
    Unsupported   = 3,
    Panic         = 4,
};

enum class ArchiveTransformError : std::uint32_t
{
    None          = 0,
    FailedToWrite = 1,
    FailedToRead  = 2,
    Callback      = 3,
    Cancelled     = 4,
    Panic         = 5,
};

enum class TransformFileStatus : std::uint8_t
{
    Failed    = 0,
    Unchanged = 1,
    Replaced  = 2,
    Cancelled = 3,
};

struct Buffer
{
    std::uint8_t *data{};
    std::size_t len{};
};

#ifdef _WIN32
using PathUnit = std::uint16_t;
#else
using PathUnit = std::uint8_t;
#endif

struct NativePath
{
    const PathUnit *data{};
    std::size_t len{};
};

struct ByteSlice
{
    const std::uint8_t *data{};
    std::size_t len{};
};

struct BsaArchive;
struct BsaPacker;

struct ArchiveOpenResult
{
    BsaArchive *archive{};
    ArchiveVersion version{};
    ArchiveType archive_type{};
    std::uint64_t file_size{};
    Buffer file_paths{};
    ArchiveError error{};
};

struct FileContentAccess
{
    void *context{};
    auto (*read)(void *, Buffer *) noexcept -> std::uint8_t;
    auto (*replace)(void *, ByteSlice) noexcept -> std::uint8_t;
};

using TransformFileCallback = TransformFileStatus (*)(
    void *, std::uint8_t, ByteSlice, ByteSlice, FileContentAccess) noexcept;

struct ArchiveTransformResult
{
    ArchiveTransformError error{};
    std::uint8_t files_changed{};
    std::uint64_t file_size{};
};

struct AllowedPath
{
    ByteSlice extension{};
    const ByteSlice *directories{};
    std::size_t directories_len{};
    std::uint16_t tes4_type_bits{};
};

using AllowFileCallback = std::uint8_t (*)(void *, NativePath, NativePath) noexcept;

struct PackSettings
{
    NativePath input_dir{};
    ArchiveVersion version{};
    std::uint64_t max_size{};
    std::uint8_t has_texture_version{};
    std::uint8_t compress{};
    const AllowedPath *standard_files{};
    std::size_t standard_files_len{};
    const AllowedPath *texture_files{};
    std::size_t texture_files_len{};
    const AllowedPath *incompressible_files{};
    std::size_t incompressible_files_len{};
    AllowFileCallback allow_file{};
    void *allow_context{};
};

enum class PackNextStatus : std::uint32_t
{
    End     = 0,
    Archive = 1,
    Error   = 2,
};

struct PackNextResult
{
    PackNextStatus status{};
    BsaArchive *archive{};
    ArchiveVersion version{};
    ArchiveType archive_type{};
    std::uint64_t file_size{};
    Buffer file_paths{};
};

struct PackPreviewOutput
{
    Buffer standard_files{};
    Buffer texture_files{};
};

enum class UnpackError : std::uint32_t
{
    None                  = 0,
    FailedToReadArchive   = 1,
    FailedToWriteFile     = 2,
    FailedToRemoveArchive = 3,
    Panic                 = 4,
};

struct UnpackOptions
{
    NativePath archive_path{};
    NativePath extract_to_dir{};
    std::uint8_t has_extract_dir{};
    std::uint8_t remove_archive{};
    std::uint8_t overwrite_existing{};
};

inline auto path(const Path &value) noexcept -> NativePath
{
#ifdef _WIN32
    static_assert(sizeof(wchar_t) == sizeof(PathUnit));
#endif
    const auto &native = value.native();
    return {reinterpret_cast<const PathUnit *>(native.data()), native.size()};
}

inline auto bytes(const std::string_view value) noexcept -> ByteSlice
{
    return {reinterpret_cast<const std::uint8_t *>(value.data()), value.size()};
}

inline auto bytes(const std::u8string_view value) noexcept -> ByteSlice
{
    return {reinterpret_cast<const std::uint8_t *>(value.data()), value.size()};
}

extern "C"
{
    auto bethutil_bsa_archive_open(NativePath path) noexcept -> ArchiveOpenResult;
    auto bethutil_bsa_archive_transform(BsaArchive *archive,
                                        ArchiveVersion target_version,
                                        TransformFileCallback transform_file,
                                        void *context) noexcept -> ArchiveTransformResult;
    auto bethutil_bsa_archive_write_path(BsaArchive *archive,
                                         ArchiveType archive_type,
                                         NativePath path) noexcept -> std::uint8_t;
    void bethutil_bsa_archive_free(BsaArchive *archive) noexcept;
    void bethutil_bsa_buffer_free(Buffer buffer) noexcept;

    auto bethutil_bsa_pack_create(const PackSettings *settings) noexcept -> BsaPacker *;
    auto bethutil_bsa_pack_next(BsaPacker *packer) noexcept -> PackNextResult;
    void bethutil_bsa_pack_free(BsaPacker *packer) noexcept;
    auto bethutil_bsa_pack_preview(const PackSettings *settings,
                                   PackPreviewOutput *output) noexcept -> std::uint8_t;

    auto bethutil_bsa_unpack(const UnpackOptions *options) noexcept -> UnpackError;
}

} // namespace btu::bsa::detail::ffi

namespace btu::bsa::detail {
struct RustArchiveAccess
{
    [[nodiscard]] static auto adopt(ffi::BsaArchive *handle,
                                    ArchiveVersion version,
                                    ArchiveType type,
                                    std::uint64_t file_size,
                                    ffi::Buffer file_paths) noexcept -> std::optional<Archive>;
    [[nodiscard]] static auto paths(ffi::Buffer file_paths) noexcept
        -> std::optional<std::vector<std::string>>;
    [[nodiscard]] static auto transform(Archive &archive,
                                        ArchiveVersion target_version,
                                        ffi::TransformFileCallback transform_file,
                                        void *context) noexcept -> tl::expected<bool, common::Error>;
};
} // namespace btu::bsa::detail
