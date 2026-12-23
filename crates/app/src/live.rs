//! What the Settings app draws with its own code instead of a handler: display modes, volume, this PC, drives, network.

use std::collections::BTreeSet;
use std::sync::Mutex;

use rs_engine::Val;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole, eRender};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::SystemInformation::GetPhysicallyInstalledSystemMemory;
use windows_core::{HSTRING, PCWSTR};
use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

use crate::native::{Pick, Place, Row, size_text};
use crate::prefs::tr;

pub fn text(w: &[u16]) -> String {
    String::from_utf16_lossy(&w[..w.iter().position(|c| *c == 0).unwrap_or(w.len())])
}

fn told(title: &str, sub: impl Into<String>) -> Row {
    Row { title: title.into(), sub: sub.into(), ..Row::default() }
}

// ------------------------------------------------------------ displays

fn mode(device: &str, which: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { EnumDisplaySettingsExW(&HSTRING::from(device), which, &mut m, ENUM_DISPLAY_SETTINGS_FLAGS(0)) }.as_bool().then_some(m)
}

/// `(width, height, Hz)` of everything this display can show.
fn modes(device: &str) -> BTreeSet<(u32, u32, u32)> {
    (0..).map_while(|i| mode(device, ENUM_DISPLAY_SETTINGS_MODE(i))).filter(|m| m.dmBitsPerPel == 32).map(|m| (m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency)).collect()
}

/// The rate for a new resolution: the one of now where it can, else the best below it, else the best.
fn rate_for(all: &BTreeSet<(u32, u32, u32)>, w: u32, h: u32, now: u32) -> Option<u32> {
    let rates: Vec<u32> = all.iter().filter(|m| (m.0, m.1) == (w, h)).map(|m| m.2).collect();
    rates.iter().copied().filter(|r| *r <= now).max().or_else(|| rates.into_iter().max())
}

/// Resolution, rate and direction of one display.
pub fn modes_of(device: &str) -> Vec<Row> {
    let Some(now) = mode(device, ENUM_CURRENT_SETTINGS) else { return Vec::new() };
    let (w, h, hz) = (now.dmPelsWidth, now.dmPelsHeight, now.dmDisplayFrequency);
    let all = modes(device);
    let sizes: BTreeSet<(u32, u32)> = all.iter().map(|m| (m.0, m.1)).collect();
    let sizes: Vec<(u32, u32)> = sizes.into_iter().rev().collect();
    let place = |w, h, hz| Place::Mode { device: device.into(), w, h, hz };
    let options = sizes.iter().map(|(a, b)| (format!("{a} × {b}"), place(*a, *b, rate_for(&all, *a, *b, hz).unwrap_or(hz)))).collect();
    let size = Row { title: tr("Resolution", "Auflösung").into(), pick: Some(Pick { options, now: sizes.iter().position(|s| *s == (w, h)) }), ..Row::default() };
    let rates: Vec<u32> = all.iter().filter(|m| (m.0, m.1) == (w, h)).map(|m| m.2).rev().collect();
    let options = rates.iter().map(|r| (format!("{r} Hz"), place(w, h, *r))).collect();
    let rate = Row { title: tr("Refresh rate", "Bildwiederholrate").into(), pick: Some(Pick { options, now: rates.iter().position(|r| *r == hz) }), ..Row::default() };
    let ways = [tr("Landscape", "Querformat"), tr("Portrait", "Hochformat"), tr("Landscape (flipped)", "Querformat (gedreht)"), tr("Portrait (flipped)", "Hochformat (gedreht)")];
    let options = ways.iter().zip(0..).map(|(n, turn)| (n.to_string(), Place::Turn { device: device.into(), turn })).collect();
    let turn = unsafe { now.Anonymous1.Anonymous2.dmDisplayOrientation }.0 as usize;
    let way = Row { title: tr("Orientation", "Ausrichtung").into(), pick: Some(Pick { options, now: (turn < 4).then_some(turn) }), ..Row::default() };
    vec![size, rate, way]
}

