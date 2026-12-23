//! Parts of the window Windows' own app has too: the start page, the account, the displays to arrange, pictures and colours to choose from.

use std::path::Path;

use super::*;
use crate::more::Me;
use crate::screens::{self, Rect, Screen};

/// A display that is being dragged.
pub struct Drag {
    device: String,
    from: (i32, i32),
    grab: Point<Pixels>,
    /// Pixels of the picture for one of the display.
    scale: f32,
    moved: bool,
}

const AREA: (f32, f32) = (600., 236.);

/// The 48 colours of Windows' colours page, in its order: its handler takes the place in this list.
const COLORS: [u32; 48] = [
    0xFFB900, 0xFF8C00, 0xF7630C, 0xCA5010, 0xDA3B01, 0xEF6950, 0xD13438, 0xFF4343, 0xE74856, 0xE81123, 0xEA005E, 0xC30052, 0xE3008C, 0xBF0077, 0xC239B3, 0x9A0089, 0x0078D4, 0x0063B1, 0x8E8CD8, 0x6B69D6, 0x8764B8, 0x744DA9, 0xB146C2, 0x881798,
    0x0099BC, 0x2D7D9A, 0x00B7C3, 0x038387, 0x00B294, 0x018574, 0x00CC6A, 0x10893E, 0x7A7574, 0x5D5A58, 0x68768A, 0x515C6B, 0x567C73, 0x486860, 0x498205, 0x107C10, 0x767676, 0x4C4A48, 0x69797E, 0x4A5459, 0x647C64, 0x525E54, 0x847545, 0x7E735F,
];
pub const COLORS_ID: &str = "SystemSettings_Personalize_Color_SuggestedColors";

/// The colours of the categories' pictures, close to those of Windows' own app.
pub fn tint(cat: usize, dark: bool) -> Hsla {
    const ALL: [(u32, u32); 11] = [
        (0x4CB4F0, 0x0067B8), (0x5AA9F5, 0x1267C4), (0x3FC1DB, 0x007A94), (0xE8A65A, 0xB0610E), (0x9CA8F5, 0x4B55C0), (0x5CCB8E, 0x1B7F48),
        (0x7DB7E8, 0x2F6DA5), (0x8FCB5F, 0x487F1B), (0x59B0FF, 0x0A63BD), (0xB4BDC8, 0x5A6470), (0x35BDF0, 0x0078B0),
    ];
    let c = ALL[cat % ALL.len()];
    rgb(if dark { c.0 } else { c.1 }).into()
}

/// How the displays fit into the area: pixels of the picture for one of theirs, and where the picture starts.
fn fit(all: &[Rect]) -> (f32, f32, f32) {
    let x0 = all.iter().map(|r| r.x).min().unwrap_or(0) as f32;
    let y0 = all.iter().map(|r| r.y).min().unwrap_or(0) as f32;
    let w = all.iter().map(|r| r.x + r.w).max().unwrap_or(1) as f32 - x0;
    let h = all.iter().map(|r| r.y + r.h).max().unwrap_or(1) as f32 - y0;
    // (room around them to drag to)
    let s = (AREA.0 * 0.74 / w.max(1.)).min(AREA.1 * 0.68 / h.max(1.));
    (s, (AREA.0 - w * s) / 2. - x0 * s, (AREA.1 - h * s) / 2. - y0 * s)
}

impl Main {
    // ------------------------------------------------------------ account and start page

    fn face(&self, p: &Palette, size: f32) -> AnyElement {
        let round = div().size(px(size)).flex_shrink_0().rounded_full().overflow_hidden().bg(p.field()).flex().items_center().justify_center();
        match &self.me.picture {
            Some(f) => round.child(img(f.clone()).size(px(size)).rounded_full().object_fit(ObjectFit::Cover)),
            None => round.child(icon("user").size(px(size * 0.5)).text_color(p.text_secondary)),
        }
        .into_any_element()
    }

    fn mail_or_kind(me: &Me) -> String {
        me.mail.clone().unwrap_or_else(|| tr("Local account", "Lokales Konto").into())
    }

