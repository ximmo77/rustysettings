//! The window: categories on the left, a page on the right, the search over both.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use futures::StreamExt as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{TitleBar, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rs_engine::{Child, Kind, Val};

use crate::glass::Glass;
use crate::kit::{self, Slide, icon};
use crate::layout::{self, Page, Row, cats};
use crate::liquid;
use crate::more;
use crate::motion::{self, Births, Enter, Folds, From, Mark};
use crate::pictures;
use crate::status::Status;
use crate::popup;
use crate::native::{self, Place};
use crate::prefs::{self, Lang, Material, Tone, tr};
use crate::replace;
use crate::service::{self, Entry, Event, Hit, Service};
use crate::theme::{self, Palette};
use crate::words;

mod overview;
mod parts;

#[derive(Debug, Clone, Copy, PartialEq)]
enum At {
    Home,
    Cat(usize),
    Page(usize, usize),
    /// The app's own look.
    Look,
}

type Choose = Rc<dyn Fn(&mut Main, usize, &mut Window, &mut Context<Main>)>;

/// An open list of choices.
struct Menu {
    field: Bounds<Pixels>,
    options: Vec<String>,
    now: Option<usize>,
    choose: Choose,
}

/// A display mode on trial.
struct Trial {
    key: String,
    left: u32,
}

pub struct Main {
    pub glass: Glass,
    at: At,
    back: Vec<At>,
    service: Service,
    turn: u64,
    loaded: bool,
    entries: HashMap<String, Entry>,
    natives: Vec<native::Row>,
    /// What the user chose and Windows has not confirmed yet, by row.
    pending: HashMap<String, Val>,
    errors: HashMap<String, String>,
    hits: Option<Arc<Vec<Hit>>>,
    search: Entity<InputState>,
    menu: Option<Menu>,
    trial: Option<Trial>,
    trials: u64,
    /// The setting a search result pointed at.
    mark: Option<String>,
    scroll_to_mark: bool,
    scroll: ScrollHandle,
    me: more::Me,
    wall: Option<PathBuf>,
    /// The display whose settings are shown.
    screen: Option<String>,
    /// Places of displays the user has not applied yet.
    places: HashMap<String, (i32, i32)>,
    drag: Option<parts::Drag>,
    fitted: Cell<(f32, f32, f32)>,
    /// The button that was clicked once and asks again.
    asked: Option<String>,
    status: Status,
    enter: Enter,
    births: Births,
    folds: Folds,
    mark_at: Cell<Mark>,
    /// The category that was just clicked.
    clicked: Option<(usize, Instant)>,
}

pub fn open_in_windows(uri: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows_core::{HSTRING, w};
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(uri), None, None, windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL) };
}

/// The place of a list's value among its choices: some handlers give the place, some the choice itself.
fn chosen(value: &Val, options: &[String]) -> Option<usize> {
    match value {
        Val::Int(n) => usize::try_from(*n).ok().filter(|n| *n < options.len()),
        Val::Text(t) => options.iter().position(|o| o == t),
        _ => None,
    }
}

fn number(v: &Val) -> Option<f64> {
    match v {
        Val::Int(n) => Some(*n as f64),
        Val::Num(n) => Some(*n),
        _ => None,
    }
}

fn like(old: &Val, n: f64) -> Val {
    if matches!(old, Val::Num(_)) { Val::Num(n) } else { Val::Int(n as i64) }
}

/// What Windows' handlers do to "the selected display". They choose it themselves, and not always the same one: with several displays such
/// a change could hit the wrong one, so it is made in Windows then.
fn one_display(id: &str) -> bool {
    const THEIRS: [&str; 14] = [
        "Orientation", "Scaling_ItemSizeOverride", "MainMonitor", "Duplicate", "AdvancedColorSupport", "AdvancedColorSupportAcm", "AdvancedColorSupportAutoHDR", "AdvancedColorBrightnessSlider",
        "AdvancedDisplaySettingsDynamicRefreshRate", "AdvancedDisplaySettingsMonitorSpecialization", "ColorProfile", "ColorProfileSetting", "IsStereoEnabled", "UseDolbyVision",
    ];
    id.strip_prefix("SystemSettings_Display_").is_some_and(|x| THEIRS.contains(&x))
}

/// The devices of the sound page come right under the volume.
const DEVICES: &str = "SystemSettings_Audio_OutputList";

fn is_device(id: &str) -> bool {
    id == DEVICES || id == "SystemSettings_Audio_InputList"
}

/// Shown by our own rows already, or on a page it has nothing to do with.
fn out_of_place(id: &str) -> bool {
    // (headings and links around what the power page shows anyway)
    if id.strip_prefix("SystemSettings_PowerAndBattery_").is_some_and(|x| matches!(x, "BatterySaver" | "EnergySaver" | "PowerActions" | "PowerTimeouts")) {
        return true;
    }
    // (Windows' own lists of the drives, which come later than the page: live.rs shows them)
    if matches!(id, "SystemSettings_StorageSense_VolumeInfoList" | "SystemSettings_StorageSense_SystemDrive" | "SystemSettings_Storage_Disks_Collection") {
        return true;
    }
    // (a switch of the context menu that Windows has no word for either)
    matches!(id, "SystemSettings_CM_AL" | "SystemSettings_EnergySaving_HeroControl_Title" | "SystemSettings_Vpn_Roaming_Slider" | "SystemSettings_Personalize_Background_History" | "SystemSettings_Personalize_Color_RecentColors")
}

fn for_battery(id: &str) -> bool {
    let Some(x) = id.strip_prefix("SystemSettings_") else { return false };
    ["BatterySaver_", "Battery_", "EmissionMonitor_", "PowerAndBattery_BatteryPercentage", "PowerAndBattery_SmartCharging", "PowerAndBattery_CleanEnergy", "PowerActions_Lid"].iter().any(|b| x.starts_with(b)) || x.ends_with("_DC") || x.ends_with("_DC2")
}

