//! What Windows' own app draws itself and gives no handler for: accounts, power plans, the volume of apps, the wallpaper, tools.

use std::path::{Path, PathBuf};

use rs_engine::Val;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Media::Audio::{IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::NetworkManagement::NetManagement::*;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Power::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_core::{GUID, HSTRING, Interface as _, PCWSTR, PWSTR, w};
use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

use crate::native::{Pick, Place, Row};
use crate::prefs::tr;

// ------------------------------------------------------------ accounts

/// The one who is signed in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Me {
    pub name: String,
    /// The Microsoft account, when there is one.
    pub mail: Option<String>,
    pub picture: Option<PathBuf>,
    pub admin: bool,
    /// Signs in to Windows itself with the Microsoft account.
    pub online: bool,
}

struct User {
    login: String,
    name: String,
    admin: bool,
}

fn my_sid() -> Option<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut room = [0u64; 32];
        let mut n = 0;
        let got = GetTokenInformation(token, TokenUser, Some(room.as_mut_ptr().cast()), size_of_val(&room) as u32, &mut n);
        let _ = CloseHandle(token);
        got.ok()?;
        let mut s = PWSTR::null();
        ConvertSidToStringSidW((*room.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut s).ok()?;
        let out = s.to_string().ok();
        LocalFree(Some(HLOCAL(s.0.cast())));
        out
    }
}

/// The accounts of this PC that can sign in.
fn users() -> Vec<User> {
    const DISABLED: u32 = 2;
    let mut out = Vec::new();
    unsafe {
        let (mut data, mut n, mut total) = (std::ptr::null_mut(), 0, 0);
        if NetUserEnum(PCWSTR::null(), 20, FILTER_NORMAL_ACCOUNT, &mut data, u32::MAX, &mut n, &mut total, None) != 0 {
            return out;
        }
        for u in std::slice::from_raw_parts(data.cast::<USER_INFO_20>(), n as usize) {
            if u.usri20_flags.0 & DISABLED != 0 {
                continue;
            }
            let login = u.usri20_name.to_string().unwrap_or_default();
            let full = u.usri20_full_name.to_string().unwrap_or_default();
            let mut more = std::ptr::null_mut();
            let admin = NetUserGetInfo(PCWSTR::null(), u.usri20_name, 1, &mut more) == 0 && (*more.cast::<USER_INFO_1>()).usri1_priv == USER_PRIV_ADMIN;
            NetApiBufferFree(Some(more.cast()));
            out.push(User { name: if full.trim().is_empty() { login.clone() } else { full }, login, admin });
        }
        NetApiBufferFree(Some(data.cast()));
    }
    out
}

/// The name and the account Windows shows for this user. (The registry keeps every Microsoft account that was ever used here.)
fn shown() -> windows_core::Result<(String, String)> {
    use windows::System::{KnownUserProperties, User, UserType};
    let u = User::FindAllAsyncByType(UserType::LocalUser)?.join()?.GetAt(0)?;
    let get = |p: windows_core::Result<HSTRING>| -> windows_core::Result<String> { Ok(u.GetPropertyAsync(&p?)?.join()?.cast::<windows::Foundation::IPropertyValue>()?.GetString()?.to_string()) };
    Ok((get(KnownUserProperties::DisplayName()).unwrap_or_default(), get(KnownUserProperties::AccountName()).unwrap_or_default()))
}

fn online(login: &str) -> bool {
    unsafe {
        let mut data = std::ptr::null_mut();
        let yes = NetUserGetInfo(PCWSTR::null(), &HSTRING::from(login), 24, &mut data) == 0 && (*data.cast::<USER_INFO_24>()).usri24_internet_identity.as_bool();
        NetApiBufferFree(Some(data.cast()));
        yes
    }
}

