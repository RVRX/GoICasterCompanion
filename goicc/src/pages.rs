//! The five pages. Each is a function of the state; handlers call into `State`.

use rune::{El, FileDialogOptions, SurfaceFit, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, Kit, NumberField, Select, SelectAppearance, Switch, TextInput};

use crate::files::{SLOTS, format_mmss};
use crate::state::{Confirm, State, Theme};
use crate::timer::Event;
use crate::view::{field, footer, placeholder_box};

/// The first option of every picker: no team, or no map.
const NONE: &str = "None";
const LOGO: f32 = 72.0;

fn open_toggle(key: &'static str) -> impl Fn(&mut State) + 'static {
    move |s: &mut State| s.open = if s.open.as_deref() == Some(key) { None } else { Some(key.into()) }
}

fn close(s: &mut State) {
    s.open = None;
}

fn picker(s: &State, key: &'static str, options: &[&str], current: Option<&str>, placeholder: &str) -> Select {
    Select::new(key, options)
        .placeholder(placeholder.to_owned())
        .label(placeholder.to_owned())
        .appearance(SelectAppearance::Field)
        .current(current)
        .open(s.open.as_deref() == Some(key))
        .on_toggle(open_toggle(key))
        .on_close(close)
}

fn chosen(v: &str) -> Option<String> {
    (v != NONE).then(|| v.to_owned())
}

// ---------------------------------------------------------------- teams

pub fn teams(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let names: Vec<&str> = std::iter::once(NONE).chain(s.teams.iter().map(|t| t.name.as_str())).collect();
    let card = |i: usize, layer: &mut Vec<El>| team_card(s, k, layer, &names, i);
    let pair = |a: usize, b: usize, layer: &mut Vec<El>| {
        let swap = Button::new("⇄")
            .variant(ButtonVariant::Ghost)
            .on_press(move |s: &mut State| s.swap(a, b))
            .build(k)
            .key(format!("swap-{}{}", SLOTS[a], SLOTS[b]))
            .label(format!("Swap {} and {}", SLOTS[a], SLOTS[b]));
        row().key(format!("pair-{a}")).w_full().gap(8.0).center_y().child(card(a, layer)).child(swap).child(card(b, layer))
    };
    let empty = s.teams.is_empty().then(|| {
        text("No teams yet. Add lines like \"Full Name|ABBR\" to teams.txt in the input folder, and logos to team_logos/.")
            .key("empty")
            .font(k.ty.small)
            .color(k.c.text_muted)
            .wrap()
    });
    col()
        .key("teams")
        .w_full()
        .grow(1.0)
        .gap(12.0)
        .child(pair(0, 1, layer))
        .child(pair(2, 3, layer))
        .children(empty)
        .child(footer([
            Button::new("Clear")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.confirm = Some(Confirm::ClearTeams))
                .build(k)
                .key("clear"),
            Button::new("Save").variant(ButtonVariant::Contrast).on_press(|s: &mut State| s.save_teams()).build(k).key("save"),
        ]))
}

fn team_card(s: &State, k: &Kit, layer: &mut Vec<El>, names: &[&str], i: usize) -> El {
    let slot = SLOTS[i];
    let key: &'static str = ["team-a", "team-b", "team-c", "team-d"][i];
    let current = s.slots[i].as_deref().and_then(|n| s.team(n));
    let select = picker(s, key, names, Some(current.map_or(NONE, |(_, t)| t.name.as_str())), &format!("Team {slot}"))
        .fill()
        .menu_width(220.0)
        .on_choose(move |s: &mut State, v: &str, _: &mut Tx| s.choose_team(i, chosen(v)))
        .build(k, layer);
    let logo = match current.and_then(|(idx, _)| s.logos.get(idx)?.as_ref()) {
        Some(img) => placeholder_box(k, "logo", LOGO, LOGO).pixels_fit(img.pixels(), SurfaceFit::Fit),
        None => placeholder_box(k, "logo", LOGO, LOGO),
    };
    let short = current.map_or(String::new(), |(_, t)| t.short.clone());
    col()
        .key(format!("slot-{slot}"))
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .child(text(format!("Team {slot}")).key("caption").font(k.ty.small).color(k.c.text_muted))
        .child(select)
        .child(
            row()
                .key("preview")
                .gap(10.0)
                .center_y()
                .child(logo)
                .child(text(short).key("short").font(k.ty.ui_medium).color(k.c.text_base)),
        )
}

