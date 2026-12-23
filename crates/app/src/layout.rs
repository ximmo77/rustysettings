//! Which setting is on which page: `layout.json`, made by tools/layout.py from Windows' own Settings app.

use std::sync::OnceLock;

use serde::Deserialize;

use crate::words;

#[derive(Debug, Deserialize)]
pub struct Cat {
    pub icon: String,
    pub text: String,
    pub name: String,
    pub pages: Vec<Page>,
}

#[derive(Debug, Deserialize)]
pub struct Page {
    pub id: String,
    pub icon: String,
    pub uri: String,
    pub text: String,
    pub name: String,
    /// Security and accounts: shown here, changed in Windows' own page.
    pub lock: bool,
    /// The app permissions of this page (a name in Windows' consent store).
    pub cap: String,
    pub native: String,
    pub settings: Vec<Row>,
}

#[derive(Debug, Deserialize)]
pub struct Row {
    pub id: String,
    /// Resource names: title, description, group.
    pub t: Option<String>,
    pub d: Option<String>,
    pub g: Option<String>,
    /// Entries of Windows' search: a title in case there is none, and the keywords.
    pub s: Option<String>,
    pub k: Option<String>,
    /// The names of a slider's steps, when they are choices.
    #[serde(default)]
    pub e: Vec<String>,
    /// Shown, but changed in Windows.
    #[serde(default)]
    pub x: bool,
}

pub fn cats() -> &'static [Cat] {
    static CATS: OnceLock<Vec<Cat>> = OnceLock::new();
    CATS.get_or_init(|| serde_json::from_str(include_str!("../layout.json")).expect("layout.json is part of the build"))
}

impl Cat {
    pub fn title(&self) -> String {
        words::ready(&self.text).unwrap_or_else(|| self.name.clone())
    }
}

impl Page {
    pub fn title(&self) -> String {
        words::ready(&self.text).unwrap_or_else(|| self.name.clone())
    }

    /// Windows' line under the name in a list of pages.
    pub fn about(&self) -> String {
        format!("{}/Description", self.id)
    }
}

/// The page for `ms-settings:<name>`, for our own id, or for part of one.
/// The addresses Windows has for whole categories.
pub fn category(name: &str) -> Option<usize> {
    const NAMES: [&str; 10] = ["system", "devices", "network", "personalization", "apps", "accounts", "time", "gaming", "easeofaccess", "privacy"];
    let name = name.trim_start_matches("ms-settings:").trim_end_matches('/');
    NAMES.iter().position(|n| n.eq_ignore_ascii_case(name))
}

pub fn find(name: &str) -> Option<(usize, usize)> {
    let name = name.to_lowercase();
    let all = || cats().iter().enumerate().flat_map(|(c, cat)| cat.pages.iter().enumerate().map(move |(p, page)| (c, p, page)));
    all().find(|(_, _, p)| p.uri["ms-settings:".len()..] == name)
        .or_else(|| all().find(|(_, _, p)| p.id.to_lowercase().trim_start_matches("settingspage") == name))
        .or_else(|| all().find(|(_, _, p)| p.title().to_lowercase() == name))
        .map(|(c, p, _)| (c, p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_is_whole() {
        let n: usize = cats().iter().flat_map(|c| &c.pages).map(|p| p.settings.len()).sum();
        assert!(cats().len() == 11 && n > 1500, "{n}");
        assert!(cats().iter().flat_map(|c| &c.pages).all(|p| p.uri.starts_with("ms-settings:") && !p.name.is_empty()));
    }

    #[test]
    fn categories_are_found() {
        assert_eq!(category("ms-settings:network").map(|c| cats()[c].icon.as_str()), Some("wifi"));
        assert_eq!(category("ms-settings:accounts").map(|c| cats()[c].icon.as_str()), Some("user"));
        assert_eq!(category("nothing"), None);
    }

    #[test]
    fn pages_are_found() {
        let (c, p) = find("display").unwrap();
        assert_eq!(cats()[c].pages[p].id, "SettingsPagePCSystemDisplay");
        assert!(find("Taskbar").is_some() && find("no such page").is_none());
    }

    #[test]
    fn security_pages_are_locked() {
        for id in ["SettingsPageWindowsDefender", "SettingsPageWorkAccess", "SettingsPageDeviceEncryption", "SettingsPageRemoteDesktop"] {
            assert!(cats().iter().flat_map(|c| &c.pages).find(|p| p.id == id).unwrap().lock, "{id}");
        }
    }
}