/// Waits for Windows: not for the window's thread.
pub fn me() -> Me {
    let login = std::env::var("USERNAME").unwrap_or_default();
    let mine = users().into_iter().find(|u| u.login.eq_ignore_ascii_case(&login));
    let (name, mail) = shown().unwrap_or_default();
    let mail = Some(mail).filter(|m| m.contains('@'));
    let picture = my_sid().and_then(|sid| {
        let k = LOCAL_MACHINE.open(format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{sid}")).ok()?;
        ["Image448", "Image240", "Image192", "Image96"].into_iter().find_map(|n| k.get_string(n).ok()).map(PathBuf::from).filter(|p| p.exists())
    });
    let name = if name.trim().is_empty() { mine.as_ref().map_or(login.clone(), |u| u.name.clone()) } else { name };
    Me { name, mail, picture, admin: mine.is_some_and(|u| u.admin), online: online(&login) }
}

fn role(admin: bool) -> &'static str {
    if admin { tr("Administrator", "Administrator") } else { tr("Standard user", "Standardbenutzer") }
}

fn button(title: &str, sub: &str, label: &str, place: Place) -> Row {
    Row { title: title.into(), sub: sub.into(), run: Some(label.into()), place: Some(place), ..Row::default() }
}

pub fn my_account() -> Vec<Row> {
    let m = me();
    let open = tr("Open", "Öffnen");
    let kind = match (m.online, &m.mail) {
        (true, _) => tr("Microsoft account", "Microsoft-Konto"),
        (_, Some(_)) => tr("Local account, linked to a Microsoft account", "Lokales Konto, mit einem Microsoft-Konto verknüpft"),
        _ => tr("Local account", "Lokales Konto"),
    };
    let told = |title: &str, sub: String| Row { title: title.into(), sub, ..Row::default() };
    let mut out = vec![Row { head: Some(tr("Account", "Konto").into()), ..told(&m.name, m.mail.clone().unwrap_or_else(|| kind.into())) }];
    out.push(told(tr("Kind of account", "Art des Kontos"), format!("{kind} · {}", role(m.admin))));
    out.push(told(tr("Name of the user folder", "Name des Benutzerordners"), std::env::var("USERPROFILE").unwrap_or_default()));
    if m.mail.is_some() {
        out.push(button(tr("Manage the Microsoft account", "Microsoft-Konto verwalten"), tr("Opens account.microsoft.com in the browser", "Öffnet account.microsoft.com im Browser"), open, Place::Open("https://account.microsoft.com/".into())));
    }
    out.push(button(tr("Change the picture", "Bild ändern"), tr("Camera or a file, in Windows", "Kamera oder Datei, in Windows"), open, Place::Open("ms-settings:yourinfo".into())));
    out.push(button(tr("Lock", "Sperren"), "", tr("Lock", "Sperren"), Place::Lock));
    out.push(Row { ask: true, ..button(tr("Sign out", "Abmelden"), tr("Closes all apps; save your work first", "Schließt alle Apps. Speichere vorher deine Arbeit."), tr("Sign out", "Abmelden"), Place::SignOut) });
    out
}

pub fn other_users() -> Vec<Row> {
    let login = std::env::var("USERNAME").unwrap_or_default();
    let mut out: Vec<Row> = users()
        .into_iter()
        .map(|u| {
            let you = if u.login.eq_ignore_ascii_case(&login) { tr(" · you", " · du") } else { "" };
            let name = if u.name == u.login { String::new() } else { format!("{} · ", u.login) };
            Row { title: u.name, sub: format!("{name}{}{you}", role(u.admin)), ..Row::default() }
        })
        .collect();
    out.sort_by_key(|r| r.title.to_lowercase());
    if let Some(r) = out.first_mut() {
        r.head = Some(tr("Accounts on this PC", "Konten auf diesem PC").into());
    }
    let sub = tr("Windows' user accounts window asks for administrator rights", "Das Benutzerkonten-Fenster von Windows fragt nach Administratorrechten");
    out.push(button(tr("Add, remove, change role or password", "Hinzufügen, entfernen, Rolle oder Passwort ändern"), sub, tr("Manage", "Verwalten"), Place::Tool("netplwiz.exe", "")));
    out
}

// ------------------------------------------------------------ power

windows_core::link!("powrprof.dll" "system" fn PowerGetActualOverlayScheme(scheme: *mut GUID) -> u32);
windows_core::link!("powrprof.dll" "system" fn PowerSetActiveOverlayScheme(scheme: GUID) -> u32);

