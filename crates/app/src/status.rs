//! What the overview pages show beside the names of the pages: whether radios are on, the connection, and which hardware is there at all.

use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Foundation::DateTime;
use windows::Networking::Connectivity::*;
use windows::Networking::NetworkOperators::{NetworkOperatorTetheringManager, TetheringOperationStatus, TetheringOperationalState};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::UpdateAgent::{AutomaticUpdates, IAutomaticUpdates2};
use windows::Win32::UI::Input::*;
use windows_core::{GUID, Interface as _};
use windows_registry::LOCAL_MACHINE;

use crate::prefs::tr;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub wifi: bool,
    pub name: String,
    pub secured: bool,
    pub internet: bool,
    pub public: bool,
    pub band: String,
    pub used: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// `None`: this PC has none.
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub hotspot: Option<bool>,
    pub airplane: Option<bool>,
    pub net: Option<Net>,
    pub cable: bool,
    pub cellular: bool,
    pub touchpad: bool,
    pub touch: bool,
    pub wheel: bool,
    pub model: String,
    /// When Windows last looked for updates.
    pub checked: Option<String>,
}

impl Status {
    /// Pages Windows leaves out on a PC without the hardware for them.
    pub fn hides(&self, uri: &str) -> bool {
        match uri.trim_start_matches("ms-settings:") {
            "network-wifi" => self.wifi.is_none(),
            "network-ethernet" => !self.cable,
            "network-cellular" => !self.cellular,
            "network-directaccess" => LOCAL_MACHINE.open(r"SOFTWARE\Policies\Microsoft\Windows\NetworkConnectivityAssistant").is_err(),
            "network-mobilehotspot" => self.hotspot.is_none(),
            "network-airplanemode" => self.airplane.is_none(),
            "devices-touchpad" => !self.touchpad,
            "devices-touch" => !self.touch,
            "wheel" => !self.wheel,
            _ => false,
        }
    }
}

/// The figures that take Windows a while are kept for a minute.
#[derive(Default)]
pub struct Looker {
    slow: Option<(std::time::Instant, String, Option<String>, Option<String>)>,
}

impl Looker {
    pub fn look(&mut self) -> Status {
        let mut s = Status { model: model(), ..Status::default() };
        for r in Radio::GetRadiosAsync().and_then(|a| a.join()).into_iter().flatten() {
            let on = r.State().is_ok_and(|s| s == RadioState::On);
            match r.Kind() {
                Ok(RadioKind::WiFi) => s.wifi = Some(on),
                Ok(RadioKind::Bluetooth) => s.bluetooth = Some(on),
                Ok(RadioKind::MobileBroadband) => s.cellular = true,
                _ => {}
            }
        }
        if s.wifi.is_some() || s.bluetooth.is_some() || s.cellular {
            s.airplane = Some(LOCAL_MACHINE.open(r"SYSTEM\CurrentControlSet\Control\RadioManagement\SystemRadioState").and_then(|k| k.get_u32("")).is_ok_and(|v| v != 0));
        }
        s.cable = cable();
        (s.touchpad, s.touch, s.wheel) = pointers();
        s.hotspot = tethering().and_then(|m| m.TetheringOperationalState().ok()).map(|t| matches!(t, TetheringOperationalState::On | TetheringOperationalState::InTransition));
        if let Ok(p) = NetworkInformation::GetInternetConnectionProfile() {
            let mut n = net(&p).unwrap_or_default();
            if self.slow.as_ref().is_none_or(|(at, name, ..)| at.elapsed().as_secs() > 60 || *name != n.name) {
                self.slow = Some((std::time::Instant::now(), n.name.clone(), used(&p).ok().map(size), checked()));
            }
            n.used = self.slow.as_ref().and_then(|x| x.2.clone());
            s.net = Some(n);
        } else if self.slow.as_ref().is_none_or(|x| x.0.elapsed().as_secs() > 60) {
            self.slow = Some((std::time::Instant::now(), String::new(), None, checked()));
        }
        s.checked = self.slow.as_ref().and_then(|x| x.3.clone());
        s
    }
}

