//! App state and every action the UI can take. Handlers only change state and queue I/O; the
//! I/O worker (`io.rs`) does the reading and writing and reports back.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::prefs::Prefs;
use rune::{Color, Image, ImageCache, TextEdit, Tx, WakeKey};
use rune_kit::{Kit, NumberFieldState, PaletteSeed};

use crate::files::{self, MapEntry, Paths, SLOTS, Team};
use crate::io::Io;
use crate::timer::{Effect, Event, Timer};

/// Where `Prefs` keeps the settings: `prefs.json` in this folder under the OS config directory.
pub const APP_ID: &str = "net.skyborne.goicc";

/// Preference keys, named as the Java app named them.
pub mod key {
    pub const INPUT: &str = "input_folder";
    pub const OUTPUT: &str = "output_folder";
    pub const TIMER_ONE: &str = "timer_one_length";
    pub const TIMER_TWO: &str = "timer_two_length";
    pub const IS_TIMER_ONE: &str = "is_timer_one";
    pub const END_TEXT: &str = "timer_end_text";
    pub const THEME: &str = "default_theme";
}

const DEFAULT_TIMER: u32 = 240;
const DEFAULT_END_TEXT: &str = "0:00";
const TIMER_WAKE: WakeKey = WakeKey::new(1);
const TOAST_WAKE: WakeKey = WakeKey::new(2);
const TOAST_SECS: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Teams,
    Map,
    Timer,
    Tourney,
    Settings,
}

impl Page {
    pub const ALL: [Page; 5] = [Page::Teams, Page::Map, Page::Timer, Page::Tourney, Page::Settings];

    pub fn title(self) -> &'static str {
        match self {
            Page::Teams => "Teams",
            Page::Map => "Map",
            Page::Timer => "Timer",
            Page::Tourney => "Tourney",
            Page::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
    Monochrome,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::Light, Theme::Dark, Theme::Monochrome];

    /// The names the Java app stored, so a chosen theme reads the same.
    pub fn label(self) -> &'static str {
        match self {
            Theme::Light => "Skyborne Light (Default)",
            Theme::Dark => "Skyborne Dark",
            Theme::Monochrome => "Monochrome Ocean [Legacy]",
        }
    }

    pub fn from_label(label: &str) -> Theme {
        Theme::ALL.into_iter().find(|t| t.label().eq_ignore_ascii_case(label)).unwrap_or(Theme::Light)
    }

    fn seed(self) -> PaletteSeed {
        let [bg, fg, accent] = match self {
            Theme::Light => ["#ffffff", "#313045", "#5e5e87"],
            Theme::Dark => ["#35344b", "#ffffff", "#819ca9"],
            Theme::Monochrome => ["#ffffff", "#29434e", "#039be5"],
        };
        PaletteSeed { bg: hex(bg), fg: hex(fg), accent: hex(accent) }
    }

    pub fn kit(self) -> Kit {
        Kit::from_palette(self.seed())
    }

    /// Sidebar background, label and selected-item colours.
    pub fn nav(self) -> (Color, Color, Color) {
        match self {
            Theme::Light | Theme::Dark => (hex("#313045"), hex("#9d9dc4"), hex("#ffffff")),
            Theme::Monochrome => (hex("#d3d3d3"), hex("#546e7a"), hex("#006db3")),
        }
    }
}

fn hex(s: &str) -> Color {
    rune::color::hex(s).unwrap_or(Color::BLACK)
}

/// A question waiting on the user.
#[derive(Clone, Debug, PartialEq)]
pub enum Confirm {
    ClearTeams,
    ClearMap,
    ResetPrefs,
    Update(String),
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    until: Option<f64>,
}

pub struct State {
    pub page: Page,
    pub theme: Theme,
    pub kit: Kit,
    pub io: Io,
    pub prefs: Arc<Mutex<Prefs>>,
    pub paths: Paths,
    pub images: Option<ImageCache>,

    pub teams: Vec<Team>,
    pub logos: Vec<Option<Image>>,
    pub maps: Vec<MapEntry>,
    pub load_error: Option<String>,

    pub slots: [Option<String>; 4],
    pub map: Option<String>,
    pub spawns: bool,
    pub map_image: Option<Image>,

    pub timer: Timer,
    timer_due: Option<f64>,
    /// Seconds the timer showed at its last change or tick.
    shown: u32,
    pub timer_one: NumberFieldState,
    pub timer_two: NumberFieldState,
    pub use_timer_two: bool,
    pub end_text: TextEdit,

    pub tourney_name: TextEdit,
    pub tourney_number: NumberFieldState,

