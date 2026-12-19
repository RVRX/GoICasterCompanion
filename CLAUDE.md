# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

GoI Caster Companion (GoICC, formerly GoIStreamToolRedux) is a JavaFX 8 desktop app for Guns of Icarus tournament casters. The UI manages teams, maps, timers and tournament info, and writes everything to an **output folder of static files** (`.txt` and `.png`) that OBS or similar tools read from. The Java package is still `goistreamtoolredux`.

The app is being ported to **Rune**, a Rust GPU UI framework, in `goicc/` (branch `rune-conversion`). The Java app stays in place until the port reaches parity. Both apps write the same output files. The Rune port is described in its own section below; the other sections describe the Java app.

## Build and run

Requires **Java 8 with JavaFX bundled** (e.g. Zulu `jdk+fx`, or Oracle JDK 8). Newer JDKs will not work: the app uses `com.sun.javafx.application.LauncherImpl` and there is no OpenJFX dependency. Gradle 6.7 via the wrapper.

```sh
./gradlew build -x test     # what CI runs (.github/workflows/gradle.yml)
./gradlew run               # launch the app (main class goistreamtoolredux.Main)
./gradlew jar               # fat jar with all dependencies merged in
./gradlew createDmg         # macOS .dmg (macAppBundle plugin), output in build/distributions/
./gradlew createExe         # Windows .exe (launch4j); the Inno Setup .iss script then wraps build/launch4j/GoICasterCompanion.exe into an installer
```

Tests: `./gradlew test`, or one test with `./gradlew test --tests goistreamtoolredux.AlgorithmTest.convertToMinTest`. **The test sources don't compile right now**: `AlgorithmTest` references `goistreamtoolredux.algorithm.LobbyTimer`, which no longer exists (its static helpers moved to `Timers`). That is why CI uses `-x test`. Tests also run `FileManager.verifyContent()`, so they create and touch the real input and output folders on the machine.

## Architecture

- **Startup**: `Main` launches `App` with `SplashScreenLoader` as the JavaFX preloader. `App.init()` calls `FileManager.verifyContent()`, which creates the input and output folders and the `maps.txt`, `teams.txt` and `TimerLength.txt` files if they are missing. It then calls `FileManager.checkForUpdates()`, which compares `App.version` against the `CURRENTVERSION` file on GitHub `main`. So **editing `CURRENTVERSION` on main tells every installed client that an update is available.**
- **`algorithm/FileManager`**: an all-static class that holds nearly all the I/O logic. It reads the input data and writes the output files (`TeamA.txt`, `TeamShortA.txt`, `TeamA.png`, `Map.txt`, `Map.png`, `TournamentName.txt`, `TournamentNumber.txt`, and so on). The file names are the contract with users' OBS scenes, so don't rename them.
- **Input folder format**, defaulting to `~/Documents/GoICasterCompanion/input/` (see `docs/input/` for a sample):
  - `teams.txt` has one `Full Name|ABBR` per line.
  - `maps.txt` has one map name per line.
  - `team_logos/<Full Name>.png` holds the team logos.
  - `map_images/<Map Name>.png` holds the map images, with an optional `<Map Name> Spawn.png` variant for each.
- **Persistence**: the input path, output path, timer lengths and theme are stored in `java.util.prefs.Preferences` at the node `/goistreamtoolredux/algorithm`. `FileManager`, `Timers` and `Master` all share this node. `FileManager.outputPath` and `inputPath` are static fields cached at class load, so call `refreshPreferences()` after changing a path.
- **UI**: `controller/Master` (`fxml/Master.fxml`) is the shell, with a navigation sidebar and a right-hand content area. `setPage()` reloads the page's FXML from scratch every time you navigate. It keeps a reference to the page controller (`TeamPane`, `MapPane`, `TimerPane`, `TournamentPane`, `SettingsPane`) so that Cmd/Ctrl+S can call that page's `save()`. The page FXML files live in `src/main/resources/goistreamtoolredux/fxml/`. The UI uses JFoenix, ControlsFX and FontAwesomeFX.
- **Themes**: each theme is a pair of CSS files (`MainStyle.css` and `Navigation.css`) under `css/{light,dark,monochrome}/`, selected by name in `Master.setTheme()`.
- **Timer**: `AppTimer` is a singleton that extends `Timers`. It runs a `java.util.Timer` that writes the countdown to the output folder every second and pushes the remaining time to the `TimerPane` controller. `App.stop()` cancels the timer and resets the file.