    /// Who is signed in, above the categories.
    pub fn account_card(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .id("account")
            .px_2()
            .py_2()
            .mb_2()
            .gap_3()
            .items_center()
            .rounded(theme::RADIUS_SM)
            .cursor_pointer()
            .hover(|s| s.bg(p.hover))
            .child(self.face(p, 48.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).overflow_hidden().text_ellipsis().whitespace_nowrap().child(self.me.name.clone()))
                    .child(div().text_xs().text_color(p.text_secondary).overflow_hidden().text_ellipsis().whitespace_nowrap().child(Self::mail_or_kind(&self.me))),
            )
            .on_click(cx.listener(|m, _, w, cx| m.go_named("yourinfo", w, cx)))
            .into_any_element()
    }

    pub fn go_named(&mut self, page: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((c, n)) = layout::find(page) {
            self.go(At::Page(c, n), window, cx);
        }
    }

    /// The PC with its wallpaper, as on top of Windows' system page.
    pub fn hero(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let frame = div().w(px(150.)).h(px(86.)).flex_shrink_0().rounded(theme::RADIUS_SM).overflow_hidden().border_1().border_color(p.border).bg(p.field());
        let frame = match &self.wall {
            Some(f) => frame.child(img(f.clone()).size_full().object_fit(ObjectFit::Cover)),
            None => frame,
        };
        h_flex()
            .w_full()
            .pb_4()
            .gap_4()
            .items_center()
            .child(frame)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(std::env::var("COMPUTERNAME").unwrap_or_default()))
                    .child(
                        div().id("rename").text_sm().text_color(p.accent).cursor_pointer().child(tr("Rename", "Umbenennen")).on_click(cx.listener(|m, _, _, cx| m.set_native("rename".into(), Place::Tool("SystemPropertiesComputerName.exe", ""), Val::None, cx))),
                    ),
            )
            .into_any_element()
    }

    pub fn home(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![self.head(p, None, tr("Home", "Startseite").into(), None, cx), self.hero(p, cx)];
        out.push(kit::section(p, tr("Often used", "Oft benutzt")));
        for (i, id) in ["display", "sound", "bluetooth", "personalization-background", "taskbar", "appsfeatures", "startupapps", "powersleep"].into_iter().enumerate() {
            if let Some((c, n)) = layout::find(id) {
                let page = &cats()[c].pages[n];
                out.push(self.page_card(p, i, &page.icon, page.title(), words::ready(&page.about()), At::Page(c, n), None, cx));
            }
        }
        out.push(kit::section(p, tr("Account", "Konto")));
        let card = h_flex()
            .w_full()
            .px_4()
            .py_3()
            .gap_4()
            .items_center()
            .child(self.face(p, 56.))
            .child(v_flex().flex_1().min_w_0().child(div().font_weight(FontWeight::SEMIBOLD).child(self.me.name.clone())).child(div().text_xs().text_color(p.text_secondary).child(Self::mail_or_kind(&self.me))))
            .child(kit::button("my-account", p, None, tr("Your info", "Ihre Infos"), {
                let this = cx.entity();
                move |w, cx| this.update(cx, |m, cx| m.go_named("yourinfo", w, cx))
            }));
        out.push(kit::shell(p).child(card).into_any_element());
        out
    }

    // ------------------------------------------------------------ our own rows

    /// Our rows for a page: the ones above Windows' settings, or the `last` ones below.
    pub fn native_part(&self, p: &Palette, page: &Page, last: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let mut card: Vec<AnyElement> = Vec::new();
        let shown = self.shown_screen().map(|s| s.device.clone());
        if !last && shown.is_some() {
            out.push(self.arrange(p, cx));
        }
        let close = |out: &mut Vec<AnyElement>, card: &mut Vec<AnyElement>| {
            if !card.is_empty() {
                out.push(kit::shell(p).overflow_hidden().children(std::mem::take(card)).into_any_element());
            }
        };
        let below = matches!(page.native.as_str(), "apps" | "startup" | "fonts");
        for (i, r) in self.natives.iter().enumerate() {
            let mine = r.of.is_none() || r.of == shown;
            if r.screen.is_some() || !mine || (r.last || below) != last {
                continue;
            }
            if r.head.is_some() || (card.is_empty() && out.len() <= shown.is_some() as usize) {
                close(&mut out, &mut card);
                let words = match (&r.head, self.shown_screen()) {
                    (Some(h), _) => h.clone(),
                    (None, Some(s)) => format!("{} {}: {}", tr("Display", "Anzeige"), s.number, s.name),
                    _ => native::heading(page).to_string(),
                };
                out.push(kit::section(p, &words));
            }
            card.push(self.native_row(p, i, card.is_empty(), r, cx));
        }
        close(&mut out, &mut card);
        out
    }

    /// Pictures to click on, the wallpapers of before.
    pub fn pictures(&self, p: &Palette, all: &[(std::path::PathBuf, Place)], cx: &mut Context<Self>) -> AnyElement {
        let tiles = all.iter().enumerate().map(|(i, (f, place))| {
            let place = place.clone();
            div()
                .id(("picture", i))
                .w(px(112.))
                .h(px(70.))
                .rounded(theme::RADIUS_SM)
                .overflow_hidden()
                .border_2()
                .border_color(if self.wall.as_ref().is_some_and(|w| w.to_string_lossy().eq_ignore_ascii_case(&f.to_string_lossy())) { p.accent } else { p.border })
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(img(f.clone()).size_full().object_fit(ObjectFit::Cover))
                .on_click(cx.listener(move |m, _, _, cx| m.set_native("native/BrowseWallpaper".into(), place.clone(), Val::None, cx)))
        });
        h_flex().px_4().pb_4().gap_2().flex_wrap().children(tiles).into_any_element()
    }

    pub fn preview(p: &Palette, f: &Path) -> AnyElement {
        let frame = div().w(px(320.)).h(px(180.)).rounded(theme::RADIUS).overflow_hidden().border_1().border_color(p.border);
        h_flex().px_4().pb_4().child(frame.child(img(f.to_path_buf()).size_full().object_fit(ObjectFit::Cover))).into_any_element()
    }

    pub fn browse_wallpaper(&mut self, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(files))) = asked.await else { return };
            let Some(f) = files.into_iter().next() else { return };
            let _ = this.update(cx, |m, cx| {
                let known = f.extension().is_some_and(|e| ["jpg", "jpeg", "png", "bmp", "gif", "webp", "tif", "tiff", "heic", "jfif", "dib", "avif"].contains(&e.to_string_lossy().to_lowercase().as_str()));
                if known {
                    m.set_native("native/BrowseWallpaper".into(), Place::Wallpaper(f), Val::None, cx);
                } else {
                    m.errors.insert("native/BrowseWallpaper".into(), tr("This is not a picture", "Das ist kein Bild").into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Windows' accent colours; the place in the list is what its handler takes.
    pub fn swatches(&self, p: &Palette, now: Option<i64>, can: bool, cx: &mut Context<Self>) -> AnyElement {
        let tiles = COLORS.iter().enumerate().map(|(i, c)| {
            let on = now == Some(i as i64);
            div()
                .id(("color", i))
                .size(px(38.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SM)
                .bg(rgb(*c))
                .border_2()
                .border_color(if on { p.text } else { transparent_black() })
                .when(on, |d| d.child(icon("check").size(px(16.)).text_color(white())))
                .when(can, |d| d.cursor_pointer().hover(|s| s.border_color(p.text_secondary)).on_click(cx.listener(move |m, _, _, cx| m.set(COLORS_ID.into(), COLORS_ID, None, Val::Int(i as i64), cx))))
        });
        h_flex().px_4().pb_4().max_w(px(400.)).gap_1().flex_wrap().when(!can, |d| d.opacity(0.5)).children(tiles).into_any_element()
    }

    // ------------------------------------------------------------ displays

    fn all_screens(&self) -> Vec<&Screen> {
        self.natives.iter().filter_map(|r| r.screen.as_ref()).collect()
    }

    /// The chosen display, else the main one.
    fn shown_screen(&self) -> Option<&Screen> {
        let all = self.all_screens();
        let chosen = all.iter().find(|s| Some(&s.device) == self.screen.as_ref()).or_else(|| all.iter().find(|s| s.main)).or(all.first());
        chosen.copied()
    }

    /// Where the displays are on the picture: moved ones where the user put them.
    fn placed(&self) -> Vec<Rect> {
        let at = |s: &&Screen| self.places.get(&s.device).map_or(s.at, |(x, y)| Rect { x: *x, y: *y, ..s.at });
        self.all_screens().iter().map(at).collect()
    }

    /// The new places, counted from the main display; `None` when nothing changed.
    fn new_places(&self) -> Option<Vec<(String, i32, i32)>> {
        let (all, now) = (self.all_screens(), self.placed());
        let main = now[all.iter().position(|s| s.main)?];
        let out: Vec<_> = all.iter().zip(&now).map(|(s, r)| (s.device.clone(), r.x - main.x, r.y - main.y)).collect();
        out.iter().zip(&all).any(|(n, s)| (n.1, n.2) != (s.at.x, s.at.y)).then_some(out)
    }

    fn drag_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(d) = &mut self.drag else { return };
        let (dx, dy) = (f32::from(at.x - d.grab.x), f32::from(at.y - d.grab.y));
        // (a click with a shaky hand is no move)
        if !d.moved && dx.abs() + dy.abs() < 4. {
            return;
        }
        d.moved = true;
        self.places.insert(d.device.clone(), (d.from.0 + (dx / d.scale) as i32, d.from.1 + (dy / d.scale) as i32));
        cx.notify();
    }

    fn drop_screen(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.drag.take().filter(|d| d.moved) else { return };
        let devices: Vec<String> = self.all_screens().iter().map(|s| s.device.clone()).collect();
        let mut all = self.placed();
        if let Some(i) = devices.iter().position(|x| *x == d.device) {
            screens::settle(&mut all, i);
            self.places = devices.into_iter().zip(all).map(|(d, r)| (d, (r.x, r.y))).collect();
        }
        cx.notify();
    }

    /// The displays as Windows shows them: click to choose, drag to arrange.
    fn arrange(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let all = self.all_screens();
        let now = self.placed();
        // (while one is dragged the others stay where they are on the picture)
        let (scale, x0, y0) = match &self.drag {
            Some(_) => self.fitted.get(),
            None => fit(&now),
        };
        self.fitted.set((scale, x0, y0));
        let shown = self.shown_screen().map(|s| s.device.clone());
        let tiles = all.iter().zip(&now).map(|(s, r)| {
            let on = Some(&s.device) == shown.as_ref();
            let (device, from) = (s.device.clone(), (r.x, r.y));
            div()
                .id(SharedString::from(s.device.clone()))
                .absolute()
                .left(px(x0 + r.x as f32 * scale + 1.5))
                .top(px(y0 + r.y as f32 * scale + 1.5))
                .w(px(r.w as f32 * scale - 3.))
                .h(px(r.h as f32 * scale - 3.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SM)
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .map(|d| if on { d.bg(p.accent).text_color(p.accent_text) } else { d.bg(p.pressed).text_color(p.text).border_1().border_color(p.border).hover(|s| s.bg(p.selection)) })
                .cursor_pointer()
                .child(s.number.to_string())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |m, e: &MouseDownEvent, _, cx| {
                        m.screen = Some(device.clone());
                        m.drag = Some(Drag { device: device.clone(), from, grab: e.position, scale, moved: false });
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        });
        let area = div().relative().w(px(AREA.0)).h(px(AREA.1)).flex_shrink_0().children(tiles);
        let this = cx.entity();
        let press = |id: &'static str, words: &str, place: Place| {
            let this = this.clone();
            kit::button(id, p, None, words, move |_, cx| this.update(cx, |m, cx| m.set_native("places".into(), place.clone(), Val::None, cx)))
        };
        let changed = self.new_places().filter(|_| self.drag.is_none());
        let words = if all.len() > 1 { tr("Choose a display to change it. Drag the displays to arrange them.", "Wähle eine Anzeige aus, um sie zu ändern. Zieh die Anzeigen, um sie anzuordnen.") } else { tr("One display is connected.", "Eine Anzeige ist angeschlossen.") };
        let bar = h_flex()
            .w_full()
            .px_4()
            .pb_4()
            .gap_2()
            .justify_end()
            .when(changed.is_some(), |d| {
                let this = this.clone();
                d.child(kit::button("undo-places", p, None, tr("Cancel", "Abbrechen"), move |_, cx| {
                    this.update(cx, |m, cx| {
                        m.places.clear();
                        cx.notify();
                    })
                }))
            })
            .children(changed.map(|c| press("use-places", tr("Apply", "Anwenden"), Place::Places(c))))
            .child(press("identify", tr("Identify", "Identifizieren"), Place::Identify));
        kit::shell(p)
            .id("arrange")
            .overflow_hidden()
            .child(div().px_4().pt_4().text_sm().text_color(p.text_secondary).child(words))
            .child(h_flex().w_full().justify_center().child(area))
            .child(bar)
            .children(self.trouble(p, "places", "ms-settings:display"))
            .on_mouse_move(cx.listener(|m, e: &MouseMoveEvent, _, cx| {
                if m.drag.is_some() {
                    // (the button went up outside the window)
                    if e.pressed_button == Some(MouseButton::Left) { m.drag_to(e.position, cx) } else { m.drop_screen(cx) }
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|m, _, _, cx| m.drop_screen(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|m, _, _, cx| m.drop_screen(cx)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{AREA, COLORS, Rect, fit};

    #[test]
    fn the_picture_has_room() {
        let all = [Rect { x: -1920, y: 0, w: 1920, h: 1080 }, Rect { x: 0, y: -300, w: 2560, h: 1440 }];
        let (s, x, y) = fit(&all);
        for r in all {
            assert!(x + r.x as f32 * s > 20. && x + (r.x + r.w) as f32 * s < AREA.0 - 20.);
            assert!(y + r.y as f32 * s > 20. && y + (r.y + r.h) as f32 * s < AREA.1 - 20.);
        }
    }

    #[test]
    fn no_color_twice() {
        assert_eq!(COLORS.iter().collect::<std::collections::HashSet<_>>().len(), 48);
    }
}