fn net(p: &ConnectionProfile) -> windows_core::Result<Net> {
    let wifi = p.IsWlanConnectionProfile().unwrap_or(false);
    let id = p.NetworkAdapter()?.NetworkItem()?.NetworkId()?;
    let profile = LOCAL_MACHINE.open(format!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\NetworkList\Profiles\{{{id:?}}}"));
    Ok(Net {
        wifi,
        name: p.ProfileName()?.to_string(),
        secured: wifi && p.NetworkSecuritySettings().and_then(|s| s.NetworkAuthenticationType()).is_ok_and(|a| a != NetworkAuthenticationType::Open80211 && a != NetworkAuthenticationType::None),
        internet: p.GetNetworkConnectivityLevel().is_ok_and(|l| l == NetworkConnectivityLevel::InternetAccess),
        public: profile.and_then(|k| k.get_u32("Category")).unwrap_or(0) == 0,
        band: if wifi { band().unwrap_or_default().into() } else { String::new() },
        used: None,
    })
}

fn used(p: &ConnectionProfile) -> windows_core::Result<u64> {
    let t = unsafe { GetSystemTimeAsFileTime() };
    let now = (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64;
    let any = NetworkUsageStates { Roaming: TriStates::DoNotCare, Shared: TriStates::DoNotCare };
    let all = p.GetNetworkUsageAsync(DateTime { UniversalTime: now - 30 * 86_400 * 10_000_000 }, DateTime { UniversalTime: now }, DataUsageGranularity::Total, any)?.join()?;
    Ok(all.into_iter().map(|u| u.BytesSent().unwrap_or(0) + u.BytesReceived().unwrap_or(0)).sum())
}

fn size(b: u64) -> String {
    let gb = b as f64 / (1u64 << 30) as f64;
    let s = if gb >= 1. { format!("{gb:.2} GB") } else { format!("{:.0} MB", gb * 1024.) };
    if crate::prefs::german() { s.replace('.', ",") } else { s }
}

/// 2.4, 5 or 6 GHz, by the frequency of the connection.
fn band() -> Option<&'static str> {
    unsafe {
        let (mut h, mut v) = (HANDLE::default(), 0);
        if WlanOpenHandle(2, None, &mut v, &mut h) != 0 {
            return None;
        }
        let mut list = std::ptr::null_mut();
        let mut out = None;
        if WlanEnumInterfaces(h, None, &mut list) == 0 {
            for i in std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), (*list).dwNumberOfItems as usize) {
                if i.isState != wlan_interface_state_connected {
                    continue;
                }
                // 19: the quality of the connection, with the frequency of its first link after 28 bytes
                out = query(h, &i.InterfaceGuid, 19).filter(|b| b.len() >= 32).and_then(|b| of_mhz(u32::from_le_bytes(b[28..32].try_into().unwrap())));
                out = out.or_else(|| query(h, &i.InterfaceGuid, 8).filter(|b| b.len() >= 4).map(|b| if u32::from_le_bytes(b[..4].try_into().unwrap()) <= 14 { "2.4 GHz" } else { "5 GHz" }));
            }
            WlanFreeMemory(list.cast());
        }
        WlanCloseHandle(h, None);
        out
    }
}

fn of_mhz(f: u32) -> Option<&'static str> {
    match f {
        2400..2500 => Some("2.4 GHz"),
        4900..5925 => Some("5 GHz"),
        5925..7200 => Some("6 GHz"),
        _ => None,
    }
}

unsafe fn query(h: HANDLE, id: &GUID, what: i32) -> Option<Vec<u8>> {
    unsafe {
        let (mut n, mut at) = (0u32, std::ptr::null_mut());
        if WlanQueryInterface(h, id, WLAN_INTF_OPCODE(what), None, &mut n, &mut at, None) != 0 {
            return None;
        }
        let b = std::slice::from_raw_parts(at.cast::<u8>(), n as usize).to_vec();
        WlanFreeMemory(at);
        Some(b)
    }
}

/// A network card of its own (no virtual one) with a cable that is connected.
fn cable() -> bool {
    unsafe {
        let mut t = std::ptr::null_mut();
        if GetIfTable2(&mut t).is_err() {
            return false;
        }
        // (bit 0: hardware; medium 14: Ethernet)
        let found = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize).iter().any(|r| r.Type == 6 && r.InterfaceAndOperStatusFlags._bitfield & 1 != 0 && r.PhysicalMediumType.0 == 14 && r.OperStatus == IfOperStatusUp);
        FreeMibTable(t.cast());
        found
    }
}

