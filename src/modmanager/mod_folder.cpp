/* Copyright (C) 2020 G'k
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

#include "btu/modmanager/mod_folder.hpp"

#include "../bsa/rust_ffi.hpp"
#include "btu/bsa/archive.hpp"
#include "btu/bsa/error_code.hpp"
#include "btu/common/filesystem.hpp"

#include <flux.hpp>

#include <algorithm>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <ranges>
#include <span>
#include <string_view>
#include <utility>
#include <vector>

namespace btu::modmanager {

ModFolder::ModFolder(Path directory, bsa::Settings bsa_settings, bool ignore_existing_archives)
    : dir_(std::move(directory))
    , bsa_settings_(BTU_MOV(bsa_settings))
    , ignore_existing_archives_(ignore_existing_archives)
    , thread_pool_(common::make_thread_pool())
{
}

auto ModFolder::size() noexcept -> size_t
{
    class SizeIterator final : public ModFolderIterator
    {
    public:
        std::atomic<size_t> size{};

        [[nodiscard]] auto archive_too_large(const Path & /*archive_path*/,
                                             ArchiveTooLargeState /*state*/) noexcept
            -> ArchiveTooLargeAction override
        {
            return Skip;
        }

        void process_file(ModFile /*file*/) noexcept override
        {
            size.fetch_add(1, std::memory_order_relaxed);
        }
    };

    auto iterator = SizeIterator{};
    iterate(iterator);
    return iterator.size.load(std::memory_order_relaxed);
}

void ModFolder::iterate(ModFolderIterator &iterator) noexcept
{
    // creates a ModFolderTransformer based on the user-provided ModFolderIterator
    class ModFolderProcessorReadOnly final : public ModFolderTransformer
    {
    public:
        explicit ModFolderProcessorReadOnly(ModFolderIterator &iterator) noexcept
            : iterator_(iterator)
        {
        }

        [[nodiscard]] auto archive_too_large(const Path &archive_path, ArchiveTooLargeState state) noexcept
            -> ArchiveTooLargeAction override
        {
            return iterator_.get().archive_too_large(archive_path, state);
        }

        [[nodiscard]] auto transform_file(ModFile file) noexcept
            -> std::optional<std::vector<std::byte>> override
        {
            iterator_.get().process_file(std::move(file));
            return std::nullopt;
        }

        [[nodiscard]] auto stop_requested() const noexcept -> bool override
        {
            return iterator_.get().stop_requested();
        }

    private:
        std::reference_wrapper<ModFolderIterator> iterator_;
    } transformer(iterator);

    transform(transformer);
}

/**
 * \brief Guesses the target archive version of the given archive based on the provided settings.
 *
 * \param archive The archive to guess the target version for.
 * \param bsa_settings The settings to be used for guessing the version.
 *
 * \return An optional `bsa::ArchiveVersion` indicating the guessed target version
 *         or `std::nullopt` if the target version could not be determined. This can also happen if the
 *         target version is the same as the current version.
 *
 * \see bsa::Archive
 * \see bsa::Settings
 */
[[nodiscard]] auto guess_target_archive_version(const bsa::Archive &archive,
                                                const bsa::Settings &bsa_settings) noexcept
    -> std::optional<bsa::ArchiveVersion>
{
    const auto target = bsa_settings.version;

    if (target == archive.version())
        return std::nullopt;

    return target;
}

/// Multiple users reported freezing. This should let other threads run.
/// There is probably a better way, but I don't know it
void reduce_cpu_usage() noexcept
{
    std::this_thread::sleep_for(std::chrono::nanoseconds(5));
}