/// The display that shows a mode the user has not kept yet.
static TRIAL: Mutex<Option<String>> = Mutex::new(None);

/// Shows a mode without storing it: until it is kept, Windows still knows the old one.
pub fn try_mode(device: &str, w: u32, h: u32, hz: u32) -> Result<(), String> {
    trial(device, |m| {
        (m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency) = (w, h, hz);
        m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
    })
}

/// Turns the picture by quarters.
pub fn try_turn(device: &str, turn: u32) -> Result<(), String> {
    trial(device, |m| {
        let old = unsafe { m.Anonymous1.Anonymous2.dmDisplayOrientation }.0;
        if (old + turn) % 2 == 1 {
            std::mem::swap(&mut m.dmPelsWidth, &mut m.dmPelsHeight);
        }
        m.Anonymous1.Anonymous2.dmDisplayOrientation = DEVMODE_DISPLAY_ORIENTATION(turn);
        m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYORIENTATION;
    })
}

fn trial(device: &str, change: impl FnOnce(&mut DEVMODEW)) -> Result<(), String> {
    let no = || tr("The display cannot show this", "Der Bildschirm kann das nicht anzeigen").to_string();
    let mut m = mode(device, ENUM_CURRENT_SETTINGS).ok_or_else(no)?;
    change(&mut m);
    let d = HSTRING::from(device);
    unsafe {
        if ChangeDisplaySettingsExW(&d, Some(&m), None::<HWND>, CDS_TEST, None) != DISP_CHANGE_SUCCESSFUL {
            return Err(no());
        }
        *TRIAL.lock().unwrap_or_else(|e| e.into_inner()) = Some(device.into());
        if ChangeDisplaySettingsExW(&d, Some(&m), None::<HWND>, CDS_TYPE(0), None) != DISP_CHANGE_SUCCESSFUL {
            revert_mode();
            return Err(no());
        }
    }
    Ok(())
}

pub fn keep_mode() -> Result<(), String> {
    if let Some(r) = crate::screens::keep() {
        // (that stored everything as it is now)
        TRIAL.lock().unwrap_or_else(|e| e.into_inner()).take();
        return r;
    }
    let Some(device) = TRIAL.lock().unwrap_or_else(|e| e.into_inner()).take() else { return Ok(()) };
    let failed = || tr("Windows did not store the display mode", "Windows hat den Anzeigemodus nicht gespeichert").to_string();
    let m = mode(&device, ENUM_CURRENT_SETTINGS).ok_or_else(failed)?;
    let r = unsafe { ChangeDisplaySettingsExW(&HSTRING::from(&device), Some(&m), None::<HWND>, CDS_UPDATEREGISTRY, None) };
    if r == DISP_CHANGE_SUCCESSFUL { Ok(()) } else { Err(failed()) }
}

/// Back to the stored mode (also when the app closes in the middle of a trial).
pub fn revert_mode() {
    crate::screens::revert();
    if let Some(device) = TRIAL.lock().unwrap_or_else(|e| e.into_inner()).take() {
        unsafe { ChangeDisplaySettingsExW(&HSTRING::from(device), None, None::<HWND>, CDS_TYPE(0), None) };
    }
}

// ------------------------------------------------------------ sound

fn volume(input: bool) -> windows_core::Result<IAudioEndpointVolume> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(if input { eCapture } else { eRender }, eConsole)?.Activate(CLSCTX_ALL, None)
    }
}

pub fn sound() -> Vec<Row> {
    let mut out = Vec::new();
    for (input, level, mute) in [(false, tr("Output volume", "Ausgabelautstärke"), tr("Mute output", "Ausgabe stumm")), (true, tr("Input volume", "Eingabelautstärke"), tr("Mute input", "Eingabe stumm"))] {
        let Ok(v) = volume(input) else { continue };
        if let (Ok(l), Ok(m)) = unsafe { (v.GetMasterVolumeLevelScalar(), v.GetMute()) } {
            out.push(Row { title: level.into(), level: Some((l * 100.).round() as f64), place: Some(Place::Volume { input }), ..Row::default() });
            out.push(Row { title: mute.into(), on: Some(m.as_bool()), place: Some(Place::Mute { input }), ..Row::default() });
        }
    }
    out
}

