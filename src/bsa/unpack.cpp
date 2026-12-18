#include "btu/bsa/unpack.hpp"

#include "rust_ffi.hpp"
#include "btu/bsa/error_code.hpp"

namespace btu::bsa {
auto unpack(UnpackSettings settings) noexcept -> tl::expected<void, common::Error>
{
    auto options = detail::ffi::UnpackOptions{
        .archive_path       = detail::ffi::path(settings.file_path),
        .extract_to_dir     = settings.extract_to_dir ? detail::ffi::path(*settings.extract_to_dir)
                                                      : detail::ffi::NativePath{},
        .has_extract_dir    = static_cast<std::uint8_t>(settings.extract_to_dir.has_value()),
        .remove_archive     = static_cast<std::uint8_t>(settings.remove_arch),
        .overwrite_existing = static_cast<std::uint8_t>(settings.overwrite_existing_files),
    };

    switch (detail::ffi::bethutil_bsa_unpack(&options))
    {
        case detail::ffi::UnpackError::None: return {};
        case detail::ffi::UnpackError::FailedToReadArchive:
            return tl::make_unexpected(common::Error(BsaErr::FailedToReadArchive));
        case detail::ffi::UnpackError::FailedToWriteFile:
            return tl::make_unexpected(common::Error(BsaErr::FailedToWriteFile));
        case detail::ffi::UnpackError::FailedToRemoveArchive:
            return tl::make_unexpected(common::Error(BsaErr::FailedToRemoveArchive));
        case detail::ffi::UnpackError::Panic:
            return tl::make_unexpected(common::Error(BsaErr::Unknown));
    }
    return tl::make_unexpected(common::Error(BsaErr::Unknown));
}
} // namespace btu::bsa
