//! The heads of the categories, like in Windows' own app: the connection, the clock, the account, the wallpaper, the state of updates.

use super::*;
use crate::clock;
use crate::status::Net;

/// What the switch on a card turns.
enum Turns {
    Native(Place),
    /// One of Windows' own settings.
    Setting(&'static str),
}

const AIRPLANE: &str = "SystemSettings_Radio_IsAirplaneModeEnabled";

impl Main {
    /// The switch a card has beside its arrow: state, key, what it turns.
    fn main_switch(&self, uri: &str) -> Option<(bool, &'static str, Turns)> {
        let s = &self.status;
        Some(match uri.trim_start_matches("ms-settings:") {
            "network-wifi" => (s.wifi?, "card/wifi", Turns::Native(Place::Radio { wifi: true })),
            "bluetooth" => (s.bluetooth?, "card/bluetooth", Turns::Native(Place::Radio { wifi: false })),
            "network-mobilehotspot" => (s.hotspot?, "card/hotspot", Turns::Native(Place::Hotspot)),
            "network-airplanemode" => (s.airplane?, "card/airplane", Turns::Setting(AIRPLANE)),
            _ => return None,
        })
    }

    /// Windows took it: it counts until the next look says otherwise.
    pub fn switched(&mut self, key: &str, v: &Val) {
        let on = Some(*v == Val::Bool(true));
        match key {
            "card/wifi" => self.status.wifi = on,
            "card/bluetooth" => self.status.bluetooth = on,
            "card/hotspot" => self.status.hotspot = on,
            "card/airplane" => self.status.airplane = on,
            _ => {}
        }
    }

    pub fn card_switch(&self, p: &Palette, uri: &str, cx: &mut Context<Self>) -> Option<(AnyElement, &'static str)> {
        let (on, key, turns) = self.main_switch(uri)?;
        let waits = self.pending.get(key).cloned();
        let shown = waits.as_ref().map_or(on, |v| *v == Val::Bool(true));
        let (this, turns) = (cx.entity(), Rc::new(turns));
        let control = kit::switch(key, p, shown, waits.is_none(), move |_, cx| {
            // (the card under it must not open its page)
            cx.stop_propagation();
            let turns = turns.clone();
            this.update(cx, |m, cx| match &*turns {
                Turns::Native(place) => m.set_native(key.into(), place.clone(), Val::Bool(!shown), cx),
                Turns::Setting(id) => m.set(key.into(), id, None, Val::Bool(!shown), cx),
            })
        });
        Some((control, key))
    }

    /// The head of a category, if it has one.
    pub fn category_head(&self, p: &Palette, c: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match cats()[c].icon.as_str() {
            "monitor" => self.hero(p, cx),
            "wifi" => self.connection(p, cx),
            "paintbrush" => self.desk(p, cx),
            "user" => self.account_head(p),
            "clock" => Self::clock_head(p),
            "refresh-cw" => self.update_head(p, cx),
            _ => return None,
        })
    }

    fn connection(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(n) = &self.status.net else {
            return head_row()
                .child(icon("globe").size(px(56.)).flex_shrink_0().text_color(p.text_tertiary))
                .child(words_of(p, tr("Not connected", "Nicht verbunden"), vec![tr("There is no connection to the internet", "Es besteht keine Verbindung mit dem Internet").into()]))
                .into_any_element();
        };
        let Net { wifi, name, secured, internet, public, band, used } = n;
        let title = if *wifi { format!("{} ({name})", tr("WiFi", "WLAN")) } else { format!("Ethernet ({name})") };
        let state = match (internet, secured) {
            (true, true) => tr("Connected, secured", "Verbunden, gesichert"),
            (true, false) => tr("Connected", "Verbunden"),
            _ => tr("No internet", "Kein Internet"),
        };
        let kind = if *public { tr("Public network", "Öffentliches Netzwerk") } else { tr("Private network", "Privates Netzwerk") };
        let place = if *wifi { "network-wifi" } else { "network-ethernet" };
        head_row()
            .child(icon(if *wifi { "wifi" } else { "ethernet-port" }).size(px(72.)).flex_shrink_0().text_color(if *internet { p.accent } else { p.text_tertiary }))
            .child(words_of(p, &title, vec![state.into()]))
            .child(self.tile(p, "info", tr("Properties", "Eigenschaften"), [kind.to_string(), band.clone()].into_iter().filter(|s| !s.is_empty()).collect(), cx, move |m, w, cx| m.go_named(place, w, cx)))
            .children(used.as_ref().map(|u| self.tile(p, "chart-pie", tr("Data usage", "Datennutzung"), vec![format!("{u}, {}", tr("last 30 days", "letzte 30 Tage"))], cx, |_, _, _| open_in_windows("ms-settings:datausage"))))
            .into_any_element()
    }

