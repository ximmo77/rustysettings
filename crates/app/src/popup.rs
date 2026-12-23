//! A list of choices as a window of its own on real glass, after rustyfiles' select box (MIT, Copyright its authors).

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rf_glass::GlassState;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};

use crate::glass::hwnd_of;
use crate::kit::icon;
use crate::liquid::{self, Glide, black, white};
use crate::theme::Palette;

const ROW: f32 = 34.;
const CAPSULE: f32 = 29.;
const PAD: (f32, f32) = (8., 6.);
const LIST_MAX: f32 = 380.;
const PAGE: usize = 8;

type Pick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

struct Open {
    window: AnyWindowHandle,
    field: Bounds<Pixels>,
}

/// The open list, and which field had the last one: the click that closes a list must not open it again.
#[derive(Default)]
struct Host {
    open: Option<Open>,
    closed: Option<(Bounds<Pixels>, Instant)>,
}
impl Global for Host {}

pub fn close(cx: &mut App) {
    if !cx.has_global::<Host>() {
        return;
    }
    let host = cx.global_mut::<Host>();
    let Some(o) = host.open.take() else { return };
    host.closed = Some((o.field, Instant::now()));
    cx.defer(move |cx| {
        let _ = o.window.update(cx, |_, w, _| w.remove_window());
    });
}

/// Under the field when there is room on the display, else above it. All in the display's coordinates: `area` is the display.
fn place(field: Bounds<Pixels>, w: f32, h: f32, area: Bounds<Pixels>) -> Point<Pixels> {
    let edge = 8.;
    let (left, top) = (f32::from(area.left()) + edge, f32::from(area.top()) + edge);
    let x = (f32::from(field.right()) - w).min(f32::from(area.right()) - edge - w).max(left);
    let below = f32::from(field.bottom()) + 4.;
    let y = if below + h <= f32::from(area.bottom()) - edge { below } else { (f32::from(field.top()) - 4. - h).max(top) };
    point(px(x), px(y))
}

/// Opens the list for `field` (in the window's coordinates).
pub fn open(field: Bounds<Pixels>, options: Vec<String>, now: Option<usize>, window: &mut Window, cx: &mut App, pick: impl Fn(usize, &mut Window, &mut App) + 'static) {
    close(cx);
    let again = cx.default_global::<Host>().closed.is_some_and(|(f, at)| f == field && at.elapsed() < Duration::from_millis(250));
    if again || options.is_empty() {
        return;
    }
    let longest = options.iter().map(|o| o.chars().count()).max().unwrap_or(0) as f32;
    let fw = f32::from(field.size.width);
    let w = (longest * 7.4 + 86.).clamp(fw.max(180.), fw.max(460.));
    let h = (options.len() as f32 * ROW).min(LIST_MAX) + 2. * PAD.1;
    let win = window.bounds();
    let on_screen = Bounds::new(win.origin + field.origin, field.size);
    let area = window.display(cx).map_or(win, |d| d.bounds());
    let dark = crate::prefs::is_dark(window.appearance());
    let main = window.window_handle();
    let made = cx.open_window_sync(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(place(on_screen, w, h, area), size(px(w), px(h))))),
            display_id: window.display(cx).map(|d| d.id()),
            titlebar: None,
            focus: true,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        },
        move |w, cx| cx.new(|cx| List::new(options, now, main, dark, Rc::new(pick), w, cx)),
    );
    if let Ok(made) = made {
        cx.global_mut::<Host>().open = Some(Open { window: made.into(), field });
    }
}

struct List {
    options: Vec<String>,
    now: Option<usize>,
    /// The row under the pointer or the keys.
    at: usize,
    main: AnyWindowHandle,
    pick: Pick,
    hwnd: isize,
    dark: bool,
    /// The glass is there; until then, and when it fails, the list has a fill of its own.
    glass: bool,
    plain: bool,
    glide: Glide,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _lost: Subscription,
}

fn capsule_top(row: usize) -> f32 {
    row as f32 * ROW + (ROW - CAPSULE) / 2.
}

