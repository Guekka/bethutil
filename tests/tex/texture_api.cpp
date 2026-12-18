#include "./utils.hpp"

#include <btu/tex/optimize.hpp>

#include <array>

using btu::Game;
using btu::tex::ProcessMode;
using btu::tex::ProcessStatus;
using btu::tex::ResizeRatio;
using btu::tex::Settings;
using btu::tex::process_texture;

namespace {
auto test_settings() -> Settings
{
    auto settings = Settings::get(Game::SSE);
    settings.compress = false;
    settings.mipmaps  = false;
    settings.resize   = std::monostate{};
    return settings;
}

auto test_texture_data() -> std::vector<std::byte>
{
    return require_expected(btu::common::read_file("convert_bc1/in/01.dds"));
}
} // namespace

TEST_CASE("Rust texture API maps game settings and rejects invalid input", "[src]")
{
    constexpr auto games = std::array{
        Game::TES3,
        Game::TES4,
        Game::FNV,
        Game::SLE,
        Game::SSE,
        Game::FO4,
        Game::Starfield,
        Game::Custom,
    };

    for (const auto game : games)
    {
        const auto settings = Settings::get(game);
        CHECK(settings.game == game);
        CHECK(settings.compress
              == (game == Game::SSE || game == Game::FO4 || game == Game::Starfield));
        CHECK(settings.mipmaps);
        CHECK(std::holds_alternative<std::monostate>(settings.resize));
        CHECK(settings.landscape_textures.empty());

        const auto restored = nlohmann::json(settings).get<Settings>();
        CHECK(restored.game == settings.game);
        CHECK(restored.compress == settings.compress);

        const auto result =
            process_texture("textures/test.dds", {}, settings, ProcessMode::Normal);
        CHECK_FALSE(result);
    }

    const auto invalid_game = Settings::get(static_cast<Game>(255));
    CHECK_FALSE(process_texture("textures/test.dds", {}, invalid_game, ProcessMode::Normal));

    const auto invalid_mode = test_settings();
    CHECK_FALSE(process_texture("textures/test.dds",
                               {},
                               invalid_mode,
                               static_cast<ProcessMode>(255)));
}

TEST_CASE("Rust texture API handles no-work, dry-run, resize, and forced processing", "[src]")
{
    const auto data = test_texture_data();
    auto settings   = test_settings();

    const auto no_work = process_texture("textures/test.dds", data, settings, ProcessMode::Normal);
    REQUIRE(no_work);
    CHECK(no_work->status == ProcessStatus::NoWork);
    CHECK(no_work->data.empty());
    CHECK(no_work->steps.empty());

    settings.landscape_textures.push_back(u8"textures/landscape/fixture.dds");
    settings.resize             = ResizeRatio{.ratio = 2, .min = {1, 1}};
    const auto ratio_dry_run    =
        process_texture("textures/test.dds", data, settings, ProcessMode::DryRun);
    REQUIRE(ratio_dry_run);
    CHECK(ratio_dry_run->status == ProcessStatus::DryRun);
    CHECK(ratio_dry_run->data.empty());
    CHECK(ratio_dry_run->steps.find("resize to 128x128") != std::string::npos);

    settings.resize = btu::tex::Dimension{2, 2};
    const auto target_dry_run =
        process_texture("textures/test.dds", data, settings, ProcessMode::DryRun);
    REQUIRE(target_dry_run);
    CHECK(target_dry_run->status == ProcessStatus::DryRun);
    CHECK(target_dry_run->steps.find("resize to 2x2") != std::string::npos);

    const auto processed = process_texture("textures/test.dds", data, settings, ProcessMode::Normal);
    REQUIRE(processed);
    CHECK(processed->status == ProcessStatus::Processed);
    CHECK_FALSE(processed->data.empty());

    settings.resize = std::monostate{};
    const auto forced = process_texture("textures/test.dds", data, settings, ProcessMode::Forced);
    REQUIRE(forced);
    CHECK(forced->status == ProcessStatus::Processed);
    CHECK_FALSE(forced->data.empty());
}