// ---------------------------------------------------------------- map

pub fn map(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let names: Vec<&str> = std::iter::once(NONE).chain(s.maps.iter().map(|m| m.name.as_str())).collect();
    let select = picker(s, "map", &names, Some(s.map.as_deref().unwrap_or(NONE)), "Current Map")
        .width(240.0)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| s.choose_map(chosen(v)))
        .build(k, layer);
    let preview = placeholder_box(k, "map-image", 300.0, 190.0);
    let preview = match &s.map_image {
        Some(img) => preview.pixels_fit(img.pixels(), SurfaceFit::Fit),
        None => preview.center().child(
            text(if s.map.is_some() { "No image for this map" } else { "No map chosen" })
                .key("none")
                .font(k.ty.small)
                .color(k.c.text_faint),
        ),
    };
    col()
        .key("map")
        .w_full()
        .grow(1.0)
        .gap(12.0)
        .child(
            row()
                .key("controls")
                .gap(16.0)
                .center_y()
                .child(select)
                .child(Checkbox::new(s.spawns).label("Show Spawns").on_toggle(|s: &mut State| s.toggle_spawns()).build(k).key("spawns")),
        )
        .child(preview)
        .child(footer([
            Button::new("Clear")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.confirm = Some(Confirm::ClearMap))
                .build(k)
                .key("clear"),
            Button::new("Save").variant(ButtonVariant::Contrast).on_press(|s: &mut State| s.save_map()).build(k).key("save"),
        ]))
}

// ---------------------------------------------------------------- timer

pub fn timer(s: &State, k: &Kit) -> El {
    let control = |key: &str, label: &str, f: fn(&mut State, &mut Tx)| {
        Button::new(label.to_owned()).variant(ButtonVariant::Outline).on_press(f).build(k).key(key.to_owned())
    };
    let length = |key: &str, state: &rune_kit::NumberFieldState, edit: fn(&mut State) -> &mut rune_kit::NumberFieldState| {
        NumberField::new(state).label(key.to_owned()).integer().min(1.0).suffix("s").width(Some(110.0)).on_edit(edit).build(k)
    };
    let readout = row()
        .key("readout")
        .gap(16.0)
        .center_y()
        .child(
            text(format_mmss(s.shown_timer()))
                .key("time")
                .font(rune::TextStyle::new(40.0, 600.0).lh(48.0).features("tnum"))
                .color(k.c.text_base)
                .w(130.0),
        )
        .child(control("play", "Play", |s, tx| s.timer_event(tx, |initial, now| Event::Play { now, initial })))
        .child(control("pause", "Pause", |s, tx| s.timer_event(tx, |_, now| Event::Pause { now })))
        .child(control("stop", "Stop", |s, tx| s.timer_event(tx, |_, _| Event::Stop)))
        .child(control("restart", "Restart", |s, tx| s.timer_event(tx, |initial, now| Event::Restart { now, initial })));
    let which = row()
        .key("which")
        .gap(10.0)
        .center_y()
        .child(text("Timer One").key("one").font(k.ty.ui).color(k.c.text_muted))
        .child(
            Switch::new(s.use_timer_two)
                .label("Use timer two")
                .hide_label()
                .on_toggle(|s: &mut State| s.set_use_timer_two(!s.use_timer_two))
                .build(k)
                .key("toggle"),
        )
        .child(text("Timer Two").key("two").font(k.ty.ui).color(k.c.text_muted));
    col()
        .key("timer")
        .w_full()
        .grow(1.0)
        .gap(12.0)
        .child(readout)
        .child(field(k, "use", "Active timer", which))
        .child(field(k, "one-length", "Timer One length", length("Timer One length", &s.timer_one, |s| &mut s.timer_one)))
        .child(field(k, "two-length", "Timer Two length", length("Timer Two length", &s.timer_two, |s| &mut s.timer_two)))
        .child(field(
            k,
            "end",
            "Text when done",
            TextInput::new(&s.end_text).placeholder("Timer End Text").width(Some(200.0)).on_edit(|s: &mut State| &mut s.end_text).build(k),
        ))
        .child(footer([Button::new("Save")
            .variant(ButtonVariant::Contrast)
            .on_press(|s: &mut State, tx: &mut Tx| s.save_timer(tx))
            .build(k)
            .key("save")]))
}