/// The power modes of Windows' own page: overlays over the plan.
fn modes() -> [(GUID, &'static str); 3] {
    [
        (GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a), tr("Best power efficiency", "Beste Energieeffizienz")),
        (GUID::zeroed(), tr("Balanced", "Ausbalanciert")),
        (GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238), tr("Best performance", "Beste Leistung")),
    ]
}

fn plans() -> Vec<(GUID, String)> {
    let mut out = Vec::new();
    for i in 0..32 {
        let mut id = GUID::zeroed();
        let mut n = size_of::<GUID>() as u32;
        if unsafe { PowerEnumerate(None, None, None, ACCESS_SCHEME, i, Some((&raw mut id).cast()), &mut n) }.0 != 0 {
            break;
        }
        let mut name = [0u16; 256];
        let mut n = size_of_val(&name) as u32;
        if unsafe { PowerReadFriendlyName(None, Some(&id), None, None, Some(name.as_mut_ptr().cast()), &mut n) }.0 == 0 {
            out.push((id, crate::live::text(&name)));
        }
    }
    out
}

fn plan_now() -> Option<GUID> {
    unsafe {
        let mut p = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut p).0 != 0 || p.is_null() {
            return None;
        }
        let id = *p;
        LocalFree(Some(HLOCAL(p.cast())));
        Some(id)
    }
}

/// Runs on mains only: what is for the battery means nothing here.
pub fn no_battery() -> bool {
    const NONE: u8 = 128;
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.BatteryFlag != 255 && s.BatteryFlag & NONE != 0
}

pub fn power() -> Vec<Row> {
    let mut out = Vec::new();
    let mut now = GUID::zeroed();
    if unsafe { PowerGetActualOverlayScheme(&mut now) } == 0 {
        let at = modes().iter().position(|m| m.0 == now);
        let options = modes().into_iter().map(|m| (m.1.into(), Place::PowerMode(m.0))).collect();
        out.push(Row { title: tr("Power mode", "Energiemodus").into(), sub: tr("Works with the balanced plan", "Wirkt mit dem Plan „Ausbalanciert“").into(), pick: Some(Pick { options, now: at }), ..Row::default() });
    }
    let all = plans();
    let now = plan_now();
    let at = all.iter().position(|p| Some(p.0) == now);
    let options: Vec<_> = all.into_iter().map(|p| (p.1, Place::PowerPlan(p.0))).collect();
    if !options.is_empty() {
        out.push(Row { title: tr("Power plan", "Energiesparplan").into(), pick: Some(Pick { options, now: at }), ..Row::default() });
    }
    if let Some(r) = out.first_mut() {
        r.head = Some(tr("Power", "Energie").into());
    }
    out
}

// ------------------------------------------------------------ the volume of each app

fn sessions() -> windows_core::Result<Vec<(u32, ISimpleAudioVolume)>> {
    let mut out = Vec::new();
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let m: IAudioSessionManager2 = all.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
        let list = m.GetSessionEnumerator()?;
        for i in 0..list.GetCount()? {
            let s = list.GetSession(i)?;
            // (the system sounds and ended apps have no program)
            let pid = s.cast::<IAudioSessionControl2>()?.GetProcessId().unwrap_or(0);
            if pid != 0 {
                out.push((pid, s.cast()?));
            }
        }
    }
    Ok(out)
}

fn program(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut path, mut n) = ([0u16; 1024], 1024);
        let got = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        got.ok()?;
        Path::new(&String::from_utf16_lossy(&path[..n as usize])).file_stem().map(|s| s.to_string_lossy().into_owned())
    }
}

pub fn mixer() -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for (pid, v) in sessions().unwrap_or_default() {
        let (Some(name), Ok(level)) = (program(pid), unsafe { v.GetMasterVolume() }) else { continue };
        if !out.iter().any(|r| r.title == name) {
            out.push(Row { title: name.clone(), level: Some((level * 100.).round() as f64), place: Some(Place::AppVolume { app: name }), ..Row::default() });
        }
    }
    out.sort_by_key(|r| r.title.to_lowercase());
    if let Some(r) = out.first_mut() {
        r.head = Some(tr("Volume of each app", "Lautstärke pro App").into());
    }
    out
}

