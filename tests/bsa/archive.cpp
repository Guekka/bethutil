#include "./utils.hpp"

#include <btu/bsa/error_code.hpp>
#include <btu/bsa/unpack.hpp>
#include <btu/common/filesystem.hpp>

TEST_CASE("Load and save to same location works", "[src]")
{
    const Path dir = "bsa_load_save";
    btu::fs::remove_all(dir / "out");
    btu::fs::copy(dir / "in", dir / "out");

    const auto path = dir / "out" / "arch.bsa";

    auto arch = btu::bsa::Archive::read(path);
    REQUIRE(arch.has_value());

    const bool success = std::move(*arch).write(path);
    REQUIRE(success);
    REQUIRE(btu::common::compare_directories(dir / "in", dir / "out"));
}

TEST_CASE("set archive version", "[src]")
{
    auto archive = btu::bsa::Archive::read("bsa_unpack/in/sse.bsa");
    REQUIRE(archive);
    const auto original_size = archive->file_size();

    REQUIRE(archive->set_version(btu::bsa::ArchiveVersion::tes4));
    CHECK(archive->version() == btu::bsa::ArchiveVersion::tes4);
    CHECK(archive->file_size() == original_size);
    CHECK_FALSE(archive->files().empty());
}

TEST_CASE("Unknown and malformed archives fail with established error codes", "[src]")
{
    using namespace btu::bsa;

    const auto temp = TempPath(btu::fs::temp_directory_path());
    btu::fs::create_directories(temp.path());
    const auto unknown_path = temp.path() / "unknown.bsa";
    create_file(unknown_path, "not an archive");
    const auto unknown = Archive::read(unknown_path);
    REQUIRE_FALSE(unknown);
    CHECK(unknown.error() == BsaErr::UnknownFormat);

    const auto malformed_path = temp.path() / "malformed.bsa";
    create_file(malformed_path, std::string{"BSA\0", 4});
    const auto malformed = Archive::read(malformed_path);
    REQUIRE_FALSE(malformed);
    CHECK(malformed.error() == BsaErr::FailedToReadArchive);

    auto xmem_header             = std::vector<std::byte>(36);
    xmem_header[0]               = std::byte{static_cast<unsigned char>('B')};
    xmem_header[1]               = std::byte{static_cast<unsigned char>('S')};
    xmem_header[2]               = std::byte{static_cast<unsigned char>('A')};
    const auto set_little_endian = [&xmem_header](const std::size_t offset, const std::uint32_t value) {
        for (std::size_t index = 0; index < sizeof(value); ++index)
            xmem_header[offset + index] = std::byte{static_cast<unsigned char>(value >> (index * 8))};
    };
    set_little_endian(4, 104);
    set_little_endian(8, 36);
    set_little_endian(12, 1U << 9U);
    const auto unsupported_path = temp.path() / "xmem.bsa";
    require_expected(btu::common::write_file(unsupported_path, xmem_header));
    const auto unsupported = Archive::read(unsupported_path);
    REQUIRE_FALSE(unsupported);
    CHECK(unsupported.error() == BsaErr::UnsupportedFormat);
}

TEST_CASE("BSA facade preserves Unicode paths", "[src]")
{
    using namespace btu::bsa;

    const auto temp       = TempPath(btu::fs::temp_directory_path());
    const auto input      = temp.path() / u8"源目录";
    const auto input_file = input / u8"textures" / u8"雪.png";
    const auto expected   = std::string{"archive payload"};
    btu::fs::create_directories(input_file.parent_path());
    create_file(input_file, expected);

    const auto settings = PackSettings{
        .input_dir     = input,
        .game_settings = Settings::get(btu::Game::SLE),
        .compress      = Compression::No,
    };
    const auto archive_path = temp.path() / u8"资源.bsa";
    auto written            = size_t{};
    pack(settings).for_each([&](Archive &&archive) {
        REQUIRE(std::move(archive).write(archive_path));
        ++written;
    });
    REQUIRE(written == 1);

    auto archive = Archive::read(archive_path);
    REQUIRE(archive);
    REQUIRE(archive->files().size() == 1);

    auto expected_key = std::u8string(u8"textures/雪.png");
    std::ranges::replace(expected_key, u8'/', static_cast<char8_t>(Path::preferred_separator));
    const auto expected_name = btu::common::as_ascii_string(expected_key);
    CHECK(archive->files().front() == expected_name);

    const auto output_dir = temp.path() / u8"结果";
    REQUIRE(unpack({.file_path = archive_path, .extract_to_dir = output_dir}));
    const auto output_file = output_dir / u8"textures" / u8"雪.png";
    const auto extracted   = require_expected(btu::common::read_file(output_file));
    CHECK(std::string(reinterpret_cast<const char *>(extracted.data()), extracted.size()) == expected);
}
