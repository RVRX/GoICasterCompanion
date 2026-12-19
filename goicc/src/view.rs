//! The window: a sidebar of pages on the left, the chosen page on the right, and any dialog or
//! toast above them.

use rune::{Cx, El, KeyEvent, TextStyle, Tx, col, el, row, spacer, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit, Toast, ToastRegion};

use crate::pages;
use crate::state::{Confirm, Page, State};

pub const SIDEBAR_W: f32 = 100.0;
pub const TITLE: TextStyle = TextStyle::new(17.0, 640.0).lh(24.0);
const NAV: TextStyle = TextStyle::new(13.0, 560.0).lh(18.0);

/// The releases page the update prompt opens.
pub const RELEASES_URL: &str = "https://github.com/RVRX/GoICasterCompanion/releases/latest";

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = &s.kit;
    let mut layer = Vec::new();
    let body = match s.page {
        Page::Teams => pages::teams(s, k, &mut layer),
        Page::Map => pages::map(s, k, &mut layer),
        Page::Timer => pages::timer(s, k),
        Page::Tourney => pages::tourney(s, k),
        Page::Settings => pages::settings(s, k, &mut layer),
    };
    let content = col()
        .key(format!("page-{}", s.page.title().to_lowercase()))
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .px(24.0)
        .pt(20.0)
        .pb(16.0)
        .gap(14.0)
        .fill(k.c.bg_base)
        .child(text(s.page.title()).key("title").font(TITLE).color(k.c.text_base))
        .children(s.load_error.as_ref().map(|e| {
            text(e.clone()).key("load-error").font(k.ty.small).color(k.c.danger.fg).wrap()
        }))
        .child(body);
    confirm_dialog(s, k, &mut layer);
    if let Some(t) = &s.toast {
        let mut toast = Toast::new("toast", t.text.clone()).wrap_title(true).width(320.0);
        if t.error {
            toast = toast.lead(el().key("error-dot").size(8.0, 8.0).radius(4.0).fill(k.c.danger.fg));
        }
        let toast = toast.build(k);
        layer.push(ToastRegion::new().toast(toast).build(k).key("toasts"));
    }
    rune_kit::root(row().key("window").w_full().h_full().child(sidebar(s, cx.titlebar_inset() > 0.0)).child(content), layer)
}

/// Room above the first item for the macOS traffic lights, which draw over the content.
const TRAFFIC_LIGHTS_BAND: f32 = 44.0;

fn sidebar(s: &State, under_traffic_lights: bool) -> El {
    let (bg, fg, selected) = s.theme.nav();
    let top = if under_traffic_lights { TRAFFIC_LIGHTS_BAND } else { 16.0 };
    let mut nav = col().key("sidebar").w(SIDEBAR_W).h_full().fill(bg).pt(top).px(8.0).gap(4.0);
    for page in Page::ALL {
        let on = page == s.page;
        nav = nav.child(
            row()
                .key(format!("nav-{}", page.title().to_lowercase()))
                .role("tab")
                .label(page.title())
                .focusable(true)
                .w_full()
                .h(32.0)
                .px(10.0)
                .center_y()
                .radius(6.0)
                .fill(if on { selected.alpha(0.14) } else { rune::Color::TRANSPARENT })
                .hover(selected.alpha(0.08))
                .on_press(move |s: &mut State| {
                    s.page = page;
                    s.open = None;
                })
                .child(text(page.title()).key("label").font(NAV).color(if on { selected } else { fg })),
        );
    }
    nav.child(spacer()).child(
        text(format!("v{}", env!("CARGO_PKG_VERSION"))).key("version").font(NAV).color(fg.alpha(0.6)).pb(4.0),
    )
}

fn confirm_dialog(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(confirm) = &s.confirm else { return };
    let (title, desc, yes) = match confirm {
        Confirm::ClearTeams => ("Clear team files?", "All four team slots are emptied and their files cleared right away.".into(), "Clear"),
        Confirm::ClearMap => ("Clear map files?", "Map.txt is emptied and Map.png deleted right away.".into(), "Clear"),
        Confirm::ResetPrefs => ("Reset preferences?", "Folders, timers and theme go back to their defaults.".into(), "Reset"),
        Confirm::Update(v) => (
            "A new version is available",
            format!("You're on {}. The newest version is {v}. Open the download page?", env!("CARGO_PKG_VERSION")),
            "Open",
        ),
    };
    let close = |s: &mut State| s.confirm = None;
    let actions = row()
        .key("actions")
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .justify_end()
        .child(Button::new("Cancel").variant(ButtonVariant::Ghost).on_press(close).build(k).key("cancel"))
        .child(Button::new(yes).variant(ButtonVariant::Contrast).on_press(confirmed).build(k).key("confirm"));
    Dialog::new("confirm", title).description(desc).width(380.0).fit().open(true).on_close(close).child(actions).build(k, layer);
}

fn confirmed(s: &mut State, tx: &mut Tx) {
    match s.confirm.take() {
        Some(Confirm::ClearTeams) => s.clear_teams(),
        Some(Confirm::ClearMap) => s.clear_map(),
        Some(Confirm::ResetPrefs) => s.reset_prefs(tx),
        Some(Confirm::Update(_)) => {
            let _ = tx.open_url(RELEASES_URL);
        }
        None => {}
    }
}

/// Cmd+S (Ctrl+S off macOS) saves the page, as it did in the Java app.
pub fn on_key(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    if !key.is_command('s') {
        return false;
    }
    match s.page {
        Page::Teams => s.save_teams(),
        Page::Map => s.save_map(),
        Page::Timer => s.save_timer(tx),
        Page::Tourney => s.save_tourney(tx),
        Page::Settings => return false,
    }
    true
}

/// A labelled row: a fixed-width caption, then the control.
pub fn field(k: &Kit, key: &str, label: &str, control: El) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .gap(12.0)
        .center_y()
        .child(text(label.to_owned()).key("label").w(130.0).font(k.ty.ui_medium).color(k.c.text_base))
        .child(control)
}

/// The page's bottom bar: actions pushed to the right.
pub fn footer(children: impl IntoIterator<Item = El>) -> El {
    let mut bar = row().key("footer").w_full().gap(8.0).justify_end().center_y();
    for c in children {
        bar = bar.child(c);
    }
    col().key("footer-wrap").w_full().grow(1.0).justify_end().child(bar)
}

pub fn placeholder_box(k: &Kit, key: &str, w: f32, h: f32) -> El {
    el().key(key.to_owned()).size(w, h).radius(8.0).fill(k.c.layer_01).border(1.0, k.c.border_muted)
}
