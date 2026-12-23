//! Lists Windows' handlers only fill in inside the Settings app, read straight from where Windows keeps them: app permissions, start-up
//! apps and installed apps.

use std::collections::HashMap;
use std::path::PathBuf;

use windows::ApplicationModel::Package;
use windows::Management::Deployment::PackageManager;
use windows_core::{GUID, HSTRING};
use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE, Type};

use rs_engine::Val;

use crate::layout::Page;
use crate::more;
use crate::screens::{self, Screen, Show};
use crate::live;
use crate::prefs::tr;

const CONSENT: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const TASKS: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";

/// What a switch of such a row writes.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Consent { cap: String, app: String },
    /// A name below `StartupApproved` of this user.
    Approved { list: &'static str, name: String },
    Task { app: String, task: String },
    Radio { wifi: bool },
    Hotspot,
    CheckUpdates,
    Volume { input: bool },
    Mute { input: bool },
    /// Shown first, stored once the user keeps it.
    Mode { device: String, w: u32, h: u32, hz: u32 },
    Turn { device: String, turn: u32 },
    Scale { device: String, step: i32 },
    Hdr { device: String },
    Main { device: String },
    /// New places of the displays, tried like a mode.
    Places(Vec<(String, i32, i32)>),
    Show(Show),
    KeepMode,
    RevertMode,
    Identify,
    AppVolume { app: String },
    PowerMode(GUID),
    PowerPlan(GUID),
    Wallpaper(PathBuf),
    /// Asks for a file first.
    BrowseWallpaper,
    /// A program in System32 with its arguments.
    Tool(&'static str, &'static str),
    /// A link.
    Open(String),
    Lock,
    SignOut,
    /// An app's own uninstall command.
    Uninstall(String),
    RemovePackage(String),
}

impl Place {
    /// It goes away by itself unless the user keeps it.
    pub fn on_trial(&self) -> bool {
        matches!(self, Place::Mode { .. } | Place::Turn { .. } | Place::Main { .. } | Place::Places(_) | Place::Show(_))
    }
}

/// Choices, each with what it writes.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub options: Vec<(String, Place)>,
    pub now: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub title: String,
    pub sub: String,
    pub on: Option<bool>,
    /// `None`: shown only.
    pub place: Option<Place>,
    pub pick: Option<Pick>,
    /// 0 to 100.
    pub level: Option<f64>,
    /// Starts a card of its own under this heading.
    pub head: Option<String>,
    /// Words of a button that does what `place` says.
    pub run: Option<String>,
    /// The button asks once more.
    pub ask: bool,
    /// 0 to 1, how full something is.
    pub bar: Option<f32>,
    pub picture: Option<PathBuf>,
    pub pictures: Vec<(PathBuf, Place)>,
    /// Belongs to this display.
    pub of: Option<String>,
    /// Not a line but one of the displays to arrange.
    pub screen: Option<Screen>,
    /// Comes after the page's settings.
    pub last: bool,
}

/// Everything of our own for a page, Windows' tools last.
pub fn rows(page: &Page) -> Vec<Row> {
    let uri = &page.uri["ms-settings:".len()..];
    let mut out = match uri {
        "yourinfo" => more::my_account(),
        "otherusers" => more::other_users(),
        "powersleep" => more::power(),
        "personalization-background" => more::background(),
        _ => own(page),
    };
    if uri == "sound" {
        out.extend(more::mixer());
    }
    out.extend(more::tools(uri));
    out
}

fn own(page: &Page) -> Vec<Row> {
    let mut r = match page.native.as_str() {
        "startup" => startup(),
        "apps" => installed(),
        // (in their own order)
        "display" => return screens::rows(),
        "sound" => return live::sound(),
        "about" => return live::about(),
        "drives" => return live::drives(),
        "cable" => return live::network(6),
        "wifi" => return live::network(71),
        "fonts" => return live::fonts(),
        _ if !page.cap.is_empty() => consent(&page.cap),
        _ => return Vec::new(),
    };
    r.sort_by_key(|r| r.title.to_lowercase());
    if !page.cap.is_empty() {
        r.splice(0..0, main_switches(&page.cap));
    }
    r
}

