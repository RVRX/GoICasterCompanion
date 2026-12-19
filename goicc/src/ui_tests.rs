//! Drives the real view headlessly: presses its buttons and checks what lands in the output folder.

use std::fs;

use rune::prefs::Prefs;
use rune::{Env, Runtime};

use crate::files::{self, Paths};
use crate::io::Io;
use crate::state::{Page, State};
use crate::view::view;

/// A state over a temp folder holding the repo's sample input.
fn app() -> (tempfile::TempDir, Runtime<State>) {
    let (dir, s) = app_state();
    let mut rt = Runtime::new(s, view, (720.0, 440.0), Env { system_dark: false, scale: 2.0 });
    rt.frame(0.0);
    (dir, rt)
}

fn app_state() -> (tempfile::TempDir, State) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths { input: dir.path().join("input"), output: dir.path().join("output") };
    files::verify_content(&paths).unwrap();
    fs::write(paths.input.join("teams.txt"), "Cult of Phobos|COP\nThe Pomelos|POM\n").unwrap();
    fs::write(paths.input.join("maps.txt"), "Duel at Dawn\n").unwrap();
    fs::copy("../docs/input/map_images/Duel at Dawn.png", paths.input.join("map_images/Duel at Dawn.png")).unwrap();
    fs::copy("../docs/input/team_logos/The Pomelos.png", paths.input.join("team_logos/The Pomelos.png")).unwrap();

    let mut s = State::new(Io::inline(), Prefs::memory());
    s.paths = paths.clone();
    s.loaded(
        files::read_teams(&paths.input).unwrap(),
        files::read_maps(&paths.input).unwrap(),
        Default::default(),
        (None, None),
        None,
    );
    (dir, s)
}

fn press(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
}

#[test]
fn choosing_teams_and_saving_writes_the_overlay_files() {
    let (dir, mut rt) = app();
    rt.state.choose_team(0, Some("The Pomelos".into()));
    rt.state.choose_team(1, Some("Cult of Phobos".into()));
    rt.frame(1.0 / 60.0);
    press(&mut rt, "save");
    let out = dir.path().join("output");
    assert_eq!(fs::read_to_string(out.join("TeamA.txt")).unwrap(), "The Pomelos");
    assert_eq!(fs::read_to_string(out.join("TeamShortB.txt")).unwrap(), "COP");
    assert!(out.join("TeamA.png").exists());
    // Cult of Phobos has no logo here, so no stale TeamB.png is left behind.
    assert!(!out.join("TeamB.png").exists());
    assert_eq!(fs::read_to_string(out.join("TeamC.txt")).unwrap(), "");

    press(&mut rt, "swap-AB");
    assert_eq!(rt.state.slots[0].as_deref(), Some("Cult of Phobos"));
}

#[test]
fn the_sidebar_switches_pages_and_the_map_page_saves() {
    let (dir, mut rt) = app();
    press(&mut rt, "nav-map");
    assert_eq!(rt.state.page, Page::Map);
    rt.state.choose_map(Some("Duel at Dawn".into()));
    rt.frame(1.0 / 60.0);
    press(&mut rt, "save");
    let out = dir.path().join("output");
    assert_eq!(fs::read_to_string(out.join("Map.txt")).unwrap(), "Duel at Dawn");
    assert!(out.join("Map.png").exists());

    press(&mut rt, "clear");
    press(&mut rt, "confirm");
    assert!(!out.join("Map.png").exists());
    assert_eq!(rt.state.map, None);
}

#[test]
fn the_timer_buttons_write_timer_txt() {
    let (dir, mut rt) = app();
    press(&mut rt, "nav-timer");
    press(&mut rt, "play");
    let timer = dir.path().join("output/Timer.txt");
    assert_eq!(fs::read_to_string(&timer).unwrap(), "4:00");
    press(&mut rt, "stop");
    assert_eq!(fs::read_to_string(&timer).unwrap(), "0:00");
}

#[test]
fn the_tournament_page_saves_name_and_number() {
    let (dir, mut rt) = app();
    press(&mut rt, "nav-tourney");
    rt.state.tourney_name = rune::TextEdit::new("Skyborne Cup");
    rt.state.tourney_number.set_value(Some(7.0));
    rt.frame(1.0 / 60.0);
    press(&mut rt, "save");
    let out = dir.path().join("output");
    assert_eq!(files::read_tournament(&out), (Some("Skyborne Cup".into()), Some(7)));
}

#[test]
fn a_running_timer_counts_down_through_poll() {
    let (dir, s) = app_state();
    let mut rt = rune::App::new(crate::spec()).headless_runtime((720.0, 440.0), Env { system_dark: false, scale: 2.0 });
    rt.state = s;
    rt.state.page = Page::Timer;
    rt.frame(0.0);
    press(&mut rt, "play");
    for _ in 0..(60 * 3) {
        rt.frame(1.0 / 60.0);
    }
    let timer = dir.path().join("output/Timer.txt");
    assert_eq!(rt.state.shown_timer(), 237);
    assert_eq!(fs::read_to_string(&timer).unwrap(), "3:57");
    press(&mut rt, "pause");
    for _ in 0..(60 * 2) {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(fs::read_to_string(&timer).unwrap(), "3:57", "a paused timer leaves the file alone");
}