// ------------------------------------------------------------ wallpaper

fn desktop() -> windows_core::Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

pub fn wallpaper() -> Option<PathBuf> {
    let d = desktop().ok()?;
    let one = |monitor: PCWSTR| unsafe {
        let p = d.GetWallpaper(monitor).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s.filter(|s| !s.is_empty()).map(PathBuf::from).filter(|p| p.exists())
    };
    // (empty when the displays have different ones)
    one(PCWSTR::null()).or_else(|| unsafe {
        let id = d.GetMonitorDevicePathAt(0).ok()?;
        let p = one(PCWSTR(id.0));
        CoTaskMemFree(Some(id.0.cast()));
        p
    })
}

pub fn background() -> Vec<Row> {
    let mut out = Vec::new();
    if let Some(now) = wallpaper() {
        out.push(Row { head: Some(tr("Picture", "Bild").into()), title: now.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), sub: tr("On the desktop now", "Jetzt auf dem Desktop").into(), picture: Some(now), ..Row::default() });
    }
    let recent = CURRENT_USER.open(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers").ok();
    let recent = (0..5).filter_map(|i| recent.as_ref()?.get_string(format!("BackgroundHistoryPath{i}")).ok()).map(PathBuf::from).filter(|p| p.exists());
    let recent: Vec<(PathBuf, Place)> = recent.map(|p| (p.clone(), Place::Wallpaper(p))).collect();
    if !recent.is_empty() {
        out.push(Row { title: tr("Recent pictures", "Zuletzt verwendete Bilder").into(), pictures: recent, ..Row::default() });
    }
    out.push(button(tr("Choose a photo", "Foto auswählen"), "", tr("Browse", "Durchsuchen"), Place::BrowseWallpaper));
    out
}

pub fn set_wallpaper(p: &Path) -> Result<(), String> {
    desktop().and_then(|d| unsafe { d.SetWallpaper(PCWSTR::null(), &HSTRING::from(p)) }).map_err(|e| e.message())
}

// ------------------------------------------------------------ Windows' own tools