/// The switches above the apps of a permission. (Windows' own handlers for them hang now and then.)
fn main_switches(cap: &str) -> Vec<Row> {
    let read = |root: &Key, app: &str| root.open(place_of(cap, app)).ok()?.get_string("Value").ok().map(|v| v == "Allow");
    let all = read(LOCAL_MACHINE, "").map(|on| Row {
        title: tr("Access on this device", "Zugriff auf diesem Gerät").into(),
        sub: tr("For all users, changed in Windows", "Für alle Benutzer, Änderung in Windows").into(),
        on: Some(on),
        ..Row::default()
    });
    let mine = [
        ("", tr("Let apps have access", "Apps den Zugriff erlauben"), ""),
        ("NonPackaged", tr("Let desktop apps have access", "Desktop-Apps den Zugriff erlauben"), tr("One switch for all apps that are not from the Store", "Ein Schalter für alle Apps, die nicht aus dem Store sind")),
    ];
    let mine = mine.into_iter().filter_map(|(app, title, sub)| {
        let place = Some(Place::Consent { cap: cap.into(), app: app.into() });
        Some(Row { title: title.into(), sub: sub.into(), on: Some(read(CURRENT_USER, app)?), place, ..Row::default() })
    });
    all.into_iter().chain(mine).collect()
}

fn place_of(cap: &str, app: &str) -> String {
    if app.is_empty() { format!(r"{CONSENT}\{cap}") } else { format!(r"{CONSENT}\{cap}\{app}") }
}

pub fn heading(page: &Page) -> &'static str {
    match page.native.as_str() {
        "startup" => tr("Start-up apps", "Autostart-Apps"),
        "apps" => tr("Installed apps", "Installierte Apps"),
        "sound" => tr("Volume", "Lautstärke"),
        "about" => tr("This PC", "Dieser PC"),
        "drives" => tr("Drives", "Laufwerke"),
        "cable" | "wifi" => tr("Adapters", "Adapter"),
        "fonts" => tr("Installed fonts", "Installierte Schriftarten"),
        _ => tr("Access", "Zugriff"),
    }
}

/// The Store apps of this user, by family name.
fn packages() -> HashMap<String, Package> {
    let all = PackageManager::new().and_then(|m| m.FindPackagesByUserSecurityId(&HSTRING::new()));
    all.map(|l| l.into_iter().filter_map(|p| Some((p.Id().ok()?.FamilyName().ok()?.to_string(), p))).collect()).unwrap_or_default()
}

fn name_of(known: &HashMap<String, Package>, family: &str) -> String {
    let shown = known.get(family).and_then(|p| p.DisplayName().ok()).map(|n| n.to_string()).filter(|n| !n.is_empty() && !n.starts_with("ms-resource:"));
    shown.unwrap_or_else(|| family.split('_').next().unwrap_or(family).to_string())
}

fn consent(cap: &str) -> Vec<Row> {
    let Ok(k) = CURRENT_USER.open(format!(r"{CONSENT}\{cap}")) else { return Vec::new() };
    let known = packages();
    let apps = k.keys().map(|k| k.collect::<Vec<_>>()).unwrap_or_default();
    let apps = apps.into_iter().filter(|a| a != "NonPackaged" && known.contains_key(a));
    apps.filter_map(|app| {
        let state = k.open(&app).ok()?.get_string("Value").ok()?;
        let sub = if state == "Prompt" { tr("Asks before the first use", "Fragt vor der ersten Nutzung") } else { "" };
        Some(Row { title: name_of(&known, &app), sub: sub.into(), on: Some(state == "Allow"), place: Some(Place::Consent { cap: cap.into(), app }), ..Row::default() })
    })
    .collect()
}

/// Windows marks a start-up entry off with an odd first byte; an entry it has no mark for is on.
fn approved(root: &Key, list: &str, name: &str) -> bool {
    root.open(format!(r"{APPROVED}\{list}")).ok().and_then(|k| k.get_value(name).ok()).and_then(|v| v.first().copied()).is_none_or(|b| b & 1 == 0)
}