// ---------------------------------------------------------------- tournament

pub fn tourney(s: &State, k: &Kit) -> El {
    col()
        .key("tourney")
        .w_full()
        .grow(1.0)
        .gap(12.0)
        .child(field(
            k,
            "name",
            "Tournament name",
            TextInput::new(&s.tourney_name)
                .placeholder("Tournament Name")
                .width(Some(260.0))
                .on_edit(|s: &mut State| &mut s.tourney_name)
                .build(k),
        ))
        .child(field(
            k,
            "number",
            "Tournament #",
            NumberField::new(&s.tourney_number)
                .label("Tournament number")
                .integer()
                .min(1.0)
                .stepper(true)
                .width(Some(120.0))
                .on_edit(|s: &mut State| &mut s.tourney_number)
                .build(k),
        ))
        .child(footer([Button::new("Save")
            .variant(ButtonVariant::Contrast)
            .on_press(|s: &mut State, tx: &mut Tx| s.save_tourney(tx))
            .build(k)
            .key("save")]))
}

// ---------------------------------------------------------------- settings

pub fn settings(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let path_row = |key: &str, label: &str, path: &std::path::Path, input: bool| {
        let shown = path.to_string_lossy().into_owned();
        let open_path = path.to_owned();
        field(
            k,
            key,
            label,
            row()
                .key("controls")
                .grow(1.0)
                .min_w(0.0)
                .gap(8.0)
                .center_y()
                .child(text(shown).key("path").grow(1.0).truncate_middle().font(k.ty.small).color(k.c.text_muted))
                .child(
                    Button::new("Open")
                        .variant(ButtonVariant::Ghost)
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            if tx.open_path(&open_path).is_err() {
                                s.show_toast(tx, "Couldn't open the folder", true);
                            }
                        })
                        .build(k)
                        .key("open"),
                )
                .child(Button::new("Change…").variant(ButtonVariant::Outline).on_press(pick_folder(input)).build(k).key("change")),
        )
    };
    let labels: Vec<&str> = Theme::ALL.iter().map(|t| t.label()).collect();
    let theme = picker(s, "theme", &labels, Some(s.theme.label()), "Theme")
        .width(240.0)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| s.set_theme(Theme::from_label(v)))
        .build(k, layer);
    let info = |key: &str, label: &str, value: String| {
        field(k, key, label, text(value).key("value").font(k.ty.ui).color(k.c.text_muted))
    };
    col()
        .key("settings")
        .w_full()
        .grow(1.0)
        .gap(10.0)
        .child(path_row("input", "Input folder", &s.paths.input, true))
        .child(path_row("output", "Output folder", &s.paths.output, false))
        .child(field(k, "theme-row", "Theme", theme))
        .child(info("os", "OS", format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH)))
        .child(info("version", "GoICC version", env!("CARGO_PKG_VERSION").to_owned()))
        .child(footer([Button::new("Reset Preferences")
            .variant(ButtonVariant::Danger)
            .on_press(|s: &mut State| s.confirm = Some(Confirm::ResetPrefs))
            .build(k)
            .key("reset")]))
}

fn pick_folder(input: bool) -> impl Fn(&mut State, &mut Tx) + 'static {
    move |s: &mut State, tx: &mut Tx| {
        let current = if input { &s.paths.input } else { &s.paths.output };
        let options = FileDialogOptions {
            title: if input { "Preferred Input Folder" } else { "Preferred Output Folder" }.into(),
            directory: Some(current.clone()),
            ..FileDialogOptions::default()
        };
        tx.open_folder(options, move |s: &mut State, result, tx: &mut Tx| match result {
            Ok(Some(path)) => s.set_folder(tx, input, path),
            Ok(None) => {}
            Err(e) => s.show_toast(tx, &format!("Folder picker unavailable: {e}"), true),
        });
    }
}