void transform_loose_file(const Path &absolute_path,
                          const Path &dir,
                          ModFolderTransformer &transformer) noexcept
{
    if (transformer.stop_requested())
        return;

    reduce_cpu_usage();

    const auto relative_path = absolute_path.lexically_relative(dir);

    const auto file_data = common::Lazy<tl::expected<std::vector<std::byte>, common::Error>>(
        [&absolute_path] { return common::read_file(absolute_path); });

    if (const auto transformed = transformer.transform_file(ModFile{relative_path, file_data}))
    {
        if (!common::write_file(absolute_path, *transformed))
            transformer.failed_to_write_transformed_file(relative_path, *transformed);
    }
}

[[nodiscard]] auto want_to_skip_archive(const Path &archive_path,
                                        ModFolderTransformer &transformer,
                                        ModFolderIteratorBase::ArchiveTooLargeState state) noexcept -> bool
{
    return transformer.archive_too_large(archive_path, state)
           == ModFolderIteratorBase::ArchiveTooLargeAction::Skip;
}

struct ArchiveTransformContext
{
    ModFolderTransformer &transformer;
    std::atomic_bool &any_file_changed;
};

struct ArchiveBufferOwner
{
    bsa::detail::ffi::Buffer value{};
    ~ArchiveBufferOwner() { bsa::detail::ffi::bethutil_bsa_buffer_free(value); }
};

struct ArchiveNameView
{
    std::string_view value;
    [[nodiscard]] auto name() const noexcept -> std::string_view { return value; }
};

[[nodiscard]] auto as_string_view(const bsa::detail::ffi::ByteSlice bytes) noexcept -> std::string_view
{
    if (bytes.len == 0)
        return {};
    return {reinterpret_cast<const char *>(bytes.data), bytes.len};
}

[[nodiscard]] auto archive_relative_path(const std::uint8_t style,
                                         const bsa::detail::ffi::ByteSlice parent,
                                         const bsa::detail::ffi::ByteSlice name) -> std::optional<Path>
{
    std::u8string path;
    switch (style)
    {
        case 0: path = bsa::virtual_to_local_path(ArchiveNameView{as_string_view(name)}); break;
        case 1:
            path = bsa::virtual_to_local_path(ArchiveNameView{as_string_view(parent)},
                                              ArchiveNameView{as_string_view(name)});
            break;
        case 2: path = std::u8string(reinterpret_cast<const char8_t *>(name.data), name.len); break;
        default: return std::nullopt;
    }
    return Path(path);
}

[[nodiscard]] auto read_archive_file(const bsa::detail::ffi::FileContentAccess access)
    -> tl::expected<std::vector<std::byte>, common::Error>
{
    auto output = bsa::detail::ffi::Buffer{};
    if (access.read(access.context, &output) == 0)
        return tl::make_unexpected(common::Error(bsa::BsaErr::FailedToReadFile));
    auto owner = ArchiveBufferOwner{output};
    auto bytes = std::vector<std::byte>(owner.value.len);
    if (owner.value.len != 0)
    {
        std::ranges::transform(std::span{owner.value.data, owner.value.len},
                               bytes.begin(),
                               [](const std::uint8_t byte) { return std::byte{byte}; });
    }
    return bytes;
}

extern "C" auto transform_archive_entry(void *opaque,
                                        const std::uint8_t style,
                                        const bsa::detail::ffi::ByteSlice parent,
                                        const bsa::detail::ffi::ByteSlice name,
                                        const bsa::detail::ffi::FileContentAccess content) noexcept
    -> bsa::detail::ffi::TransformFileStatus
{
    using Status = bsa::detail::ffi::TransformFileStatus;
    if (opaque == nullptr)
        return Status::Failed;

    try
    {
        auto &context = *static_cast<ArchiveTransformContext *>(opaque);
        if (context.transformer.stop_requested())
            return Status::Cancelled;
        reduce_cpu_usage();

        const auto relative_path = archive_relative_path(style, parent, name);
        if (!relative_path)
            return Status::Failed;

        auto file_data = common::Lazy<tl::expected<std::vector<std::byte>, common::Error>>(
            [content] { return read_archive_file(content); });
        auto transformed = context.transformer.transform_file(ModFile{*relative_path, std::move(file_data)});
        if (!transformed)
            return Status::Unchanged;

        const auto bytes = bsa::detail::ffi::ByteSlice{reinterpret_cast<const std::uint8_t *>(
                                                           transformed->data()),
                                                       transformed->size()};
        if (content.replace(content.context, bytes) == 0)
        {
            context.transformer.failed_to_read_transformed_file(*relative_path, *transformed);
            return Status::Unchanged;
        }

        context.any_file_changed.store(true, std::memory_order_relaxed);
        return Status::Replaced;
    }
    catch (...)
    {
        return Status::Failed;
    }
}

