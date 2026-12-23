//! RustySettings: Windows' settings in a native Rust window. The look follows rustyfiles (MIT, see crates/glass/LICENSE).
#![windows_subsystem = "windows"]

mod clock;
mod glass;
mod kit;
mod layout;
mod liquid;
mod live;
mod more;
mod motion;
mod native;
mod pictures;
mod popup;
mod prefs;
mod replace;
mod screens;
mod service;
mod status;
mod theme;
mod view;
mod words;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == rs_engine::worker::ARG) {
        return rs_engine::worker::run();
    }
    if args.first().is_some_and(|a| a == replace::ARG) {
        return replace::run();
    }
    replace::refresh();
    // `rustysettings.exe display`, `rustysettings.exe ms-settings:display` or a page id opens that page
    let start = args.first().map(|a| a.trim_start_matches("ms-settings:").to_string());
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(move |cx| {
        gpui_kit::init(cx);
        prefs::apply_theme(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1180.), px(800.)), cx))),
            window_min_size: Some(size(px(640.), px(420.))),
            window_background: theme::material(prefs::get().material),
            ..TitleBar::window_options()
        };
        let made = cx.open_window_sync(options, move |window, cx| {
            window.set_window_title("RustySettings");
            let view = cx.new(|cx| view::Main::new(start, window, cx));
            cx.new(|cx| gpui_kit::base::Root::new(view, window, cx))
        });
        if made.is_err() {
            cx.quit();
        }
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                live::revert_mode();
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
    live::revert_mode();
}