    /// The `Select` whose list is open, by key.
    pub open: Option<String>,
    /// Sample data for headless scenes: never reads or writes the real folders.
    pub demo: bool,
    pub confirm: Option<Confirm>,
    pub toast: Option<Toast>,
}

impl State {
    pub fn new(io: Io, prefs: Prefs) -> State {
        let get_u32 = |k| prefs.get::<f64>(k).map(|v| v as u32).filter(|v| *v > 0).unwrap_or(DEFAULT_TIMER);
        let paths = paths_from(&prefs);
        let theme = Theme::from_label(&prefs.get::<String>(key::THEME).unwrap_or_default());
        let state = State {
            page: Page::Teams,
            theme,
            kit: theme.kit(),
            io,
            paths,
            images: None,
            teams: Vec::new(),
            logos: Vec::new(),
            maps: Vec::new(),
            load_error: None,
            slots: Default::default(),
            map: None,
            spawns: false,
            map_image: None,
            timer: Timer::Idle { remaining: 0 },
            timer_due: None,
            shown: 0,
            timer_one: NumberFieldState::new(Some(f64::from(get_u32(key::TIMER_ONE)))),
            timer_two: NumberFieldState::new(Some(f64::from(get_u32(key::TIMER_TWO)))),
            use_timer_two: !prefs.get::<bool>(key::IS_TIMER_ONE).unwrap_or(true),
            end_text: TextEdit::new(prefs.get::<String>(key::END_TEXT).unwrap_or_else(|| DEFAULT_END_TEXT.into())),
            tourney_name: TextEdit::new(""),
            tourney_number: NumberFieldState::new(Some(1.0)),
            open: None,
            demo: false,
            confirm: None,
            toast: None,
            prefs: Arc::new(Mutex::new(prefs)),
        };
        let initial = state.timer_length();
        State { timer: Timer::Idle { remaining: initial }, shown: initial, ..state }
    }

    // ------------------------------------------------------------ loading

    /// Creates any missing folders, then reads teams, maps, and what the output files hold now.
    pub fn load(&mut self) {
        if self.demo {
            return;
        }
        let paths = self.paths.clone();
        self.io.run(move |reply| {
            let result = files::verify_content(&paths).and_then(|()| {
                Ok((files::read_teams(&paths.input)?, files::read_maps(&paths.input)?))
            });
            let slots = SLOTS.map(|slot| files::current_team(&paths.output, slot));
            let tourney = files::read_tournament(&paths.output);
            let timer = std::fs::read_to_string(paths.output.join("Timer.txt")).ok().and_then(|t| files::parse_mmss(&t));
            reply.send(move |s, tx| {
                tx.instant();
                match result {
                    Ok((teams, maps)) => s.loaded(teams, maps, slots, tourney, timer),
                    Err(e) => s.load_error = Some(format!("Couldn't read the input folder: {e}")),
                }
            });
        });
    }

    pub fn loaded(
        &mut self,
        teams: Vec<Team>,
        maps: Vec<MapEntry>,
        slots: [Option<String>; 4],
        tourney: (Option<String>, Option<i64>),
        timer: Option<u32>,
    ) {
        self.logos = teams.iter().map(|t| self.image(t.logo.as_deref())).collect();
        self.slots = slots.map(|name| name.filter(|n| teams.iter().any(|t| &t.name == n)));
        self.teams = teams;
        self.maps = maps;
        self.load_error = None;
        self.tourney_name = TextEdit::new(tourney.0.unwrap_or_default());
        self.tourney_number.set_value(Some(tourney.1.unwrap_or(1).max(1) as f64));
        if let (Timer::Idle { .. }, Some(secs)) = (&self.timer, timer) {
            self.timer = Timer::Idle { remaining: secs };
            self.shown = secs;
        }
        self.refresh_map_image();
    }

    fn image(&self, path: Option<&std::path::Path>) -> Option<Image> {
        Some(self.images.as_ref()?.file(path?, 160.0, 2.0))
    }

    pub fn team(&self, name: &str) -> Option<(usize, &Team)> {
        self.teams.iter().enumerate().find(|(_, t)| t.name == name)
    }

    fn map_entry(&self) -> Option<&MapEntry> {
        let name = self.map.as_deref()?;
        self.maps.iter().find(|m| m.name == name)
    }

    fn refresh_map_image(&mut self) {
        self.map_image = self.map_entry().and_then(|m| m.image_for(self.spawns)).and_then(|p| self.image(Some(p)));
    }

    // ------------------------------------------------------------ teams

    pub fn choose_team(&mut self, slot: usize, name: Option<String>) {
        self.slots[slot] = name;
        self.open = None;
    }