pub fn set_volume(input: bool, v: &Val) -> Result<(), String> {
    let Val::Int(n) = v else { return Err("not a level".into()) };
    volume(input).and_then(|e| unsafe { e.SetMasterVolumeLevelScalar((*n as f32 / 100.).clamp(0., 1.), std::ptr::null()) }).map_err(|e| e.message())
}

pub fn set_mute(input: bool, on: bool) -> Result<(), String> {
    volume(input).and_then(|e| unsafe { e.SetMute(on, std::ptr::null()) }).map_err(|e| e.message())
}

// ------------------------------------------------------------ this PC

pub fn about() -> Vec<Row> {
    let mut out = Vec::new();
    let read = |key: &str, name: &str| LOCAL_MACHINE.open(key).ok()?.get_string(name).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let mut put = |title: &str, sub: Option<String>| out.extend(sub.map(|s| told(title, s)));
    const NT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    const BIOS: &str = r"HARDWARE\DESCRIPTION\System\BIOS";
    put(tr("Device name", "Gerätename"), std::env::var("COMPUTERNAME").ok());
    put(tr("Processor", "Prozessor"), read(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString"));
    let mut kb = 0;
    let ram = unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) }.ok().map(|_| format!("{} GB", kb >> 20));
    put(tr("Installed RAM", "Installierter RAM"), ram);
    let mut cards = BTreeSet::new();
    let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    for i in 0.. {
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), i, &mut d, 0) }.as_bool() {
            break;
        }
        cards.insert(text(&d.DeviceString));
    }
    put(tr("Graphics card", "Grafikkarte"), Some(cards.into_iter().collect::<Vec<_>>().join(", ")).filter(|s| !s.is_empty()));
    put(tr("Mainboard", "Mainboard"), [read(BIOS, "BaseBoardManufacturer"), read(BIOS, "BaseBoardProduct")].into_iter().flatten().reduce(|a, b| format!("{a} {b}")));
    put("BIOS", read(BIOS, "BIOSVersion"));
    let build = read(NT, "CurrentBuild").unwrap_or_default();
    // (the registry still says 10 on Windows 11)
    let edition = read(NT, "ProductName").map(|n| if build.parse::<u32>().is_ok_and(|b| b >= 22000) { n.replace("Windows 10", "Windows 11") } else { n });
    put(tr("Edition", "Edition"), edition);
    put(tr("Version", "Version"), read(NT, "DisplayVersion"));
    let ubr = LOCAL_MACHINE.open(NT).ok().and_then(|k| k.get_u32("UBR").ok()).unwrap_or(0);
    put(tr("OS build", "Betriebssystembuild"), Some(format!("{build}.{ubr}")));
    out
}

pub fn drives() -> Vec<Row> {
    const FIXED: [u32; 2] = [2, 3]; // removable, fixed
    let all = unsafe { GetLogicalDrives() };
    let letters = (0..26u8).filter(|i| all & (1 << i) != 0).map(|i| (b'A' + i) as char);
    letters
        .filter_map(|l| {
            let root = HSTRING::from(format!("{l}:\\"));
            if !FIXED.contains(&unsafe { GetDriveTypeW(&root) }) {
                return None;
            }
            let (mut free, mut total, mut name) = (0, 0, [0u16; 64]);
            unsafe {
                GetDiskFreeSpaceExW(&root, None, Some(&mut total), Some(&mut free)).ok()?;
                let _ = GetVolumeInformationW(&root, Some(&mut name), None, None, None, None);
            }
            let used = if total == 0 { 0 } else { (total - free) * 100 / total };
            let sub = format!("{} {} {} · {used} % {}", size_text(free), tr("free of", "frei von"), size_text(total), tr("used", "belegt"));
            let name = Some(text(&name)).filter(|n| !n.is_empty()).unwrap_or_else(|| tr("Local disk", "Lokaler Datenträger").into());
            Some(Row { bar: Some(used as f32 / 100.), ..told(&format!("{name} ({l}:)"), sub) })
        })
        .collect()
}