/// `(name, program in System32, arguments)` for a page.
fn tools_of(uri: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    let devices = (tr("Device Manager", "Geräte-Manager"), "devmgmt.msc", "");
    let adapters = (tr("Network connections", "Netzwerkverbindungen"), "control.exe", "ncpa.cpl");
    match uri {
        "display" => vec![(tr("Calibrate the colours", "Farben kalibrieren"), "dccw.exe", ""), (tr("Adjust ClearType text", "ClearType-Text anpassen"), "cttune.exe", "")],
        "sound" => vec![(tr("Sound control panel", "Sound-Systemsteuerung"), "control.exe", "mmsys.cpl")],
        "powersleep" => vec![(tr("Power options", "Energieoptionen"), "control.exe", "powercfg.cpl")],
        "storagesense" => vec![(tr("Disk Cleanup", "Datenträgerbereinigung"), "cleanmgr.exe", ""), (tr("Optimise drives", "Laufwerke optimieren"), "dfrgui.exe", ""), (tr("Disk Management", "Datenträgerverwaltung"), "diskmgmt.msc", "")],
        "optionalfeatures" => vec![(tr("Windows features on or off", "Windows-Features aktivieren oder deaktivieren"), "OptionalFeatures.exe", "")],
        "developers" => vec![(tr("Services", "Dienste"), "services.msc", ""), (tr("Event Viewer", "Ereignisanzeige"), "eventvwr.msc", ""), (tr("Task Scheduler", "Aufgabenplanung"), "taskschd.msc", "")],
        "recovery" => vec![(tr("System Restore", "Systemwiederherstellung"), "rstrui.exe", ""), (tr("Create a recovery drive", "Wiederherstellungslaufwerk erstellen"), "RecoveryDrive.exe", "")],
        "about" => vec![
            devices,
            (tr("Computer name", "Computername"), "SystemPropertiesComputerName.exe", ""),
            (tr("Advanced system settings", "Erweiterte Systemeinstellungen"), "SystemPropertiesAdvanced.exe", ""),
            (tr("System protection", "Computerschutz"), "SystemPropertiesProtection.exe", ""),
            (tr("System information", "Systeminformationen"), "msinfo32.exe", ""),
        ],
        "connecteddevices" | "usb" => vec![devices],
        "printers" => vec![(tr("Devices and printers", "Geräte und Drucker"), "control.exe", "printers")],
        "mousetouchpad" => vec![(tr("More mouse options", "Weitere Mausoptionen"), "control.exe", "main.cpl")],
        "devices-keyboard" => vec![(tr("Repeat rate and delay", "Wiederholrate und Verzögerung"), "control.exe", "keyboard")],
        "network-wifi" | "network-ethernet" | "network-advancedsettings" => vec![adapters],
        "network-proxy" => vec![(tr("Internet options", "Internetoptionen"), "control.exe", "inetcpl.cpl,,4")],
        "themes" => vec![(tr("Desktop icons", "Desktopsymbole"), "control.exe", "desk.cpl,,0"), (tr("System sounds", "Systemsounds"), "control.exe", "mmsys.cpl,,2"), (tr("Mouse pointers", "Mauszeiger"), "control.exe", "main.cpl,,1")],
        "lockscreen" => vec![(tr("Screen saver", "Bildschirmschoner"), "control.exe", "desk.cpl,,1")],
        "fonts" => vec![(tr("Fonts folder", "Schriftarten-Ordner"), "control.exe", "fonts")],
        "startupapps" => vec![(tr("Task Manager", "Task-Manager"), "Taskmgr.exe", "/0 /startup")],
        "signinoptions" => vec![(tr("Saved passwords (Credential Manager)", "Gespeicherte Passwörter (Anmeldeinformationsverwaltung)"), "control.exe", "/name Microsoft.CredentialManager")],
        "dateandtime" => vec![(tr("Date and time, more clocks", "Datum und Uhrzeit, weitere Uhren"), "control.exe", "timedate.cpl")],
        "regionlanguage" => vec![(tr("Region formats", "Regionsformate"), "control.exe", "intl.cpl")],
        _ => Vec::new(),
    }
}

pub fn tools(uri: &str) -> Vec<Row> {
    let all = tools_of(uri).into_iter().map(|(name, file, args)| Row { last: true, ..button(name, "", tr("Open", "Öffnen"), Place::Tool(file, args)) });
    let mut out: Vec<Row> = all.collect();
    if let Some(r) = out.first_mut() {
        r.head = Some(tr("Windows tools", "Windows-Werkzeuge").into());
    }
    out
}

fn system32() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32")
}

fn launch(what: &HSTRING, args: &str) -> Result<(), String> {
    let r = unsafe { ShellExecuteW(None, w!("open"), what, &HSTRING::from(args), None, SW_SHOWNORMAL) };
    match r.0 as usize {
        n if n > 32 => Ok(()),
        5 => Err(tr("Not allowed or cancelled", "Nicht erlaubt oder abgebrochen").into()),
        n => Err(format!("{} ({n})", tr("Windows could not open it", "Windows konnte es nicht öffnen"))),
    }
}

/// Splits an uninstall command: the program in quotes, or everything up to `.exe`.
fn split(command: &str) -> Option<(String, String)> {
    let c = command.trim();
    if let Some(rest) = c.strip_prefix('"') {
        let (exe, args) = rest.split_once('"')?;
        return Some((exe.into(), args.trim().into()));
    }
    let end = c.to_ascii_lowercase().find(".exe")? + 4;
    c.is_char_boundary(end).then(|| (c[..end].into(), c[end..].trim().into()))
}

/// Windows Installer is told to change a program by default; here it is meant to go.
fn removal(command: &str) -> Option<(String, String)> {
    let (exe, args) = split(command)?;
    if exe.to_ascii_lowercase().trim_end_matches(".exe").ends_with("msiexec") {
        let args = args.replace("/I{", "/X{").replace("/i{", "/X{").replace("/I {", "/X{").replace("/i {", "/X{");
        return Some((system32().join("msiexec.exe").to_string_lossy().into_owned(), args));
    }
    Some((exe, args))
}

