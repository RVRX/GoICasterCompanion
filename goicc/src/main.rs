//! Guns of Icarus Caster Companion: manages the teams, map, timer and tournament files that a
//! caster's OBS scenes read from the output folder.

mod files;
mod io;
mod pages;
mod state;
mod timer;
mod view;

use std::time::Duration;

use rune::prefs::Prefs;
use rune::{App, AppHandle, AppSpec, ImageCache};

use crate::files::{MapEntry, Team};
use crate::io::Io;
use crate::state::{APP_ID, Confirm, Page, State, Theme};

/// The version file the update check compares against `CARGO_PKG_VERSION`.
const VERSION_URL: &str = "https://raw.githubusercontent.com/RVRX/GoICasterCompanion/main/CURRENTVERSION";

fn spec() -> AppSpec<State> {
    AppSpec::<State> {
        min_size: Some((700.0, 420.0)),
        scenes: SCENES,
        setup: Some(|s, waker| s.images = Some(ImageCache::new(waker))),
        poll: Some(|s, clock, tx| s.poll(clock, tx)),
        on_key: Some(view::on_key),
        ..AppSpec::new("GoICasterCompanion", (720.0, 440.0), demo_state, view::view)
    }
}

fn main() {
    rune::set_app_id(APP_ID);
    let app = App::new(spec());
    let handle = app.handle();
    let ready = handle.clone();
    app.init(move || State::new(Io::start(handle.clone()), Prefs::open(APP_ID)))
        .on_ready(move |_| {
            ready.update(|s, _| s.load());
            check_for_update(ready.clone());
        })
        .on_quit(|s, _| s.reset_timer_file())
        .run();
}

/// Asks GitHub for the newest version off the UI thread; offers the download page if it's newer.
/// No network, or any other failure, just means no prompt.
fn check_for_update(handle: AppHandle<State>) {
    std::thread::spawn(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).build().into();
        let Ok(mut response) = agent.get(VERSION_URL).call() else { return };
        let Ok(latest) = response.body_mut().read_to_string() else { return };
        let latest = latest.trim().to_owned();
        if files::compare_versions(&latest, env!("CARGO_PKG_VERSION")).is_gt() {
            handle.update(move |s, _| {
                if s.confirm.is_none() {
                    s.confirm = Some(Confirm::Update(latest));
                }
            });
        }
    });
}

// ---------------------------------------------------------------- headless scenes

/// A state with sample data and no disk or network: the base for `--scene` snapshots.
fn demo_state() -> State {
    let mut s = State::new(Io::inline(), Prefs::memory());
    s.demo = true;
    let team = |name: &str, short: &str| Team { name: name.into(), short: short.into(), logo: None };
    let map = |name: &str| MapEntry { name: name.into(), image: None, spawn_image: None };
    s.loaded(
        vec![team("Cult of Phobos", "COP"), team("Skyborne Rangers", "SKBR"), team("The Pomelos", "POM")],
        vec![map("Ashen Scuffle"), map("Duel at Dawn"), map("Water Hazard")],
        [Some("Skyborne Rangers".into()), Some("The Pomelos".into()), None, None],
        (Some("Skyborne Championship Series".into()), Some(12)),
        Some(185),
    );
    s
}

type Scene = (&'static str, fn(&mut State));

const SCENES: &[Scene] = &[
    ("teams", |s| demo(s, Page::Teams)),
    ("teams-open", |s| {
        demo(s, Page::Teams);
        s.open = Some("team-c".into());
    }),
    ("map", |s| {
        demo(s, Page::Map);
        s.choose_map(Some("Duel at Dawn".into()));
    }),
    ("timer", |s| demo(s, Page::Timer)),
    ("tourney", |s| demo(s, Page::Tourney)),
    ("settings", |s| demo(s, Page::Settings)),
    ("dark", |s| {
        demo(s, Page::Teams);
        s.theme = Theme::Dark;
        s.kit = Theme::Dark.kit();
    }),
    ("ocean", |s| {
        demo(s, Page::Timer);
        s.theme = Theme::Monochrome;
        s.kit = Theme::Monochrome.kit();
    }),
    ("confirm", |s| {
        demo(s, Page::Map);
        s.confirm = Some(Confirm::ClearMap);
    }),
    ("toast", |s| {
        demo(s, Page::Teams);
        s.pin_toast("Teams updated", false);
    }),
];

fn demo(s: &mut State, page: Page) {
    *s = demo_state();
    s.page = page;
}

#[cfg(test)]
mod ui_tests;
