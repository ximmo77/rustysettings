//! The app's own choices (its look, not Windows'), kept in %APPDATA%\RustySettings\settings.json.

use std::path::PathBuf;
use std::sync::Mutex;

use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::{App, WindowAppearance};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tone {
    System,
    Light,
    Dark,
    Black,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Material {
    Glass,
    Mica,
    MicaAlt,
    Solid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    System,
    English,
    German,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub tone: Tone,
    pub material: Material,
    pub lang: Lang,
    pub frost: u8,
    pub tint: u8,
    pub refraction: u8,
    pub saturation: u8,
    pub surface: u8,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { tone: Tone::System, material: Material::Glass, lang: Lang::System, frost: 52, tint: 50, refraction: 67, saturation: 62, surface: 50 }
    }
}

static NOW: Mutex<Option<Prefs>> = Mutex::new(None);

fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("RustySettings").join("settings.json"))
}

pub fn get() -> Prefs {
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    *now.get_or_insert_with(|| {
        let p: Prefs = file().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        look(&p);
        p
    })
}

/// Changes a choice; `save` false while a slider is still moving.
pub fn update(save: bool, f: impl FnOnce(&mut Prefs)) {
    let mut p = get();
    f(&mut p);
    look(&p);
    *NOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
    if save && let Some(f) = file() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, serde_json::to_vec_pretty(&p).unwrap_or_default());
    }
}

fn look(p: &Prefs) {
    rf_glass::set_look(rf_glass::LookParams { frost: p.frost as f32, tint: p.tint as f32, refraction: p.refraction as f32, saturation: p.saturation as f32 });
}

pub fn is_dark(system: WindowAppearance) -> bool {
    match get().tone {
        Tone::Light => false,
        Tone::Dark | Tone::Black => true,
        Tone::System => matches!(system, WindowAppearance::Dark | WindowAppearance::VibrantDark),
    }
}

/// Keeps the toolkit's own parts (text boxes, scroll bars, the caption buttons) in our light or dark.
pub fn apply_theme(cx: &mut App) {
    match get().tone {
        Tone::Light => Theme::change(ThemeMode::Light, None, cx),
        Tone::Dark | Tone::Black => Theme::change(ThemeMode::Dark, None, cx),
        Tone::System => Theme::sync_system_appearance(None, cx),
    }
    Theme::update(cx, |t| {
        t.background = gpui_kit::transparent_black();
        t.danger = gpui_kit::rgb(0xC42B1C).into();
        t.danger_active = gpui_kit::rgb(0xB3271A).into();
        t.danger_foreground = gpui_kit::white();
    });
}

pub fn german() -> bool {
    match get().lang {
        Lang::English => false,
        Lang::German => true,
        Lang::System => (unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3FF) == 0x07,
    }
}

/// The app's own words: English and German. Windows' settings bring their words themselves.
pub fn tr(en: &'static str, de: &'static str) -> &'static str {
    if german() { de } else { en }
}