impl Main {
    pub fn new(start: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        cx.spawn(async move |this, cx| {
            while let Some(e) = rx.next().await {
                // (what came meanwhile goes with it: one redraw for all)
                let mut all = vec![e];
                while let Ok(e) = rx.try_recv() {
                    all.push(e);
                }
                if this.update(cx, |m, cx| m.take(all, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Find a setting", "Einstellung suchen")));
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        cx.observe_window_appearance(window, |_, _, cx| {
            prefs::apply_theme(cx);
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |m, window, cx| {
            m.service.awake.store(window.is_window_active(), Ordering::Relaxed);
            cx.notify();
        })
        .detach();
        let mut m = Main {
            glass: Glass::default(),
            at: At::Home,
            back: Vec::new(),
            service: Service::start(tx),
            turn: 0,
            loaded: false,
            entries: HashMap::new(),
            natives: Vec::new(),
            pending: HashMap::new(),
            errors: HashMap::new(),
            hits: None,
            search,
            menu: None,
            trial: None,
            trials: 0,
            mark: None,
            scroll_to_mark: false,
            scroll: ScrollHandle::new(),
            me: more::Me { name: std::env::var("USERNAME").unwrap_or_default(), ..Default::default() },
            wall: more::wallpaper(),
            screen: None,
            places: HashMap::new(),
            drag: None,
            fitted: Cell::new((1., 0., 0.)),
            asked: None,
            status: Status::default(),
            enter: Enter::still(),
            births: Births::default(),
            folds: Folds::default(),
            mark_at: Cell::new(Mark::new()),
            clicked: None,
        };
        match start.as_deref() {
            Some("appearance") => m.show(At::Look, From::Below, cx),
            Some(s) => {
                if let Some((c, p)) = layout::find(s) {
                    m.show(At::Page(c, p), From::Below, cx);
                } else if let Some(c) = layout::category(s) {
                    m.show(At::Cat(c), From::Below, cx);
                }
            }
            None => {}
        }
        m
    }

    fn take(&mut self, all: Vec<Event>, cx: &mut Context<Self>) {
        for e in all {
            match e {
                Event::Entry(n, e) if n == self.turn => {
                    if self.pending.get(&e.r.id).is_some_and(|v| *v == e.r.value) {
                        self.pending.remove(&e.r.id);
                    }
                    self.births.add(&e.r.id);
                    self.entries.insert(e.r.id.clone(), *e);
                }
                Event::Native(n, rows) if n == self.turn => {
                    if let Some(w) = rows.iter().find_map(|r| r.picture.clone()) {
                        self.wall = Some(w);
                    }
                    self.births.add("native");
                    self.natives = rows;
                }
                Event::Loaded(n) if n == self.turn => self.loaded = true,
                Event::Written { key, error } => {
                    // (after a refusal the switch goes back to what Windows has)
                    if let (Some(v), None) = (self.pending.remove(&key), &error) {
                        self.switched(&key, &v);
                    }
                    if error.is_some() && self.trial.as_ref().is_some_and(|t| t.key == key) {
                        self.trial = None;
                    }
                    match error {
                        Some(e) => drop(self.errors.insert(key, e)),
                        None => drop(self.errors.remove(&key)),
                    }
                }
                Event::Words(Some(h)) => self.hits = Some(h),
                Event::Me(me) => self.me = me,
                Event::Status(s) => self.status = *s,
                _ => {}
            }
        }
        cx.notify();
    }

    fn show(&mut self, at: At, from: From, cx: &mut Context<Self>) {
        popup::close(cx);
        self.at = at;
        self.enter = Enter::now(from);
        self.births.clear();
        self.folds.clear();
        let looks = match at {
            At::Page(c, p) => is_update(&cats()[c].pages[p]) || cats()[c].pages[p].uri.ends_with(":bluetooth"),
            At::Look => false,
            _ => true,
        };
        self.service.overview.store(looks, Ordering::Relaxed);
        self.menu = None;
        self.mark = None;
        self.loaded = false;
        self.entries.clear();
        self.natives.clear();
        self.pending.clear();
        self.errors.clear();
        self.places.clear();
        self.drag = None;
        self.asked = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        let page = match at {
            At::Page(c, p) => Some(&cats()[c].pages[p]),
            _ => None,
        };
        self.turn = self.service.open(page);
        cx.notify();
    }

    fn go(&mut self, at: At, window: &mut Window, cx: &mut Context<Self>) {
        if at != self.at {
            self.back.push(self.at);
        }
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        // (deeper comes from the right, another category from below)
        let from = if matches!(at, At::Page(..)) { From::Right } else { From::Below };
        self.show(at, from, cx);
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(at) = self.back.pop() {
            self.show(at, From::Left, cx);
        }
    }

    fn set(&mut self, key: String, id: &str, child: Option<Child>, value: Val, cx: &mut Context<Self>) {
        self.errors.remove(&key);
        self.pending.insert(key.clone(), value.clone());
        self.service.set(key, id, child, value);
        cx.notify();
    }

    // ------------------------------------------------------------ the parts

    fn nav(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let here = match self.at {
            At::Cat(c) | At::Page(c, _) => Some(c),
            At::Home | At::Look => None,
        };
        let (dark, clicked) = (p.dark, self.clicked);
        let entry = |id: usize, glyph: &str, title: String, on: bool, at: At, cx: &mut Context<Self>| {
            h_flex()
                .id(("nav", id))
                .relative()
                .h(px(36.))
                .px_3()
                .gap_3()
                .items_center()
                .flex_shrink_0()
                .map(|d| if p.liquid { d.rounded(px(liquid::LENS_RADIUS)) } else { d.rounded(theme::RADIUS_SM) })
                // over glass the engine puts a lens behind the chosen entry, and lets it glide to the next
                .when(on, |d| if p.liquid { d.child(liquid::lens(id as u64, dark)) } else { d.bg(p.selection) })
                .when(!on, |d| d.hover(|s| s.bg(p.hover)))
                .cursor_pointer()
                .tab_index(0)
                .when(on && !p.liquid && id == 99, |d| d.child(div().absolute().left_0().top(px(10.)).w(px(3.)).h(px(motion::MARK)).rounded_full().bg(p.accent)))
                .child({
                    let (scale, moves) = motion::dip(clicked.filter(|c| c.0 == id).map(|c| c.1));
                    let mark = match id {
                        99 => icon(glyph).size(px(18.)).text_color(if on { p.accent } else { p.text }).into_any_element(),
                        _ => img(pictures::of(if id == 98 { pictures::HOME } else { id })).size(px(20. * scale)).into_any_element(),
                    };
                    h_flex().relative().size(px(20.)).flex_shrink_0().items_center().justify_center().child(liquid::next_frame(moves)).child(mark)
                })
                .child(div().flex_1().min_w_0().text_sm().overflow_hidden().text_ellipsis().whitespace_nowrap().child(title))
                .on_click(cx.listener(move |m, _, w, cx| {
                    m.clicked = liquid::animations().then(|| (id, Instant::now()));
                    m.go(at, w, cx)
                }))
        };
        let mut list = v_flex().id("nav-list").relative().flex_1().min_h_0().overflow_y_scroll().gap_0p5().child(entry(98, "house", tr("Home", "Startseite").into(), self.at == At::Home, At::Home, cx));
        for (i, c) in cats().iter().enumerate() {
            list = list.child(entry(i, &c.icon, c.title(), here == Some(i), At::Cat(i), cx));
        }
        // the mark of the chosen one runs to the next (rows of 36 with 2 between them)
        let mut mark = self.mark_at.get();
        let row = if self.at == At::Home { Some(0) } else { here.map(|c| c + 1) };
        if let (Some(n), false) = (row, p.liquid) {
            let (top, h, moves) = mark.aim(n as f32 * 38. + 10., Instant::now(), liquid::animations());
            list = list.child(div().absolute().left_0().top(px(top)).w(px(3.)).h(px(h)).rounded_full().bg(p.accent).child(liquid::next_frame(moves)));
        } else {
            mark.forget();
        }
        self.mark_at.set(mark);
        v_flex()
            .w(px(252.))
            .h_full()
            .flex_shrink_0()
            .px_3()
            .pb_3()
            .child(self.account_card(p, cx))
            .child(
                h_flex()
                    .h(px(34.))
                    .mb_3()
                    .px_3()
                    .gap_1()
                    .items_center()
                    .bg(p.field())
                    .map(|d| if p.liquid { d.rounded_full() } else { d.rounded(theme::RADIUS_SM).border_1().border_color(p.border) })
                    .child(icon("search").size(px(14.)).flex_shrink_0().text_color(p.text_secondary))
                    .child(Input::new(&self.search).appearance(false).cleanable(true)),
            )
            .child(list)
            .child(div().h(px(1.)).my_2().bg(p.divider))
            .child(entry(99, "blend", tr("Appearance of this app", "Aussehen dieser App").into(), self.at == At::Look, At::Look, cx))
            .into_any_element()
    }

    fn head(&self, p: &Palette, path: Option<(String, usize)>, title: String, uri: Option<&'static str>, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .w_full()
            .pb_3()
            .gap_2()
            .items_center()
            .text_size(px(26.))
            .font_weight(FontWeight::SEMIBOLD)
            .children(path.map(|(name, cat)| {
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .id("path")
                            .text_color(p.text_secondary)
                            .hover(|s| s.text_color(p.text))
                            .cursor_pointer()
                            .child(name)
                            .on_click(cx.listener(move |m, _, w, cx| m.go(At::Cat(cat), w, cx))),
                    )
                    .child(icon("chevron-right").size(px(16.)).text_color(p.text_tertiary))
            }))
            .child(div().flex_1().min_w_0().child(title))
            .children(uri.map(|u| {
                div().text_sm().font_weight(FontWeight::NORMAL).child(kit::button("in-windows", p, Some("external-link"), tr("Open in Windows", "In Windows öffnen"), move |_, _| open_in_windows(u)))
            }))
            .into_any_element()
    }

    fn category(&self, p: &Palette, c: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let cat = &cats()[c];
        let mut out = vec![self.head(p, None, cat.title(), None, cx)];
        out.extend(self.category_head(p, c, cx));
        for (i, page) in cat.pages.iter().enumerate().filter(|x| !self.status.hides(&x.1.uri)) {
            out.push(self.page_card(p, i, &page.icon, page.title(), words::ready(&page.about()).filter(|s| *s != page.title()), At::Page(c, i), None, cx));
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn page_card(&self, p: &Palette, id: usize, glyph: &str, title: String, sub: Option<String>, at: At, mark: Option<&'static str>, cx: &mut Context<Self>) -> AnyElement {
        let group: SharedString = format!("card-{id}").into();
        let arrow = div().id("arrow").relative().child(icon("chevron-right").size(px(16.)).text_color(p.text_secondary)).group_active(group.clone(), |s| s.left(px(3.)));
        let (switch, key) = match at {
            At::Page(c, n) if mark.is_none() => self.card_switch(p, &cats()[c].pages[n].uri, cx).unzip(),
            _ => (None, None),
        };
        let arrow = h_flex().gap_4().items_center().children(switch).child(arrow).into_any_element();
        kit::shell(p)
            .id(("card", id))
            .group(group)
            .cursor_pointer()
            .tab_index(0)
            .hover(|s| s.bg(p.pressed))
            .child(kit::row(p, Some(glyph), &title, sub.as_deref(), Some(arrow)))
            .children(key.and_then(|k| self.trouble(p, k, "ms-settings:network")))
            .on_click(cx.listener(move |m, _, w, cx| {
                m.go(at, w, cx);
                m.mark = mark.map(str::to_string);
                m.scroll_to_mark = mark.is_some();
            }))
            .into_any_element()
    }

    fn results(&self, p: &Palette, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![self.head(p, None, tr("Search", "Suche").into(), None, cx)];
        let Some(hits) = &self.hits else {
            out.push(kit::note(p, "loader-circle", tr("Collecting Windows' words for the search (only the first time)…", "Die Suchbegriffe von Windows werden gesammelt (nur beim ersten Mal)…"), p.text_secondary));
            return out;
        };
        let found = service::search(hits, query);
        if found.is_empty() {
            out.push(kit::note(p, "search-x", tr("Nothing found.", "Nichts gefunden."), p.text_secondary));
        }
        for (i, h) in found.into_iter().enumerate() {
            let (cat, page) = (&cats()[h.cat], &cats()[h.cat].pages[h.page]);
            let sub = if h.id.is_empty() { cat.title() } else { format!("{} › {}", cat.title(), page.title()) };
            out.push(self.page_card(p, i, &page.icon, h.title.clone(), Some(sub), At::Page(h.cat, h.page), (!h.id.is_empty()).then_some(h.id), cx));
        }
        out
    }

    fn page(&mut self, p: &Palette, c: usize, n: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let page: &'static Page = &cats()[c].pages[n];
        let mut out = vec![self.head(p, Some((cats()[c].title(), c)), page.title(), Some(&page.uri), cx)];
        if is_update(page) {
            out.push(self.update_head(p, cx));
        }
        if page.uri.ends_with(":bluetooth")
            && let Some((control, key)) = self.card_switch(p, &page.uri, cx)
        {
            out.push(kit::shell(p).child(kit::row(p, Some("bluetooth"), "Bluetooth", None, Some(control))).children(self.trouble(p, key, &page.uri)).into_any_element());
        }
        if page.lock {
            out.push(kit::note(p, "shield", tr("This page is only shown here. Change it in Windows' own page.", "Diese Seite wird hier nur angezeigt. Ändern geht auf der Windows-Seite."), p.accent));
        }
        let (mut group, mut had, mut links) = (Some(String::new()), HashSet::new(), Vec::new());
        let mut marked = None;
        out.extend(self.native_part(p, page, false, cx));
        // named groups come first, long lists last
        let mut rows: Vec<&'static Row> = page.settings.iter().collect();
        let mains = more::no_battery();
        rows.sort_by_key(|r| (!is_device(&r.id), self.entries.get(&r.id).is_some_and(|e| e.r.kind == Kind::Collection), r.g.is_none()));
        for row in rows {
            let Some(e) = self.entries.get(&row.id).filter(|e| e.r.applicable) else { continue };
            let Some(title) = e.title.clone() else { continue };
            // (screens.rs does these for each display)
            if page.native == "display" && one_display(&row.id) || out_of_place(&row.id) || mains && for_battery(&row.id) {
                continue;
            }
            if matches!(e.r.kind, Kind::Action | Kind::Custom) {
                if had.insert((title.clone(), true)) {
                    links.push((title, e.sub.clone()));
                }
                continue;
            }
            // (Windows keeps older makes of the same setting beside the new one)
            // (on mains and on battery have the same names, in groups of their own)
            let twice = if page.uri.ends_with("powersleep") { format!("{title}/{}", row.g.as_deref().unwrap_or_default()) } else { title.clone() };
            if had.contains(&(twice.clone(), false)) {
                continue;
            }
            let Some(el) = self.setting(p, page, row, e, &title, cx) else { continue };
            had.insert((twice, false));
            let g = if is_device(&row.id) { Some(DEVICES.to_string()) } else { row.g.clone() };
            if g != group {
                group = g;
                match group.as_deref().map(|g| if g == DEVICES { Some(tr("Devices", "Geräte").to_string()) } else { words::ready(g) }.filter(|g| *g != page.title())) {
                    Some(Some(g)) => out.push(kit::section(p, &g)),
                    // (what belongs to no group, after one that has a name)
                    _ if out.len() > 1 + page.lock as usize => out.push(kit::section(p, tr("More", "Weitere"))),
                    _ => {}
                }
            }
            if self.mark.as_ref() == Some(&row.id) {
                marked = Some(out.len());
            }
            out.push(el);
        }
        out.extend(self.native_part(p, page, true, cx));
        if !links.is_empty() {
            out.push(kit::section(p, tr("More in Windows", "Mehr in Windows")));
            let uri: &'static str = &page.uri;
            let rows = links.into_iter().enumerate().map(|(i, (title, sub))| {
                let go = icon("external-link").size(px(14.)).text_color(p.text_secondary).into_any_element();
                div()
                    .id(("link", i))
                    .when(i > 0, |d| d.border_t_1().border_color(p.divider))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.hover))
                    .child(kit::row(p, None, &title, sub.as_deref(), Some(go)))
                    .on_click(move |_, _, _| open_in_windows(uri))
            });
            out.push(kit::shell(p).overflow_hidden().children(rows).into_any_element());
        }
        if !self.loaded {
            out.push(kit::note(p, "loader-circle", tr("Reading from Windows…", "Wird aus Windows gelesen…"), p.text_secondary));
        } else if out.len() < 2 + page.lock as usize {
            out.push(kit::note(p, "info", tr("There is nothing to set here on this PC.", "Auf diesem PC gibt es hier nichts einzustellen."), p.text_secondary));
        }
        if self.scroll_to_mark && self.loaded {
            self.scroll_to_mark = false;
            if let Some(i) = marked {
                self.scroll.scroll_to_item(i);
            }
        }
        out
    }

    /// One setting as a card; `None` when it has nothing to show.
    fn setting(&self, p: &Palette, page: &'static Page, row: &'static Row, e: &Entry, title: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id: &'static str = &row.id;
        let value = self.pending.get(id).unwrap_or(&e.r.value);
        let can = e.r.enabled && !e.r.policy && !page.lock && !row.x;
        let text = |s: &str| div().text_sm().text_color(p.text_secondary).max_w(px(420.)).whitespace_normal().child(s.to_string()).into_any_element();
        let uri: &'static str = &page.uri;
        let link = || kit::button(id, p, Some("external-link"), tr("Open", "Öffnen"), move |_, _| open_in_windows(uri));
        let mut below = Vec::new();
        let control = match (e.r.kind, value) {
            (Kind::List, v) if id == parts::COLORS_ID => {
                below.push(self.swatches(p, if let Val::Int(n) = v { Some(*n) } else { None }, can, cx));
                None
            }
            (Kind::Bool, Val::Bool(on)) => {
                let on = *on;
                let this = cx.entity();
                Some(kit::switch(id, p, on, can, move |_, cx| this.update(cx, |m, cx| m.set(id.into(), id, None, Val::Bool(!on), cx))))
            }
            (Kind::List, v) if !e.options.is_empty() && e.options.iter().all(|o| !o.is_empty()) && matches!(v, Val::Int(_) | Val::Text(_)) => {
                let now = chosen(v, &e.r.options);
                let label = now.map(|n| e.options[n].clone()).or_else(|| if let Val::Text(t) = v { words::from_handler(t) } else { None }).unwrap_or_else(|| "–".into());
                let (options, raw, by_place) = (e.options.clone(), e.r.options.clone(), matches!(v, Val::Int(_)));
                Some(self.choice(p, id, &label, can, options, now, cx, move |m, n, _, cx| {
                    let v = if by_place { Val::Int(n as i64) } else { Val::Text(raw[n].clone()) };
                    m.set(id.into(), id, None, v, cx);
                }))
            }
            (Kind::Range, v) if e.r.range.is_some() && number(v).is_some() && !row.x => {
                let ((min, max), n) = (e.r.range?, number(v)?);
                let old = e.r.value.clone();
                if !e.options.is_empty() && e.options.len() as f64 == max - min + 1. {
                    Some(self.choice(p, id, &e.options[(n - min) as usize], can, e.options.clone(), Some((n - min) as usize), cx, move |m, i, _, cx| m.set(id.into(), id, None, like(&old, min + i as f64), cx)))
                } else {
                    let this = cx.entity();
                    Some(kit::slider(id.into(), p, Slide { min, max, value: n, enabled: can }, move |v, done, _, cx| {
                        let v = like(&old, v);
                        this.update(cx, |m, cx| {
                            if done {
                                m.set(id.into(), id, None, v, cx);
                            } else {
                                m.pending.insert(id.into(), v);
                                cx.notify();
                            }
                        })
                    }))
                }
            }
            (Kind::List | Kind::Range, _) => Some(link()),
            (Kind::Labeled | Kind::Text, Val::Text(t)) if !t.trim().is_empty() => Some(text(&words::from_handler(t)?)),
            (Kind::Labeled | Kind::Text, Val::Int(n)) => Some(text(&n.to_string())),
            (Kind::Display, _) => return Some(kit::note(p, "info", title, p.text_secondary)),
            (Kind::Collection, Val::List(l)) => {
                let list = self.children(p, id, can, l, &e.children, cx);
                if list.is_empty() {
                    return None;
                }
                Some(self.folded(p, id, list, &mut below, cx))
            }
            _ => return None,
        };
        let policy = e.r.policy.then(|| kit::note(p, "building-2", tr("Set by your organisation.", "Wird von deiner Organisation verwaltet."), p.text_secondary));
        let marked = self.mark.as_deref() == Some(id);
        Some(
            kit::shell(p)
                .opacity(self.births.solid(id))
                .when(marked, |d| d.border_color(p.accent))
                .child(kit::row(p, Some(&page.icon), title, e.sub.as_deref(), control))
                .children(below)
                .children(policy)
                .children(self.trouble(p, id, uri))
                .into_any_element(),
        )
    }

    /// A list that folds: the arrow for its card, the visible part goes to `below`.
    fn folded(&self, p: &Palette, id: &'static str, list: Vec<AnyElement>, below: &mut Vec<AnyElement>, cx: &mut Context<Self>) -> AnyElement {
        const FEW: usize = 8;
        let n = list.len();
        let s = self.folds.at(id, n <= FEW);
        let whole = s.height.clone();
        if s.at > 0. {
            let inner = v_flex().w_full().flex_shrink_0().relative().child(canvas(move |b, _, _| whole.set(f32::from(b.size.height)), |_, _, _, _| {}).absolute().top_0().left_0().size_full()).children(list);
            // (never drawn before: about the height of its rows)
            let h = if s.height.get() > 1. { s.height.get() } else { n as f32 * 49. };
            below.push(v_flex().w_full().when(s.at < 1., |d| d.h(px(h * s.at)).overflow_hidden()).opacity(s.at).child(inner).into_any_element());
        }
        h_flex()
            .id(SharedString::from(format!("fold-{id}")))
            .relative()
            .h(px(32.))
            .px_3()
            .gap_2()
            .items_center()
            .rounded(theme::RADIUS_SM)
            .cursor_pointer()
            .tab_index(0)
            .hover(|x| x.bg(p.hover))
            .child(liquid::next_frame(s.moves))
            .child(div().text_sm().text_color(p.text_secondary).child(n.to_string()))
            .child(icon("chevron-down").size(px(16.)).text_color(p.text_secondary).rotate(radians(s.at * std::f32::consts::PI)))
            .on_click(cx.listener(move |m, _, _, cx| {
                m.folds.flip(id);
                cx.notify();
            }))
            .into_any_element()
    }

    /// Why a change did not go through, with the way to Windows' own page.
    fn trouble(&self, p: &Palette, key: &str, uri: &'static str) -> Option<AnyElement> {
        let why = self.errors.get(key)?;
        let go = kit::button(SharedString::from(format!("fix-{key}")), p, Some("external-link"), tr("Open in Windows", "In Windows öffnen"), move |_, _| open_in_windows(uri));
        let what = tr("Windows did not take this change here", "Windows hat die Änderung hier nicht angenommen");
        Some(
            h_flex()
                .px_4()
                .pb_3()
                .gap_3()
                .items_center()
                .child(icon("triangle-alert").size(px(16.)).flex_shrink_0().text_color(p.danger))
                .child(div().flex_1().min_w_0().text_xs().text_color(p.danger).child(format!("{what}: {why}")))
                .child(go)
                .into_any_element(),
        )
    }

    /// The entries of a collection that have a name.
    fn children(&self, p: &Palette, id: &'static str, can: bool, list: &[Val], names: &[Option<String>], cx: &mut Context<Self>) -> Vec<AnyElement> {
        const MOST: usize = 150;
        let mut out = Vec::new();
        for (i, (v, name)) in list.iter().zip(names).enumerate() {
            let (Val::Item(r), Some(name)) = (v, name) else { continue };
            if !r.applicable || out.len() >= MOST {
                continue;
            }
            let key = format!("{id}/{i}");
            let control = match self.pending.get(&key).unwrap_or(&r.value) {
                Val::Bool(on) => {
                    let (on, this, k) = (*on, cx.entity(), key.clone());
                    let child = Child { at: i as u32, id: r.id.clone(), description: r.description.clone() };
                    // (only a real switch is written; a group of switches shows its state)
                    let can = can && r.enabled && !r.policy && r.kind == Kind::Bool;
                    Some(kit::switch(SharedString::from(key.clone()), p, on, can, move |_, cx| this.update(cx, |m, cx| m.set(k.clone(), id, Some(child.clone()), Val::Bool(!on), cx))))
                }
                Val::Text(t) => words::from_handler(t).map(|t| div().text_sm().text_color(p.text_secondary).max_w(px(420.)).child(t).into_any_element()),
                _ => None,
            };
            out.push(div().border_t_1().border_color(p.divider).child(kit::row(p, None, name.trim_end_matches(':'), None, control)).children(self.trouble(p, &key, "ms-settings:")).into_any_element());
        }
        out
    }

    fn native_row(&self, p: &Palette, i: usize, first: bool, r: &native::Row, cx: &mut Context<Self>) -> AnyElement {
        // (without the words that change; two apps may share a name)
        let key = match &r.place {
            Some(place) => format!("native/{place:?}"),
            None => format!("native/{}{}", r.of.as_deref().unwrap_or_default(), r.title),
        };
        let (this, place, k) = (cx.entity(), r.place.clone(), key.clone());
        let control = if let (Some(label), Some(place)) = (&r.run, place.clone()) {
            let (asks, sure) = (r.ask, self.asked.as_ref() == Some(&key));
            let label = if sure { tr("Really? Click again", "Wirklich? Nochmal klicken") } else { label };
            Some(kit::button(("run", i), p, None, label, move |_, cx| {
                this.update(cx, |m, cx| {
                    if asks && !sure {
                        m.asked = Some(k.clone());
                        cx.notify();
                    } else {
                        m.asked = None;
                        m.set_native(k.clone(), place.clone(), Val::None, cx);
                    }
                })
            }))
        } else if let Some(pick) = &r.pick {
            let label = pick.now.map_or("–", |n| &pick.options[n].0);
            let places: Vec<Place> = pick.options.iter().map(|o| o.1.clone()).collect();
            Some(self.choice(p, ("pick", i), label, true, pick.options.iter().map(|o| o.0.clone()).collect(), pick.now, cx, move |m, n, _, cx| m.set_native(k.clone(), places[n].clone(), Val::None, cx)))
        } else if let (Some(level), Some(place)) = (r.level, place.clone()) {
            let value = self.pending.get(&key).and_then(number).unwrap_or(level);
            Some(kit::slider(key.clone().into(), p, Slide { min: 0., max: 100., value, enabled: true }, move |v, done, _, cx| {
                this.update(cx, |m, cx| {
                    if done {
                        m.set_native(k.clone(), place.clone(), Val::Int(v as i64), cx);
                    } else {
                        m.pending.insert(k.clone(), Val::Int(v as i64));
                        cx.notify();
                    }
                })
            }))
        } else {
            r.on.map(|on| {
                let on = if let Some(Val::Bool(b)) = self.pending.get(&key) { *b } else { on };
                kit::switch(("native", i), p, on, place.is_some(), move |_, cx| {
                    this.update(cx, |m, cx| {
                        if let Some(place) = place.clone() {
                            m.set_native(k.clone(), place, Val::Bool(!on), cx);
                        }
                    })
                })
            })
        };
        let sub = Some(r.sub.as_str()).filter(|s| !s.is_empty());
        div()
            .when(!first, |d| d.border_t_1().border_color(p.divider))
            .child(kit::row(p, None, &r.title, sub, control))
            .children(r.bar.map(|b| {
                let full = if b > 0.9 { p.danger } else { p.accent };
                div().px_4().pb_3().child(div().w_full().h(px(5.)).rounded_full().bg(p.pressed).child(div().h_full().rounded_full().bg(full).w(relative(b.clamp(0.01, 1.)))))
            }))
            .children(r.picture.as_ref().map(|f| Self::preview(p, f)))
            .when(!r.pictures.is_empty(), |d| d.child(self.pictures(p, &r.pictures, cx)))
            .children(self.trouble(p, &key, "ms-settings:"))
            .into_any_element()
    }

    fn set_native(&mut self, key: String, place: Place, value: Val, cx: &mut Context<Self>) {
        self.errors.remove(&key);
        if place == Place::BrowseWallpaper {
            return self.browse_wallpaper(cx);
        }
        if value != Val::None {
            self.pending.insert(key.clone(), value.clone());
        }
        match place {
            _ if place.on_trial() => {
                self.places.clear();
                self.ask_to_keep(key.clone(), cx);
            }
            Place::KeepMode | Place::RevertMode => self.trial = None,
            _ => {}
        }
        self.service.set_native(key, place, value);
        cx.notify();
    }

    /// A display mode that shows nothing must go away by itself.
    fn ask_to_keep(&mut self, key: String, cx: &mut Context<Self>) {
        self.trial = Some(Trial { key: key.clone(), left: 15 });
        self.trials += 1;
        let mine = self.trials;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                let go_on = this.update(cx, |m, cx| {
                    let Some(t) = m.trial.as_mut().filter(|_| m.trials == mine) else { return false };
                    t.left -= 1;
                    let over = t.left == 0;
                    if over {
                        m.set_native("trial".into(), Place::RevertMode, Val::None, cx);
                    }
                    cx.notify();
                    !over
                });
                if !go_on.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    fn trial_bar(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = self.trial.as_ref()?;
        let answer = |id: &'static str, words: &str, place: Place, cx: &mut Context<Self>| {
            let this = cx.entity();
            kit::button(id, p, None, words, move |_, cx| this.update(cx, |m, cx| m.set_native("trial".into(), place.clone(), Val::None, cx)))
        };
        let words = format!("{} ({} s)", tr("Keep these display settings?", "Diese Anzeigeeinstellungen behalten?"), t.left);
        let bar = h_flex()
            .occlude()
            .px_4()
            .py_3()
            .gap_3()
            .items_center()
            .rounded(theme::RADIUS)
            .bg(p.card_bg)
            .border_1()
            .border_color(p.accent)
            .shadow_lg()
            .child(div().text_sm().child(words))
            .child(answer("keep", tr("Keep", "Behalten"), Place::KeepMode, cx))
            .child(answer("revert", tr("Revert", "Zurücksetzen"), Place::RevertMode, cx));
        Some(deferred(h_flex().absolute().left_0().right_0().bottom(px(24.)).justify_center().child(bar)).with_priority(2).into_any_element())
    }

    /// A field with choices; `choose` gets the place of the chosen one.
    #[allow(clippy::too_many_arguments)]
    fn choice(&self, p: &Palette, id: impl Into<ElementId>, label: &str, can: bool, options: Vec<String>, now: Option<usize>, cx: &mut Context<Self>, choose: impl Fn(&mut Main, usize, &mut Window, &mut Context<Main>) + 'static) -> AnyElement {
        let (this, choose): (_, Choose) = (cx.entity(), Rc::new(choose));
        let glass = p.liquid;
        kit::field(id, p, label, can, move |field, window, cx| {
            if glass {
                let (this, choose) = (this.clone(), choose.clone());
                return popup::open(field, options.clone(), now, window, cx, move |n, w, cx| this.update(cx, |m, cx| choose(m, n, w, cx)));
            }
            this.update(cx, |m, cx| {
                m.menu = Some(Menu { field, options: options.clone(), now, choose: choose.clone() });
                cx.notify();
            })
        })
    }

    fn menu(&self, p: &Palette, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = self.menu.as_ref()?;
        let longest = m.options.iter().map(|o| o.chars().count()).max().unwrap_or(0) as f32;
        let field = f32::from(m.field.size.width);
        let w = (longest * 7.4 + 56.).clamp(field, field.max(440.));
        let h = (m.options.len() as f32 * 34. + 10.).min(380.);
        let below = f32::from(m.field.bottom()) + 4.;
        let y = if below + h < f32::from(window.viewport_size().height) - 8. { below } else { (f32::from(m.field.top()) - 4. - h).max(8.) };
        let x = f32::from(m.field.right()) - w;
        let list = m.options.iter().enumerate().map(|(i, o)| {
            let (on, choose) = (m.now == Some(i), m.choose.clone());
            h_flex()
                .id(("choice", i))
                .min_h(px(34.))
                .px_3()
                .gap_2()
                .items_center()
                .flex_shrink_0()
                .rounded(theme::RADIUS_SM)
                .text_sm()
                .cursor_pointer()
                .hover(|s| s.bg(p.pressed))
                .child(div().w(px(16.)).flex_shrink_0().when(on, |d| d.child(icon("check").size(px(14.)).text_color(p.accent))))
                .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(o.clone()))
                .on_click(cx.listener(move |m, _, w, cx| {
                    m.menu = None;
                    if !on {
                        choose(m, i, w, cx);
                    }
                    cx.notify();
                }))
        });
        let list = v_flex()
            .id("menu")
            .occlude()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .max_h(px(380.))
            .p(px(4.))
            .overflow_y_scroll()
            .rounded(theme::RADIUS)
            .bg(p.card_bg)
            .border_1()
            .border_color(p.border)
            .shadow_lg()
            .children(list)
            .on_mouse_down_out(cx.listener(|m, _, _, cx| {
                m.menu = None;
                cx.notify();
            }));
        Some(deferred(div().absolute().top_0().left_0().size_full().occlude().child(list)).with_priority(1).into_any_element())
    }

    /// The app's own look.
    fn look(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = prefs::get();
        let mut out = vec![self.head(p, None, tr("Appearance of this app", "Aussehen dieser App").into(), None, cx)];
        let tones = [(Tone::System, tr("As in Windows", "Wie in Windows")), (Tone::Light, tr("Light", "Hell")), (Tone::Dark, tr("Dark", "Dunkel")), (Tone::Black, tr("Black (OLED)", "Schwarz (OLED)"))];
        let materials = [(Material::Glass, "HyperGlass"), (Material::Mica, "Mica"), (Material::MicaAlt, "Mica Alt"), (Material::Solid, tr("Solid", "Einfarbig"))];
        let langs = [(Lang::System, tr("As in Windows", "Wie in Windows")), (Lang::English, "English"), (Lang::German, "Deutsch")];
        let card = |glyph: &str, title: &str, sub: Option<&str>, control: AnyElement| kit::shell(p).child(kit::row(p, Some(glyph), title, sub, Some(control))).into_any_element();
        let now = tones.iter().position(|t| t.0 == s.tone).unwrap_or(0);
        let c = self.choice(p, "tone", tones[now].1, true, tones.iter().map(|t| t.1.into()).collect(), Some(now), cx, move |_, n, _, cx| {
            prefs::update(true, |s| s.tone = tones[n].0);
            prefs::apply_theme(cx);
        });
        out.push(card("sun-moon", tr("Theme", "Design"), None, c));
        let now = materials.iter().position(|t| t.0 == s.material).unwrap_or(0);
        let c = self.choice(p, "material", materials[now].1, true, materials.iter().map(|t| t.1.into()).collect(), Some(now), cx, move |_, n, _, _| prefs::update(true, |s| s.material = materials[n].0));
        out.push(card("layers", tr("Window material", "Fenstermaterial"), Some(tr("HyperGlass bends and frosts what is behind the window", "HyperGlass bricht und mattiert das Bild hinter dem Fenster")), c));
        if let Some(why) = &self.glass.failed {
            out.push(kit::note(p, "triangle-alert", &format!("{}: {why}", tr("The glass could not be shown, Mica is used", "Das Glas konnte nicht angezeigt werden, Mica wird benutzt")), p.danger));
        }
        if s.tone == Tone::Black && s.material != Material::Solid {
            out.push(kit::note(p, "info", tr("The black theme is opaque: no material shows through.", "Das schwarze Design ist deckend: Kein Material scheint durch."), p.text_secondary));
        }
        if s.material == Material::Glass {
            out.push(kit::section(p, "HyperGlass"));
            type Pick = fn(&mut prefs::Prefs) -> &mut u8;
            let all: [(&'static str, &str, &str, &str, Pick); 5] = [
                ("frost", "droplets", tr("Frost", "Unschärfe"), tr("How blurred the picture behind the glass is", "Wie unscharf das Bild hinter dem Glas ist"), |s| &mut s.frost),
                ("tint", "contrast", tr("Tint", "Tönung"), tr("How much of the theme's tone lies over it", "Wie stark der Ton des Designs darüber liegt"), |s| &mut s.tint),
                ("refraction", "waves-horizontal", tr("Edge refraction", "Kantenbrechung"), tr("How far the edges bend the picture", "Wie stark die Kanten das Bild brechen"), |s| &mut s.refraction),
                ("saturation", "palette", tr("Saturation", "Sättigung"), tr("How vivid the colours in the glass are", "Wie kräftig die Farben im Glas sind"), |s| &mut s.saturation),
                ("surface", "layers-2", tr("Surface veil", "Flächenschleier"), tr("The app's own surfaces over the glass; at 0 text can be hard to read", "Die Flächen der App über dem Glas. Bei 0 ist Text schwer lesbar."), |s| &mut s.surface),
            ];
            for (id, glyph, title, sub, pick) in all {
                let value = *pick(&mut s.clone()) as f64;
                let this = cx.entity();
                let c = kit::slider(id.into(), p, Slide { min: 0., max: 100., value, enabled: true }, move |v, done, _, cx| {
                    prefs::update(done, |s| *pick(s) = v as u8);
                    this.update(cx, |_, cx| cx.notify());
                });
                out.push(card(glyph, title, Some(sub), c));
            }
            let reset = kit::button("reset", p, Some("rotate-ccw"), tr("Reset", "Zurücksetzen"), {
                let this = cx.entity();
                move |_, cx| {
                    let d = prefs::Prefs::default();
                    prefs::update(true, |s| (s.frost, s.tint, s.refraction, s.saturation, s.surface) = (d.frost, d.tint, d.refraction, d.saturation, d.surface));
                    this.update(cx, |_, cx| cx.notify());
                }
            });
            out.push(h_flex().w_full().justify_end().child(reset).into_any_element());
        }
        out.push(kit::section(p, tr("General", "Allgemein")));
        let now = langs.iter().position(|t| t.0 == s.lang).unwrap_or(0);
        let c = self.choice(p, "lang", langs[now].1, true, langs.iter().map(|t| t.1.into()).collect(), Some(now), cx, move |_, n, _, _| prefs::update(true, |s| s.lang = langs[n].0));
        out.push(card("languages", tr("Language of this app", "Sprache dieser App"), Some(tr("The names of the settings always come in Windows' language", "Die Namen der Einstellungen kommen immer in der Sprache von Windows")), c));
        out.push(kit::section(p, tr("Instead of Windows' settings", "Statt der Windows-Einstellungen")));
        type Set = fn(bool) -> Result<(), String>;
        let all: [(&'static str, &str, &str, &str, bool, Set); 2] = [
            ("win-i", "keyboard", tr("Open with Win+I", "Mit Win+I öffnen"), tr("A small helper starts with Windows and looks for this key combination only", "Ein kleiner Helfer startet mit Windows und achtet nur auf diese Tastenkombination"), replace::hotkey_on(), replace::set_hotkey),
            ("in-start", "pin", tr("Show in the Start menu", "Im Startmenü anzeigen"), tr("To find it there and pin it", "Zum Suchen und Anheften"), replace::in_start(), replace::set_start),
        ];
        for (id, glyph, title, sub, on, set) in all {
            let this = cx.entity();
            let c = kit::switch(id, p, on, true, move |_, cx| {
                this.update(cx, |m, cx| {
                    match set(!on) {
                        Ok(()) => m.errors.remove(id),
                        Err(e) => m.errors.insert(id.into(), e),
                    };
                    cx.notify();
                })
            });
            out.push(kit::shell(p).child(kit::row(p, Some(glyph), title, Some(sub), Some(c))).children(self.trouble(p, id, "ms-settings:")).into_any_element());
        }
        out.push(kit::note(p, "info", tr("Links in other programs and the Settings button in the Start menu still open Windows' own app. Put this program in its final folder before you turn these on.", "Links in anderen Programmen und der Einstellungen-Knopf im Startmenü öffnen weiter die Windows-App. Leg dieses Programm in seinen endgültigen Ordner, bevor du das einschaltest."), p.text_secondary));
        out.push(kit::note(p, "info", concat!("RustySettings ", env!("CARGO_PKG_VERSION"), " · MIT · HyperGlass & look: rustyfiles (MIT)"), p.text_secondary));
        out
    }
}

fn is_update(p: &Page) -> bool {
    p.uri.trim_start_matches("ms-settings:") == "windowsupdate"
}

impl Render for Main {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Glass::follow(self, window, cx);
        let p = Palette::now(window, self.glass.shown);
        if !p.liquid {
            liquid::no_lens(crate::glass::hwnd_of(window));
        }
        let query = self.search.read(cx).value().trim().to_string();
        let body = match self.at {
            _ if !query.is_empty() => self.results(&p, &query, cx),
            At::Home => self.home(&p, cx),
            At::Cat(c) => self.category(&p, c, cx),
            At::Page(c, n) => self.page(&p, c, n, cx),
            At::Look => self.look(&p, cx),
        };
        let back = !self.back.is_empty();
        let (dx, dy, solid, moves) = self.enter.at(Instant::now());
        let moves = moves || self.births.moves();
        let title = h_flex()
            .h_full()
            .gap_2()
            .items_center()
            .child(
                h_flex()
                    .id("back")
                    .size(px(28.))
                    .items_center()
                    .justify_center()
                    .rounded(theme::RADIUS_SM)
                    .map(|d| match back {
                        true => d.cursor_pointer().hover(|s| s.bg(p.hover)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_click(cx.listener(|m, _, _, cx| m.go_back(cx))),
                        false => d.opacity(0.35),
                    })
                    .child(icon("arrow-left").size(px(16.)).text_color(p.text)),
            )
            .child(div().text_xs().text_color(p.text_secondary).child("RustySettings"));
        v_flex()
            .relative()
            .size_full()
            .bg(p.window_bg)
            .text_color(p.text)
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), cx.listener(|m, _, _, cx| m.go_back(cx)))
            .child(TitleBar::new().h(px(40.)).bg(transparent_black()).border_color(transparent_black()).child(title))
            .child(
                h_flex().flex_1().min_h_0().w_full().items_start().child(self.nav(&p, cx)).child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .child(liquid::next_frame(moves))
                        .bg(p.content_bg)
                        .rounded_tl(theme::RADIUS)
                        .border_t_1()
                        .border_l_1()
                        .border_color(p.border)
                        .child(
                            v_flex()
                                .id("page")
                                .relative()
                                .left(px(dx))
                                .top(px(dy))
                                .opacity(solid)
                                .size_full()
                                .overflow_y_scroll()
                                .on_scroll(|_, _, cx| popup::close(cx))
                                .track_scroll(&self.scroll)
                                .px_6()
                                .pt_5()
                                .pb_8()
                                .gap_1()
                                .items_center()
                                .children(body.into_iter().map(|b| div().w_full().max_w(px(1000.)).flex_shrink_0().child(b))),
                        )
                        .child(gpui_kit::component::scroll::Scrollbar::vertical(&self.scroll).id("bar")),
                ),
            )
            .children(self.menu(&p, window, cx))
            .children(self.trial_bar(&p, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Val, chosen, for_battery, like, one_display, out_of_place};

    #[test]
    fn lists_by_place_and_by_choice() {
        let o = ["A".to_string(), "B".to_string()];
        assert_eq!(chosen(&Val::Int(1), &o), Some(1));
        assert_eq!(chosen(&Val::Text("B".into()), &o), Some(1));
        assert_eq!((chosen(&Val::Int(5), &o), chosen(&Val::Int(-1), &o), chosen(&Val::Text("C".into()), &o)), (None, None, None));
    }

    #[test]
    fn settings_of_one_display() {
        assert!(one_display("SystemSettings_Display_Orientation") && !one_display("SystemSettings_Display_MultiDisplay_CursorDeadzoneJumping"));
    }

    #[test]
    fn battery_settings() {
        assert!(out_of_place("SystemSettings_StorageSense_VolumeInfoList") && !out_of_place("SystemSettings_StorageSense_Breakdown"));
        assert!(out_of_place("SystemSettings_PowerAndBattery_EnergySaver") && !out_of_place("SystemSettings_PowerAndBattery_EnergySaverAlwaysOn"));
        assert!(for_battery("SystemSettings_PowerTimeouts_Sleep_DC2") && for_battery("SystemSettings_PowerActions_Lid_AC"));
        assert!(!for_battery("SystemSettings_PowerTimeouts_Sleep_AC2") && !for_battery("SystemSettings_PowerActions_PowerButton_AC"));
    }

    #[test]
    fn numbers_keep_their_make() {
        assert_eq!(like(&Val::Num(1.5), 3.), Val::Num(3.));
        assert_eq!(like(&Val::Int(1), 3.), Val::Int(3));
    }
}