impl List {
    fn new(options: Vec<String>, now: Option<usize>, main: AnyWindowHandle, dark: bool, pick: Pick, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hwnd = hwnd_of(window);
        unsafe {
            let h = HWND(hwnd as *mut _);
            let (tone, corners) = (dark as i32, DWMWCP_ROUND);
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const tone).cast(), 4);
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corners).cast(), 4);
        }
        // (the main window's glass must not show the list that lies over it)
        rf_glass::exclude_from_capture(hwnd, true);
        let on = rf_glass::attach(hwnd, dark);
        if on {
            cx.spawn(async move |this, cx| {
                let start = Instant::now();
                loop {
                    let state = rf_glass::state(hwnd);
                    let (glass, failed) = (state == GlassState::Running, matches!(state, GlassState::Failed(_) | GlassState::Off));
                    let plain = failed || !glass && start.elapsed() > Duration::from_millis(250);
                    let told = this.update(cx, |l: &mut Self, cx| {
                        if (l.glass, l.plain) != (glass, plain) {
                            (l.glass, l.plain) = (glass, plain);
                            cx.notify();
                        }
                    });
                    if told.is_err() || failed {
                        break;
                    }
                    cx.background_executor().timer(Duration::from_millis(if glass { 500 } else { 16 })).await;
                }
            })
            .detach();
        }
        let at = now.unwrap_or(0);
        let scroll = ScrollHandle::new();
        // (the capsule is the list's first child)
        scroll.scroll_to_item(at + 1);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let lost = cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                close(cx);
            }
        });
        List { options, now, at, main, pick, hwnd, dark, glass: false, plain: !on, glide: Glide::at(capsule_top(at), 120), focus, scroll, _lost: lost }
    }

    fn choose(&mut self, row: usize, cx: &mut Context<Self>) {
        let (main, pick, same) = (self.main, self.pick.clone(), self.now == Some(row));
        close(cx);
        cx.defer(move |cx| {
            let _ = main.update(cx, |_, window, cx| {
                window.activate_window();
                if !same {
                    pick(row, window, cx);
                }
            });
        });
    }

    fn key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let last = self.options.len() - 1;
        self.at = match e.keystroke.key.as_str() {
            "escape" => {
                // (else Windows brings whatever window was in front before ours)
                let main = self.main;
                let _ = main.update(cx, |_, window, _| window.activate_window());
                return close(cx);
            }
            "enter" | "space" => return self.choose(self.at, cx),
            "down" => (self.at + 1) % (last + 1),
            "up" => self.at.checked_sub(1).unwrap_or(last),
            "pagedown" => (self.at + PAGE).min(last),
            "pageup" => self.at.saturating_sub(PAGE),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        self.scroll.scroll_to_item(self.at + 1);
        cx.stop_propagation();
        cx.notify();
    }
}

impl Drop for List {
    fn drop(&mut self) {
        rf_glass::detach(self.hwnd);
        rf_glass::exclude_from_capture(self.hwnd, false);
    }
}

impl Render for List {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::now(window, true);
        let (top, moves) = self.glide.aim(capsule_top(self.at), Instant::now(), liquid::animations());
        let capsule = div().absolute().left_0().right_0().top(px(top)).h(px(CAPSULE)).rounded_full().bg(if self.dark { white(0.12) } else { black(0.06) });
        let rows = self.options.iter().enumerate().map(|(i, o)| {
            h_flex()
                .id(("option", i))
                .h(px(ROW))
                .flex_shrink_0()
                .px_3()
                .items_center()
                .text_sm()
                .cursor_pointer()
                .child(div().w(px(22.)).flex_shrink_0().when(self.now == Some(i), |d| d.child(icon("check").size(px(14.)).text_color(p.text))))
                .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(o.clone()))
                .on_hover(cx.listener(move |l, on: &bool, _, cx| {
                    if *on && l.at != i {
                        l.at = i;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |l, _, _, cx| l.choose(i, cx)))
        });
        let list = v_flex().id("options").relative().flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.scroll).child(capsule).children(rows);
        // over the glass only a wash; without it a dense panel, never see-through on nothing
        let fill: Hsla = match (self.dark, self.plain) {
            (true, false) => black(0.28),
            (false, false) => white(0.45),
            (true, true) => rgb(0x1C1C1E).into(),
            (false, true) => rgb(0xF5F5F7).into(),
        };
        v_flex()
            .relative()
            .size_full()
            .px(px(PAD.0))
            .py(px(PAD.1))
            .bg(fill)
            .font_family(gpui_kit::component::theme::Theme::global(cx).font_family.clone())
            .text_color(p.text)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|l, e, _, cx| l.key(e, cx)))
            .child(liquid::next_frame(moves))
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::place;
    use gpui_kit::{Bounds, Pixels, point, px, size};

    fn b(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn a_list_stays_on_its_display() {
        let display = b(-1920., 0., 1920., 1080.);
        assert_eq!(place(b(-500., 100., 180., 32.), 180., 200., display), point(px(-500.), px(136.)));
        // no room below: above
        assert_eq!(place(b(-500., 1000., 180., 32.), 180., 200., display), point(px(-500.), px(796.)));
        // no room to the left
        assert_eq!(place(b(-1900., 100., 180., 32.), 400., 200., display).x, px(-1912.));
    }
}