    /// Swaps two slots when both hold a team, as the Java swap buttons did.
    pub fn swap(&mut self, a: usize, b: usize) {
        if self.slots[a].is_some() && self.slots[b].is_some() {
            self.slots.swap(a, b);
        }
    }

    pub fn save_teams(&mut self) {
        let output = self.paths.output.clone();
        let jobs: Vec<(char, Option<Team>)> = SLOTS
            .iter()
            .zip(&self.slots)
            .map(|(&slot, name)| (slot, name.as_deref().and_then(|n| self.team(n)).map(|(_, t)| t.clone())))
            .collect();
        self.io.run(move |reply| {
            let errors: Vec<String> = jobs
                .into_iter()
                .filter_map(|(slot, team)| match team {
                    Some(t) => files::set_team(&output, &t, slot).err(),
                    None => files::clear_team(&output, slot).err().map(|e| e.to_string()),
                })
                .collect();
            reply.send(move |s, tx| s.report(tx, "Teams updated", errors));
        });
    }

    pub fn clear_teams(&mut self) {
        self.slots = Default::default();
        self.save_teams();
    }

    // ------------------------------------------------------------ map

    pub fn choose_map(&mut self, name: Option<String>) {
        self.map = name;
        self.open = None;
        self.refresh_map_image();
    }

    pub fn toggle_spawns(&mut self) {
        self.spawns = !self.spawns;
        self.refresh_map_image();
    }

    pub fn save_map(&mut self) {
        let output = self.paths.output.clone();
        let (map, spawns) = (self.map_entry().cloned(), self.spawns);
        self.io.run(move |reply| {
            let result = match &map {
                Some(m) => files::set_map(&output, m, spawns),
                None => files::clear_map(&output).map_err(|e| e.to_string()),
            };
            reply.send(move |s, tx| s.report(tx, "Map updated", result.err().into_iter().collect()));
        });
    }

    pub fn clear_map(&mut self) {
        self.choose_map(None);
        self.save_map();
    }

    // ------------------------------------------------------------ timer

    /// The length Play and Restart count down from: whichever of the two timers is chosen.
    pub fn timer_length(&self) -> u32 {
        let field = if self.use_timer_two { &self.timer_two } else { &self.timer_one };
        field.as_i64().filter(|v| *v > 0).map_or(DEFAULT_TIMER, |v| v.min(i64::from(u32::MAX)) as u32)
    }

    pub fn timer_event(&mut self, tx: &mut Tx, event: impl FnOnce(u32, f64) -> Event<'static>) {
        let now = tx.clock();
        let effects = self.timer.step(event(self.timer_length(), now));
        self.shown = self.timer.remaining(now);
        self.apply_timer(effects, tx);
    }

    pub fn shown_timer(&self) -> u32 {
        self.shown
    }

    fn apply_timer(&mut self, effects: Vec<Effect>, tx: &mut Tx) {
        for effect in effects {
            match effect {
                Effect::WriteFile(text) => {
                    let output = self.paths.output.clone();
                    self.io.run(move |reply| {
                        if let Err(e) = files::write_timer(&output, &text) {
                            reply.send(move |s, tx| s.report(tx, "", vec![format!("Timer.txt: {e}")]));
                        }
                    });
                }
                Effect::WakeAt(due) => {
                    self.timer_due = Some(due);
                    tx.wake_at_key(TIMER_WAKE, due);
                }
                Effect::CancelWake => {
                    self.timer_due = None;
                    tx.cancel_wake(TIMER_WAKE);
                }
            }
        }
    }

    /// Chooses timer one or two and saves the choice right away, as the Java toggle did.
    pub fn set_use_timer_two(&mut self, two: bool) {
        self.use_timer_two = two;
        self.set_pref(key::IS_TIMER_ONE, !two);
    }

    pub fn save_timer(&mut self, tx: &mut Tx) {
        tx.blur();
        let one = self.timer_one.as_i64().filter(|v| *v > 0);
        let two = self.timer_two.as_i64().filter(|v| *v > 0);
        let (Some(one), Some(two)) = (one, two) else {
            return self.show_toast(tx, "Timer lengths must be whole seconds above zero", true);
        };
        self.set_pref(key::TIMER_ONE, one as f64);
        self.set_pref(key::TIMER_TWO, two as f64);
        self.set_pref(key::END_TEXT, self.end_text.text.clone());
        self.show_toast(tx, "Timers saved", false);
    }

    /// Puts `Timer.txt` back to the chosen length on quit, as the Java app did, so the next launch
    /// (and OBS) starts from a full timer.
    pub fn reset_timer_file(&self) {
        let _ = files::write_timer(&self.paths.output, &files::format_mmss(self.timer_length()));
    }