fn startup() -> Vec<Row> {
    let mut out = Vec::new();
    for (root, key, list, mine) in [(CURRENT_USER, RUN, "Run", true), (LOCAL_MACHINE, RUN, "Run", false), (LOCAL_MACHINE, RUN32, "Run32", false)] {
        let Ok(k) = root.open(key) else { continue };
        for (name, value) in k.values().into_iter().flatten() {
            if name.is_empty() {
                continue;
            }
            let command = String::try_from(value).unwrap_or_default();
            let on = approved(root, list, &name);
            let sub = if mine { command } else { format!("{command} · {}", tr("for all users, changed in Windows", "für alle Benutzer, Änderung in Windows")) };
            out.push(Row { title: name.clone(), sub, on: Some(on), place: mine.then_some(Place::Approved { list, name }), ..Row::default() });
        }
    }
    let folder = std::env::var("APPDATA").map(|a| format!(r"{a}\Microsoft\Windows\Start Menu\Programs\Startup")).unwrap_or_default();
    for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().to_string();
        if name.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        let title = name.trim_end_matches(".lnk").to_string();
        let on = approved(CURRENT_USER, "StartupFolder", &name);
        out.push(Row { title, sub: tr("Start-up folder", "Autostart-Ordner").into(), on: Some(on), place: Some(Place::Approved { list: "StartupFolder", name }), ..Row::default() });
    }
    if let Ok(k) = CURRENT_USER.open(TASKS) {
        let known = packages();
        for app in k.keys().map(|k| k.collect::<Vec<_>>()).unwrap_or_default() {
            if !known.contains_key(&app) {
                continue;
            }
            let Ok(a) = k.open(&app) else { continue };
            for task in a.keys().map(|k| k.collect::<Vec<_>>()).unwrap_or_default() {
                // (a start-up task keeps its state with the time it was last turned off; other keys here have no such pair)
                let Ok(t) = a.open(&task) else { continue };
                if let (Ok(state), true) = (t.get_u32("State"), t.get_type("LastDisabledTime").is_ok() || t.get_type("UserEnabledStartupOnce").is_ok()) {
                    let place = Some(Place::Task { app: app.clone(), task }).filter(|_| state <= 2);
                    out.push(Row { title: name_of(&known, &app), sub: tr("Store app", "Store-App").into(), on: Some(matches!(state, 2 | 4)), place, ..Row::default() });
                }
            }
        }
    }
    out
}

fn installed() -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    let base = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    let wow = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
    for (root, key) in [(CURRENT_USER, base), (LOCAL_MACHINE, base), (LOCAL_MACHINE, wow)] {
        let Ok(k) = root.open(key) else { continue };
        for id in k.keys().map(|k| k.collect::<Vec<_>>()).unwrap_or_default() {
            let Ok(a) = k.open(&id) else { continue };
            let text = |n: &str| a.get_string(n).ok().filter(|s| !s.trim().is_empty());
            let Some(title) = text("DisplayName") else { continue };
            if a.get_u32("SystemComponent").unwrap_or(0) == 1 || text("ParentKeyName").is_some() {
                continue;
            }
            let size = a.get_u32("EstimatedSize").ok().filter(|k| *k > 0).map(|k| size_text(k as u64 * 1024));
            let sub = [text("Publisher"), text("DisplayVersion"), size].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            // (a program for all users asks for administrator rights itself)
            let gone = text("UninstallString").filter(|_| a.get_u32("NoRemove").unwrap_or(0) != 1).map(Place::Uninstall);
            out.push(Row { title, sub, ask: true, run: gone.is_some().then(|| tr("Uninstall", "Deinstallieren").into()), place: gone, ..Row::default() });
        }
    }
    for p in packages().into_values() {
        if p.IsFramework().unwrap_or(true) || p.IsResourcePackage().unwrap_or(true) || p.SignatureKind().is_ok_and(|s| s == windows::ApplicationModel::PackageSignatureKind::System) {
            continue;
        }
        let Some(title) = p.DisplayName().ok().map(|n| n.to_string()).filter(|n| !n.is_empty() && !n.starts_with("ms-resource:")) else { continue };
        let gone = p.Id().and_then(|i| i.FullName()).ok().map(|n| Place::RemovePackage(n.to_string()));
        let version = p.Id().and_then(|i| i.Version()).map(|v| format!("{}.{}.{}", v.Major, v.Minor, v.Build)).ok();
        let publisher = p.PublisherDisplayName().ok().map(|n| n.to_string()).filter(|n| !n.is_empty() && !n.starts_with("ms-resource:"));
        out.push(Row { title, sub: [publisher, version].into_iter().flatten().collect::<Vec<_>>().join(" · "), ask: true, run: gone.is_some().then(|| tr("Uninstall", "Deinstallieren").into()), place: gone, ..Row::default() });
    }
    out.sort_by(|a, b| (&a.title, &a.sub).cmp(&(&b.title, &b.sub)));
    out.dedup();
    out
}