## Rune app (`goicc/`)

This is a standalone Cargo crate with an empty `[workspace]` table. It pins `rune` and `rune-kit` (built with `default-features = false`) to one `dev` revision of github.com/anomalyco/rune. Bump the two pins together. `rust-toolchain.toml` matches Rune's toolchain (Rust 1.99.1). The first build compiles Rune, which takes about 2 minutes.

```sh
cd goicc
cargo run                       # launch the app
cargo test                      # all tests; one with: cargo test timer::tests::pause_keeps_time_and_play_resumes
cargo clippy --all-targets
# Headless render (debug builds): any scene in SCENES in src/main.rs
RUNE_PREFS_DIR=/tmp/goicc-prefs ./target/debug/GoICasterCompanion --snap out.png --scene timer --settle
```

- **Model**: there is one `State` (`state.rs`). `view(&State, &mut Cx) -> El` (`view.rs`, `pages.rs`) rebuilds the UI from it. Handlers mutate `State` and queue work. None of them touches the disk.
- **I/O**: all file I/O runs on a single worker thread (`io.rs`), in order, and results come back through `AppHandle::update`. Rune forbids file I/O on the UI thread during frames and input. Writing through one ordered thread also keeps `Timer.txt` writes in sequence. `Io::inline()` runs jobs synchronously and drops their replies. It's used by tests and by the `demo_state` headless scenes, which set `demo = true` so that `load()` never reads the real folders.
- **`files.rs`** is the port of `FileManager`/`Team`: pure functions over `Paths`, with unit tests in `files_tests.rs`. The output file names must match the Java app exactly.
- **`timer.rs`**: the countdown is an explicit state machine. `step(Event) -> Vec<Effect>` returns file writes and wakes instead of performing them, following Rune's rule that timers are events. `State::poll` ticks it when the wake keyed `TIMER_WAKE` comes due.
- **Settings** live in `rune::prefs::Prefs` under `APP_ID` and reuse the Java preference key names. They do not migrate the old `java.util.prefs` values. Prefs writes also go through the I/O worker.
- **Tests**: `ui_tests.rs` drives the real view headlessly with `rune::Runtime`, using `find(key)` and pointer down/up, against a temp folder seeded from `docs/input/`. `rune::App::new(spec()).headless_runtime(..)` gives a runtime that also runs `poll`, which the countdown test needs.
- **Rune docs**: if a local Rune checkout exists, grep its `docs/api-index.md` before guessing a method name. Its `AGENTS.md` has the framework's rules, and `examples/` (especially `cursed-settings`, `kit-gallery` and `electron-port`) has the closest patterns to this app.

## Versioning and release

The version number appears in six places: `App.version`, `build.gradle` (`project.version` and `dmgName`), `#define MyAppVersion` in the `.iss` script, `CURRENTVERSION`, and `version` in `goicc/Cargo.toml` (the Rune app reads it as `CARGO_PKG_VERSION`). `lua updateVersion.lua <version>` updates all six. `./newRelease.sh <version>` runs that script, creates a GitHub draft release with `gh`, builds the DMG, and uploads it. It uses a hardcoded macOS JDK 8 path. The website in `docs/` (served by GitHub Pages at goicc.skyborne.net, including the checked-in `docs/javadoc/`) has to be updated by hand.