void transform_archive_file(const Path &archive_path,
                            ModFolderTransformer &transformer,
                            const bsa::Settings &bsa_settings) noexcept
{
    if (const auto arch_size = file_size(archive_path); arch_size > bsa_settings.max_size)
    {
        if (want_to_skip_archive(archive_path,
                                 transformer,
                                 ModFolderIteratorBase::ArchiveTooLargeState::BeforeProcessing))
            return;
    }

    auto opt_arch = bsa::Archive::read(archive_path);
    if (!opt_arch)
    {
        transformer.failed_to_read_archive(archive_path);
        return;
    }

    auto archive                = std::move(*opt_arch);
    const auto original_version = archive.version();
    const auto target_version = guess_target_archive_version(archive, bsa_settings).value_or(original_version);
    auto any_file_changed  = std::atomic_bool{};
    auto context           = ArchiveTransformContext{transformer, any_file_changed};
    const auto transformed = bsa::detail::RustArchiveAccess::transform(archive,
                                                                       target_version,
                                                                       transform_archive_entry,
                                                                       &context);
    if (!transformed)
    {
        if (!transformer.stop_requested())
            transformer.failed_to_change_archive_version(archive_path, transformed.error());
        return;
    }

    if (const auto arch_size = archive.file_size(); arch_size > bsa_settings.max_size)
    {
        if (want_to_skip_archive(archive_path,
                                 transformer,
                                 ModFolderIteratorBase::ArchiveTooLargeState::AfterProcessing))
            return;
    }

    if (transformer.stop_requested())
        return;

    const bool version_changed = target_version != original_version;
    if (any_file_changed.load(std::memory_order_relaxed) || version_changed)
    {
        // Change the extension of the archive if needed
        auto path = archive_path;
        if (path.extension() != bsa_settings.extension)
            path.replace_extension(bsa_settings.extension);

        if (!std::move(archive).write(path))
        {
            transformer.failed_to_write_archive(archive_path, path);
            return;
        }

        // Remove the old archive if the new one has a different name
        if (!equivalent(archive_path, path))
            fs::remove(archive_path);
    }
}

void ModFolder::transform(ModFolderTransformer &transformer) noexcept
{
    auto is_arch = [](const Path &file_name) {
        const auto ext = common::to_lower(file_name.extension().u8string());
        return common::contains(bsa::k_archive_extensions, ext);
    };

    auto files = flux::from_range(fs::recursive_directory_iterator(dir_))
                     .filter([](auto &&e) { return e.is_regular_file(); })
                     .map([](auto &&e) { return e.path(); })
                     .to<std::vector>();

    std::vector<std::future<void>> futs;
    for (const auto &file_path : files)
    {
        if (transformer.stop_requested())
            return;

        if (is_arch(file_path) && ignore_existing_archives_)
            continue;

        futs.push_back(thread_pool_.submit_task([this, &file_path, &is_arch, &transformer] {
            if (is_arch(file_path)) [[unlikely]]
                transform_archive_file(file_path, transformer, bsa_settings_);
            else [[likely]]
                transform_loose_file(file_path, dir_, transformer);
        }));
    }
    flux::for_each(futs, [](auto &&fut) { fut.wait(); });
    // TODO: there might be an exception in fut. Should we ignore it?
};
} // namespace btu::modmanager