pub fn size_text(b: u64) -> String {
    let mb = b as f64 / 1048576.;
    if mb >= 1024. { format!("{:.1} GB", mb / 1024.) } else { format!("{mb:.0} MB") }
}

/// Writes a switch, then reads it back: the answer is what Windows has now.
pub fn set(place: &Place, value: &Val) -> Result<(), String> {
    let on = *value == Val::Bool(true);
    let say = |e: windows_core::Error| e.message();
    let now = match place {
        Place::Consent { cap, app } => {
            let k = CURRENT_USER.options().read().write().open(place_of(cap, app)).map_err(say)?;
            k.set_string("Value", if on { "Allow" } else { "Deny" }).map_err(say)?;
            k.get_string("Value").map_err(say)? == "Allow"
        }
        Place::Approved { list, name } => {
            let k = CURRENT_USER.create(format!(r"{APPROVED}\{list}")).map_err(say)?;
            k.set_bytes(name, Type::Bytes, &mark(on, unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() })).map_err(say)?;
            approved(CURRENT_USER, list, name)
        }
        Place::Task { app, task } => {
            let k = CURRENT_USER.options().read().write().open(format!(r"{TASKS}\{app}\{task}")).map_err(say)?;
            k.set_u32("State", if on { 2 } else { 1 }).map_err(say)?;
            k.get_u32("State").map_err(say)? == 2
        }
        Place::Radio { wifi } => return crate::status::set_radio(*wifi, on),
        Place::Hotspot => return crate::status::set_hotspot(on),
        Place::CheckUpdates => return crate::status::check_updates(),
        Place::Volume { input } => return live::set_volume(*input, value),
        Place::Mute { input } => return live::set_mute(*input, on),
        Place::Mode { device, w, h, hz } => return live::try_mode(device, *w, *h, *hz),
        Place::Turn { device, turn } => return live::try_turn(device, *turn),
        Place::Scale { device, step } => return screens::set_scale(device, *step),
        Place::Hdr { device } => return screens::set_hdr(device, on),
        Place::Main { device } => return screens::try_main(device),
        Place::Places(p) => return screens::try_places(p),
        Place::Show(s) => return screens::try_show(s),
        Place::Identify => {
            screens::identify();
            return Ok(());
        }
        Place::KeepMode => return live::keep_mode(),
        Place::RevertMode => {
            live::revert_mode();
            return Ok(());
        }
        other => return more::run(other, value).unwrap_or(Ok(())),
    };
    if now == on { Ok(()) } else { Err(tr("Windows did not keep the change", "Windows hat die Änderung nicht übernommen").into()) }
}

/// Windows' mark of a start-up entry: 2 on, 3 off with the time it was turned off.
fn mark(on: bool, now: windows::Win32::Foundation::FILETIME) -> [u8; 12] {
    let mut b = [0u8; 12];
    b[0] = if on { 2 } else { 3 };
    if !on {
        b[4..8].copy_from_slice(&now.dwLowDateTime.to_le_bytes());
        b[8..].copy_from_slice(&now.dwHighDateTime.to_le_bytes());
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_marks() {
        let t = windows::Win32::Foundation::FILETIME { dwLowDateTime: 0x01020304, dwHighDateTime: 5 };
        assert_eq!(mark(true, t), [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(mark(false, t), [3, 0, 0, 0, 4, 3, 2, 1, 5, 0, 0, 0]);
    }

    #[test]
    fn consent_places() {
        assert!(place_of("webcam", "").ends_with(r"ConsentStore\webcam"));
        assert!(place_of("webcam", "NonPackaged").ends_with(r"\webcam\NonPackaged"));
    }

    #[test]
    fn sizes() {
        assert_eq!(size_text(5 << 20), "5 MB");
        assert_eq!(size_text(3 << 29), "1.5 GB");
    }
}