    /// A picture, a name and quiet lines beside the head; it opens something.
    fn tile(&self, p: &Palette, glyph: &'static str, title: &str, lines: Vec<String>, cx: &mut Context<Self>, run: impl Fn(&mut Main, &mut Window, &mut Context<Main>) + 'static) -> AnyElement {
        h_flex()
            .id(glyph)
            .flex_shrink_0()
            .px_3()
            .py_2()
            .gap_3()
            .items_center()
            .rounded(theme::RADIUS_SM)
            .cursor_pointer()
            .tab_index(0)
            .hover(|s| s.bg(p.hover))
            .active(|s| s.bg(p.pressed))
            .child(icon(glyph).size(px(18.)).text_color(p.text))
            .child(v_flex().child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(title.to_string())).children(lines.into_iter().map(|l| div().text_xs().text_color(p.text_secondary).child(l))))
            .on_click(cx.listener(move |m, _, w, cx| run(m, w, cx)))
            .into_any_element()
    }

    /// When Windows last looked for updates, on the pages of the PC itself.
    pub fn update_tile(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let when = self.status.checked.as_ref().map(|c| format!("{}: {c}", tr("Last checked", "Letzte Prüfung")));
        self.tile(p, "refresh-cw", "Windows Update", when.into_iter().collect(), cx, |m, w, cx| m.go_named("windowsupdate", w, cx))
    }

    pub fn update_head(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let when = self.status.checked.as_ref().map(|c| format!("{}: {c}", tr("Last checked", "Letzte Prüfung")));
        let this = cx.entity();
        head_row()
            .child(img(crate::pictures::of(10)).size(px(64.)).flex_shrink_0())
            .child(words_of(p, "Windows Update", when.into_iter().collect()))
            .child(kit::button("check-updates", p, Some("refresh-cw"), tr("Check for updates", "Nach Updates suchen"), move |w, cx| {
                this.update(cx, |m, cx| {
                    m.set_native("check-updates".into(), Place::CheckUpdates, Val::None, cx);
                    // (its page shows how far Windows is)
                    if matches!(m.at, At::Cat(_)) {
                        m.go_named("windowsupdate", w, cx);
                    }
                })
            }))
            .into_any_element()
    }

    fn account_head(&self, p: &Palette) -> AnyElement {
        head_row().child(self.face(p, 88.)).child(words_of(p, &self.me.name, vec![Self::mail_or_kind(&self.me)])).into_any_element()
    }

    fn clock_head(p: &Palette) -> AnyElement {
        let (time, date, zone) = clock::now();
        head_row()
            .child(v_flex().flex_1().min_w_0().child(div().text_size(px(46.)).font_weight(FontWeight::SEMIBOLD).line_height(px(54.)).child(time)).child(div().text_sm().text_color(p.text_secondary).child(date)))
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(icon("globe").size(px(18.)).text_color(p.text))
                    .child(v_flex().child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(tr("Time zone", "Zeitzone"))).child(div().text_xs().text_color(p.text_secondary).child(zone))),
            )
            .into_any_element()
    }

    /// The wallpaper as a small screen.
    fn desk(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let screen = div().w(px(256.)).h(px(144.)).flex_shrink_0().rounded(theme::RADIUS).overflow_hidden().border_2().border_color(p.border).bg(p.field());
        let screen = match &self.wall {
            Some(f) => screen.child(img(f.clone()).size_full().object_fit(ObjectFit::Cover)),
            None => screen,
        };
        let go = |id: &'static str, glyph: &'static str, label: &str, page: &'static str, cx: &mut Context<Self>| {
            let this = cx.entity();
            kit::button(id, p, Some(glyph), label, move |w, cx| this.update(cx, |m, cx| m.go_named(page, w, cx)))
        };
        head_row()
            .child(screen)
            .child(
                v_flex()
                    .gap_2()
                    .items_start()
                    .child(go("desk-picture", "image", tr("Change background", "Hintergrund ändern"), "personalization-background", cx))
                    .child(go("desk-colors", "palette", tr("Change colours", "Farben ändern"), "personalization-colors", cx))
                    .child(go("desk-themes", "brush", tr("Themes", "Designs"), "themes", cx)),
            )
            .into_any_element()
    }
}

fn head_row() -> Div {
    h_flex().w_full().pb_5().gap_5().items_center().flex_wrap()
}

fn words_of(p: &Palette, title: &str, lines: Vec<String>) -> Div {
    v_flex().flex_1().min_w(px(180.)).gap_1().child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(title.to_string())).children(lines.into_iter().map(|l| div().text_sm().text_color(p.text_secondary).child(l)))
}