/// Whether there is a touchpad, a touch screen, a wheel.
fn pointers() -> (bool, bool, bool) {
    let mut found = (false, false, false);
    unsafe {
        let each = size_of::<RAWINPUTDEVICELIST>() as u32;
        let mut n = 0;
        GetRawInputDeviceList(None, &mut n, each);
        let mut all = vec![RAWINPUTDEVICELIST::default(); n as usize + 8];
        n = all.len() as u32;
        let got = GetRawInputDeviceList(Some(all.as_mut_ptr()), &mut n, each);
        if got == u32::MAX {
            return found;
        }
        for d in all.iter().take(got as usize).filter(|d| d.dwType == RIM_TYPEHID) {
            let mut i = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
            let mut len = i.cbSize;
            if GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICEINFO, Some((&raw mut i).cast()), &mut len) == u32::MAX {
                continue;
            }
            match (i.Anonymous.hid.usUsagePage, i.Anonymous.hid.usUsage) {
                (0x0D, 5) => found.0 = true,
                (0x0D, 4) => found.1 = true,
                (1, 0x0E) => found.2 = true,
                _ => {}
            }
        }
    }
    found
}

fn tethering() -> Option<NetworkOperatorTetheringManager> {
    NetworkOperatorTetheringManager::CreateFromConnectionProfile(&NetworkInformation::GetInternetConnectionProfile().ok()?).ok()
}

fn model() -> String {
    LOCAL_MACHINE.open(r"HARDWARE\DESCRIPTION\System\BIOS").and_then(|k| k.get_string("SystemProductName")).ok().filter(|m| !m.trim().is_empty() && !m.contains("O.E.M") && m != "System Product Name").unwrap_or_default()
}

fn checked() -> Option<String> {
    unsafe {
        let a: IAutomaticUpdates2 = CoCreateInstance::<_, windows_core::IUnknown>(&AutomaticUpdates, None, CLSCTX_ALL).ok()?.cast().ok()?;
        // (the moment as days since 1899, in universal time)
        let v = a.Results().ok()?.LastSearchSuccessDate().ok()?;
        let v = &v.Anonymous.Anonymous;
        // (empty as long as Windows never looked)
        if v.vt != windows::Win32::System::Variant::VT_DATE {
            return None;
        }
        crate::clock::from_days(v.Anonymous.date)
    }
}

pub fn set_radio(wifi: bool, on: bool) -> Result<(), String> {
    let want = if wifi { RadioKind::WiFi } else { RadioKind::Bluetooth };
    let say = |e: windows_core::Error| e.message();
    for r in Radio::GetRadiosAsync().and_then(|a| a.join()).map_err(say)? {
        if r.Kind().is_ok_and(|k| k == want) {
            r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|a| a.join()).map_err(say)?;
            if r.State().map_err(say)? != if on { RadioState::On } else { RadioState::Off } {
                return Err(tr("Windows did not keep the change", "Windows hat die Änderung nicht übernommen").into());
            }
        }
    }
    Ok(())
}

pub fn set_hotspot(on: bool) -> Result<(), String> {
    let m = tethering().ok_or(tr("There is no connection to share.", "Es gibt keine Verbindung zum Teilen."))?;
    let r = if on { m.StartTetheringAsync() } else { m.StopTetheringAsync() }.and_then(|a| a.join()).map_err(|e| e.message())?;
    match r.Status() {
        Ok(TetheringOperationStatus::Success) => Ok(()),
        _ => Err(r.AdditionalErrorMessage().map(|m| m.to_string()).ok().filter(|m| !m.is_empty()).unwrap_or_else(|| tr("Windows did not keep the change", "Windows hat die Änderung nicht übernommen").into())),
    }
}

/// The same check Windows' own button starts.
pub fn check_updates() -> Result<(), String> {
    use std::os::windows::process::CommandExt as _;
    std::process::Command::new(r"C:\Windows\System32\UsoClient.exe").arg("StartInteractiveScan").creation_flags(0x0800_0000).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands() {
        assert_eq!([2437, 5180, 5975, 1].map(of_mhz), [Some("2.4 GHz"), Some("5 GHz"), Some("6 GHz"), None]);
    }

    #[test]
    fn hides_what_is_not_there() {
        let s = Status { wifi: Some(true), ..Status::default() };
        assert!(!s.hides("ms-settings:network-wifi") && s.hides("ms-settings:network-ethernet") && s.hides("ms-settings:network-cellular") && !s.hides("ms-settings:network-vpn"));
    }

    #[test]
    fn looks() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        let mut s = Looker::default().look();
        // (the name of the network does not belong into a log)
        if let Some(n) = &mut s.net {
            assert!(!n.name.is_empty());
            n.name.clear();
        }
        println!("{s:?}");
    }
}