fn remove_package(name: &str) -> windows_core::Result<()> {
    let r = windows::Management::Deployment::PackageManager::new()?.RemovePackageAsync(&HSTRING::from(name))?.join()?;
    r.ExtendedErrorCode()?.ok()
}

/// What a button or a choice of these rows does. `None`: not one of them.
pub fn run(place: &Place, value: &Val) -> Option<Result<(), String>> {
    Some(match place {
        Place::Tool(file, args) => launch(&HSTRING::from(system32().join(file).as_path()), args),
        Place::Open(uri) => launch(&HSTRING::from(uri.as_str()), ""),
        Place::Lock => unsafe { windows::Win32::System::Shutdown::LockWorkStation() }.map_err(|e| e.message()),
        Place::SignOut => launch(&HSTRING::from(system32().join("shutdown.exe").as_path()), "/l"),
        Place::Uninstall(c) => removal(c).ok_or_else(|| tr("Its uninstall command is not readable", "Der Deinstallationsbefehl ist nicht lesbar").to_string()).and_then(|(exe, args)| launch(&HSTRING::from(exe), &args)),
        Place::RemovePackage(name) => remove_package(name).map_err(|e| e.message()),
        Place::Wallpaper(p) => set_wallpaper(p),
        Place::PowerMode(id) => match unsafe { PowerSetActiveOverlayScheme(*id) } {
            0 => Ok(()),
            n => Err(windows_core::Error::from_hresult(windows_core::HRESULT::from_win32(n)).message()),
        },
        Place::PowerPlan(id) => match unsafe { PowerSetActiveScheme(None, Some(id)) }.0 {
            0 => Ok(()),
            n => Err(windows_core::Error::from_hresult(windows_core::HRESULT::from_win32(n)).message()),
        },
        Place::AppVolume { app } => {
            let Val::Int(n) = value else { return Some(Err("not a level".into())) };
            let level = (*n as f32 / 100.).clamp(0., 1.);
            // (all of its sessions: some apps have several)
            sessions().map_err(|e| e.message()).and_then(|all| {
                let mine: Vec<_> = all.into_iter().filter(|(pid, _)| program(*pid).as_ref() == Some(app)).collect();
                mine.iter().try_for_each(|(_, v)| unsafe { v.SetMasterVolume(level, std::ptr::null()) }).map_err(|e| e.message())
            })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_commands() {
        let s = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(split(r#""C:\Program Files\A\un.exe" /S x"#), s(r"C:\Program Files\A\un.exe", "/S x"));
        assert_eq!(split(r"C:\Program Files\A\un.exe _?=C:\x"), s(r"C:\Program Files\A\un.exe", r"_?=C:\x"));
        assert_eq!(split("nothing"), None);
        let (exe, args) = removal("MsiExec.exe /I{12-34}").unwrap();
        assert!(exe.ends_with(r"System32\msiexec.exe") && args == "/X{12-34}", "{exe} {args}");
    }

    #[test]
    fn every_tool_is_there() {
        for c in crate::layout::cats() {
            for p in &c.pages {
                for (name, file, _) in tools_of(&p.uri["ms-settings:".len()..]) {
                    assert!(system32().join(file).exists(), "{name}: {file}");
                }
            }
        }
    }

    /// Reads only.
    #[test]
    fn accounts_and_power() {
        let _ = unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) };
        assert!(!me().name.is_empty() && !users().is_empty() && my_sid().is_some_and(|s| s.starts_with("S-1-")));
        assert!(plan_now().is_some_and(|n| plans().iter().any(|p| p.0 == n)));
        // (each gets what it has already)
        assert!(run(&Place::PowerPlan(plan_now().unwrap()), &Val::None).unwrap().is_ok());
        let mut mode = GUID::zeroed();
        if unsafe { PowerGetActualOverlayScheme(&mut mode) } == 0 {
            assert_eq!(run(&Place::PowerMode(mode), &Val::None), Some(Ok(())));
        }
        assert!(sessions().is_ok() || crate::live::sound().is_empty());
    }
}