    // ------------------------------------------------------------ tournament

    pub fn save_tourney(&mut self, tx: &mut Tx) {
        tx.blur();
        let Some(number) = self.tourney_number.as_i64().filter(|n| *n >= 1) else {
            return self.show_toast(tx, "The tournament number must be 1 or more", true);
        };
        let (output, name) = (self.paths.output.clone(), self.tourney_name.text.clone());
        self.io.run(move |reply| {
            let result = files::write_tournament(&output, &name, number);
            reply.send(move |s, tx| {
                s.report(tx, "Tournament info updated", result.err().map(|e| e.to_string()).into_iter().collect())
            });
        });
    }

    // ------------------------------------------------------------ settings

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        self.kit = theme.kit();
        self.open = None;
        self.set_pref(key::THEME, theme.label().to_owned());
    }

    /// Points the app at a new input or output folder and reloads from it; no restart needed.
    pub fn set_folder(&mut self, tx: &mut Tx, input: bool, path: PathBuf) {
        let text = path.to_string_lossy().into_owned();
        if input {
            self.paths.input = path;
            self.set_pref(key::INPUT, text);
        } else {
            self.paths.output = path;
            self.set_pref(key::OUTPUT, text);
        }
        self.show_toast(tx, if input { "Input folder updated" } else { "Output folder updated" }, false);
        self.load();
    }

    pub fn reset_prefs(&mut self, tx: &mut Tx) {
        let prefs = Arc::clone(&self.prefs);
        self.io.run(move |_| {
            let _ = prefs.lock().unwrap_or_else(|e| e.into_inner()).clear();
        });
        let fresh = State::new(Io::inline(), Prefs::memory());
        self.paths = fresh.paths;
        self.set_theme_quiet(fresh.theme);
        self.timer_one = fresh.timer_one;
        self.timer_two = fresh.timer_two;
        self.use_timer_two = fresh.use_timer_two;
        self.end_text = fresh.end_text;
        self.show_toast(tx, "Preferences reset", false);
        self.load();
    }

    fn set_theme_quiet(&mut self, theme: Theme) {
        self.theme = theme;
        self.kit = theme.kit();
    }

    fn set_pref<T: rune::prefs::ToPrefsValue + Send + 'static>(&self, key: &'static str, value: T) {
        let prefs = Arc::clone(&self.prefs);
        self.io.run(move |reply| {
            let result = prefs.lock().unwrap_or_else(|e| e.into_inner()).set(key, &value);
            if let Err(e) = result {
                reply.send(move |s, tx| s.report(tx, "", vec![format!("Couldn't save settings: {e:?}")]));
            }
        });
    }

    // ------------------------------------------------------------ feedback

    /// Shows `ok` when `errors` is empty, else the first error.
    pub fn report(&mut self, tx: &mut Tx, ok: &str, errors: Vec<String>) {
        match errors.into_iter().next() {
            Some(e) => self.show_toast(tx, &e, true),
            None if !ok.is_empty() => self.show_toast(tx, ok, false),
            None => {}
        }
    }

    pub fn show_toast(&mut self, tx: &mut Tx, text: &str, error: bool) {
        let secs = if error { TOAST_SECS * 2.0 } else { TOAST_SECS };
        self.toast = Some(Toast { text: text.to_owned(), error, until: Some(tx.clock() + secs) });
        tx.wake_after_key(TOAST_WAKE, Duration::from_secs_f64(secs));
    }

    /// A toast that stays up until dismissed: for headless snapshots.
    pub fn pin_toast(&mut self, text: &str, error: bool) {
        self.toast = Some(Toast { text: text.to_owned(), error, until: None });
    }

    /// Runs every frame: ticks the timer when its wake is due and takes down an expired toast.
    pub fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if self.toast.as_ref().and_then(|t| t.until).is_some_and(|until| clock >= until) {
            self.toast = None;
            changed = true;
        }
        if self.timer_due.is_some_and(|due| clock >= due) {
            self.timer_due = None;
            let end_text = self.end_text.text.clone();
            let effects = self.timer.step(Event::Tick { now: clock, end_text: &end_text });
            self.shown = self.timer.remaining(clock);
            self.apply_timer(effects, tx);
            changed = true;
        }
        changed
    }
}

fn paths_from(prefs: &Prefs) -> Paths {
    let defaults = Paths::defaults();
    let get = |k| prefs.get::<String>(k).filter(|p| !p.is_empty()).map(PathBuf::from);
    Paths { input: get(key::INPUT).unwrap_or(defaults.input), output: get(key::OUTPUT).unwrap_or(defaults.output) }
}