/// The network adapters of one make (6 = cable, 71 = Wi-Fi).
pub fn network(make: u32) -> Vec<Row> {
    let mut out = Vec::new();
    let mut size = 32 * 1024u32;
    let mut room: Vec<u64> = Vec::new();
    unsafe {
        for _ in 0..3 {
            room.resize(size as usize / 8 + 1, 0);
            match GetAdaptersAddresses(AF_UNSPEC.0 as u32, GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_INCLUDE_GATEWAYS, None, Some(room.as_mut_ptr().cast()), &mut size) {
                0 => break,
                111 => continue, // (the room was too small, `size` now says how much it takes)
                _ => return out,
            }
        }
        let mut at = room.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while let Some(a) = at.as_ref() {
            at = a.Next;
            if a.IfType != make {
                continue;
            }
            let up = a.OperStatus == IfOperStatusUp;
            let mut parts = vec![if up { tr("Connected", "Verbunden") } else { tr("Not connected", "Nicht verbunden") }.to_string(), a.Description.to_string().unwrap_or_default()];
            let mut u = a.FirstUnicastAddress;
            while let (true, Some(x)) = (up, u.as_ref()) {
                u = x.Next;
                let s = x.Address.lpSockaddr;
                let Some(family) = s.as_ref().map(|s| s.sa_family) else { continue };
                if family == AF_INET {
                    parts.push(std::net::Ipv4Addr::from((*s.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr.to_ne_bytes()).to_string());
                } else if family == AF_INET6 {
                    parts.push(std::net::Ipv6Addr::from((*s.cast::<SOCKADDR_IN6>()).sin6_addr.u.Byte).to_string());
                }
            }
            if up && a.ReceiveLinkSpeed != u64::MAX {
                parts.push(format!("{} Mbit/s", a.ReceiveLinkSpeed / 1_000_000));
            }
            out.push(told(&a.FriendlyName.to_string().unwrap_or_default(), parts.join(" · ")));
        }
    }
    out
}

pub fn fonts() -> Vec<Row> {
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
    let names: BTreeSet<String> = [LOCAL_MACHINE, CURRENT_USER].into_iter().filter_map(|r| r.open(key).ok()).flat_map(|k| k.values().into_iter().flatten().map(|v| v.0).collect::<Vec<_>>()).collect();
    names.into_iter().map(|n| told(&n, "")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_size_keeps_the_rate_where_it_can() {
        let all = BTreeSet::from([(1920, 1080, 60), (1920, 1080, 144), (800, 600, 75)]);
        assert_eq!(rate_for(&all, 1920, 1080, 144), Some(144));
        assert_eq!(rate_for(&all, 1920, 1080, 120), Some(60));
        assert_eq!(rate_for(&all, 800, 600, 60), Some(75));
        assert_eq!(rate_for(&all, 1, 1, 60), None);
    }

    /// Reads only: what this PC says has to make sense.
    #[test]
    fn this_pc() {
        let _ = unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) };
        assert!(about().len() >= 5);
        assert!(!drives().is_empty());
        for r in sound() {
            assert!(r.on.is_some() || r.level.is_some_and(|l| (0. ..=100.).contains(&l)));
        }
    }

    /// Writes the volume it just read.
    #[test]
    fn volume_round_trip() {
        let _ = unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) };
        if let Some(l) = sound().iter().find_map(|r| r.level) {
            set_volume(false, &Val::Int(l as i64)).expect("the volume takes its own value");
            assert_eq!(sound().iter().find_map(|r| r.level), Some(l));
        }
    }
}
