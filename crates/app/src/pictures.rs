//! The coloured pictures of the categories: drawn for this program, in the manner of Windows 11.

use std::sync::{Arc, LazyLock};

use gpui_kit::{Image, ImageFormat};

const HEAD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 32 32">"##;

macro_rules! grad {
    ($id:literal, $a:literal, $b:literal) => {
        concat!(r##"<linearGradient id=""##, $id, r##"" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color=""##, $a, r##""/><stop offset="1" stop-color=""##, $b, r##""/></linearGradient>"##)
    };
}

/// In the order of the categories, the start page last.
const ALL: [&str; 12] = [
    // system: a screen on its foot
    concat!("<defs>", grad!("a", "#5fd0fb", "#0a78d4"), "</defs>", r##"<rect x="12" y="24" width="8" height="4" fill="#8a97a6"/><rect x="8" y="27" width="16" height="2.4" rx="1.2" fill="#b9c3ce"/><rect x="2" y="4" width="28" height="20.5" rx="2.6" fill="url(#a)"/><path d="M2 19 30 9v13a2.6 2.6 0 0 1-2.6 2.6H4.6A2.6 2.6 0 0 1 2 22z" fill="#fff" opacity=".14"/>"##),
    // bluetooth
    concat!("<defs>", grad!("a", "#3ba7ff", "#0a5cd0"), "</defs>", r##"<rect x="6" y="2" width="20" height="28" rx="10" fill="url(#a)"/><path d="M11 11.2 21 20.6 16 25.4V6.6l5 4.8L11 20.8" fill="none" stroke="#fff" stroke-width="2.2" stroke-linejoin="round" stroke-linecap="round"/>"##),
    // network
    concat!("<defs>", grad!("a", "#5fd6ff", "#0a6fd6"), "</defs>", r##"<path d="M16 5C10 5 4.900 7.400 1.200 11.200L16 28 30.800 11.200C27.100 7.400 22 5 16 5z" fill="url(#a)"/><path d="M5.600 16.100C8.300 13.500 12 11.900 16 11.900s7.700 1.600 10.400 4.200" fill="none" stroke="#083f86" stroke-opacity=".55" stroke-width="1.500"/><path d="M10 21.100c1.500-1.500 3.600-2.500 6-2.500s4.500 1 6 2.500" fill="none" stroke="#083f86" stroke-opacity=".55" stroke-width="1.500"/>"##),
    // personalisation: a brush
    concat!("<defs>", grad!("a", "#ffc46b", "#e06a1c"), grad!("b", "#7ad0ff", "#1c7fe0"), "</defs>", r##"<path d="M28.800 3.200c1.400 1.400 1.200 3.400-.1 5L17.500 21l-6.500-6.500L23.800 3.300c1.600-1.300 3.600-1.500 5-.1z" fill="url(#a)"/><path d="M9.800 15.700 16.300 22.200c.2 4.400-4.300 7.600-13.800 6.800 2.500-1.600 2.300-3.700 2.500-6.500.200-3.500 2-6.400 4.800-6.800z" fill="url(#b)"/>"##),
    // apps: tiles
    concat!("<defs>", grad!("a", "#6cc3ff", "#1d7fe0"), "</defs>", r##"<rect x="3" y="3" width="12" height="12" rx="2" fill="#8d9bb0"/><rect x="3" y="17" width="12" height="12" rx="2" fill="url(#a)"/><rect x="17" y="17" width="12" height="12" rx="2" fill="#6a7a92"/><rect x="18.300" y="2.700" width="11" height="11" rx="2" transform="rotate(14 23.800 8.200)" fill="url(#a)"/>"##),
    // accounts
    concat!("<defs>", grad!("a", "#4fe0a8", "#0f8f6a"), "</defs>", r##"<circle cx="16" cy="9.500" r="6.500" fill="url(#a)"/><path d="M8 18.500h16a3.500 3.500 0 0 1 3.500 3.500c0 5-4.500 8-11.500 8S4.500 27 4.500 22A3.500 3.500 0 0 1 8 18.500z" fill="url(#a)"/>"##),
    // time and language: a globe with a clock
    concat!("<defs>", grad!("a", "#61d3ff", "#0c6fd0"), "</defs>", r##"<circle cx="18" cy="14" r="12" fill="url(#a)"/><path d="M18 2v24M6 14h24M18 2c-7 7-7 17 0 24M18 2c7 7 7 17 0 24" fill="none" stroke="#fff" stroke-opacity=".5" stroke-width="1.300"/><circle cx="10" cy="22" r="8" fill="#f2f5f8"/><path d="M10 17v5.300l3.400 2" fill="none" stroke="#3a4756" stroke-width="1.900" stroke-linecap="round" stroke-linejoin="round"/>"##),
    // gaming
    concat!("<defs>", grad!("a", "#cfd6de", "#7f8b99"), "</defs>", r##"<rect x="1.500" y="7" width="29" height="18" rx="9" fill="url(#a)"/><path d="M10 12v8M6 16h8" stroke="#3b4653" stroke-width="2.600" stroke-linecap="round"/><circle cx="20.500" cy="18.500" r="2.100" fill="#e8483f"/><circle cx="24.500" cy="13.500" r="2.100" fill="#2f86e8"/>"##),
    // accessibility
    concat!("<defs>", grad!("a", "#4fb8ff", "#0b62c9"), "</defs>", r##"<circle cx="16" cy="5" r="3.600" fill="url(#a)"/><path d="M5 10.500c7 2.700 15 2.700 22 0M16 12.500v7.500M16 18.500 10.500 29M16 18.500 21.500 29" fill="none" stroke="#1c84e6" stroke-width="3.600" stroke-linecap="round" stroke-linejoin="round"/>"##),
    // privacy: a shield
    concat!("<defs>", grad!("a", "#d5dbe2", "#8793a1"), "</defs>", r##"<path d="M16 2c3.500 2.800 7.500 4.200 12 4.500V15c0 7.500-4.700 12.500-12 15C8.700 27.500 4 22.500 4 15V6.500C8.500 6.200 12.500 4.800 16 2z" fill="url(#a)"/><path d="M16 2v28C8.700 27.500 4 22.500 4 15V6.500C8.500 6.200 12.500 4.800 16 2z" fill="#fff" opacity=".22"/>"##),
    // windows update
    concat!("<defs>", grad!("a", "#3fc3ff", "#0a62d0"), "</defs>", r##"<circle cx="16" cy="16" r="14" fill="url(#a)"/><path d="M8.800 14.500a7.500 7.500 0 0 1 13.400-3M23.200 17.500a7.500 7.500 0 0 1-13.400 3" fill="none" stroke="#fff" stroke-width="2.300" stroke-linecap="round"/><path d="M23 7v5h-5M9 25v-5h5" fill="none" stroke="#fff" stroke-width="2.300" stroke-linecap="round" stroke-linejoin="round"/>"##),
    // the start page
    concat!("<defs>", grad!("a", "#ffb35c", "#e2571e"), "</defs>", r##"<path d="M6 14h20v13a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2z" fill="#d9dfe6"/><path d="M13 20.500a1.500 1.500 0 0 1 1.500-1.500h3a1.500 1.500 0 0 1 1.500 1.500V29h-6z" fill="#3f78b8"/><path d="M14.600 3.300a2.100 2.100 0 0 1 2.800 0L30 14.500l-2.300 2.600L16 6.800 4.300 17.100 2 14.500z" fill="url(#a)"/>"##),
];

pub const HOME: usize = 11;

pub fn of(category: usize) -> Arc<Image> {
    static MADE: LazyLock<Vec<Arc<Image>>> = LazyLock::new(|| ALL.iter().map(|s| Arc::new(Image::from_bytes(ImageFormat::SVG, format!("{HEAD}{s}</svg>").into_bytes()))).collect());
    MADE[category.min(HOME)].clone()
}
