//! Windows' own words for pages and settings, kept on disk: asking Windows takes some milliseconds each, and there are thousands.

use crate::prefs::tr;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static KNOWN: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
static NEW: AtomicBool = AtomicBool::new(false);

pub fn cache_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("RustySettings"))
}

/// The Windows build and display language the words belong to.
pub fn stamp() -> String {
    let k = windows_registry::LOCAL_MACHINE.open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let build = k.as_ref().ok().and_then(|k| k.get_string("CurrentBuild").ok()).unwrap_or_default();
    let ubr = k.ok().and_then(|k| k.get_u32("UBR").ok()).unwrap_or(0);
    let lang = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    format!("{build}.{ubr}-{lang:x}")
}

fn file() -> Option<PathBuf> {
    Some(cache_dir()?.join(format!("words-{}.json", stamp())))
}

fn known<T>(f: impl FnOnce(&mut HashMap<String, Option<String>>) -> T) -> T {
    let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    f(k.get_or_insert_with(|| file().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
}

pub fn save() {
    if NEW.swap(false, Ordering::Relaxed)
        && let Some(f) = file()
        && let Ok(b) = known(|k| serde_json::to_vec(k))
    {
        let _ = std::fs::create_dir_all(f.parent().unwrap_or(&f));
        let _ = std::fs::write(f, b);
    }
}

fn get(key: String, ask: impl FnOnce() -> Option<String>) -> Option<String> {
    if let Some(v) = known(|k| k.get(&key).cloned()) {
        return v;
    }
    let v = ask().map(|s| clean(&s)).filter(|s| !s.is_empty() && !s.contains("%1") && !s.contains("{0}"));
    NEW.store(true, Ordering::Relaxed);
    known(|k| k.insert(key, v.clone()));
    v
}

/// Without the icon-font characters Windows puts into some texts, and on one line.
fn clean(s: &str) -> String {
    let s: String = s.chars().filter(|c| !('\u{e000}'..='\u{f8ff}').contains(c) && *c != '\0').collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn resource(name: &str) -> Option<String> {
    get(name.to_string(), || rs_engine::text::resource(name))
}

pub fn search(name: &str) -> Option<String> {
    get(format!("?{name}"), || rs_engine::text::search(name))
}

/// Only what is known already (for drawing: never waits for Windows).
pub fn ready(name: &str) -> Option<String> {
    known(|k| k.get(name).cloned().flatten())
}

fn look_up(name: &str) -> Option<String> {
    ["/DisplayName", "", "/Content", "/Text", "/Description"].iter().find_map(|x| resource(&format!("{name}{x}")))
}

/// A text from a handler: some give finished words, some the name of a resource.
pub fn from_handler(s: &str) -> Option<String> {
    let s = clean(s);
    if s.is_empty() {
        return None;
    }
    if !s.contains(' ') && (s.starts_with("SystemSettings_") || s.starts_with("SettingsPage") || s.starts_with("SettingsGroup") || s.contains("_SettingsPage_")) {
        return look_up(&s).or_else(|| s.ends_with("_Off").then(|| tr("Off", "Aus").into()));
    }
    // (other resources have no common beginning; what is none, a file's name say, stays as it is)
    if s.contains('_') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return look_up(&s).or(Some(s));
    }
    Some(s)
}

/// The name of a setting whose handler tells none and whose words Windows keeps under another name than its own.
pub fn named(id: &str) -> Option<String> {
    let id = id.strip_prefix("SystemSettings_")?;
    if let Some(own) = ours(id) {
        return Some(own.to_string());
    }
    let key = match elsewhere(id) {
        Some(k) if k.starts_with("Settings") || k.starts_with("SystemSettings") => k.to_string(),
        Some(k) => format!("SystemSettings_{k}"),
        // (a newer make of a setting has a number and keeps the older one's words)
        None => format!("SystemSettings_{}", id.trim_end_matches(|c: char| c.is_ascii_digit())),
    };
    ["/DisplayName", "", "/Content", "/Text"].iter().find_map(|x| resource(&format!("{key}{x}")))
}

/// Where the words are; without a beginning of its own, below `SystemSettings_`.
fn elsewhere(id: &str) -> Option<&'static str> {
    Some(match id {
        "PowerAndBattery_EnergySaverModeDropdown" => "EnergySaver_ModeDropdown",
        "FocusAssist_Focus_Enabled" => "FocusAssist_Focus_Info",
        "FocusAssist_FocusTheme_FocusSession_Enabled" => "FocusAssist_FocusTheme_FocusSession_Checkbox",
        "FocusAssist_FocusTheme_HideTaskbarBadges_Enabled" => "FocusAssist_FocusTheme_HideTaskbarBadges_Checkbox",
        "FocusAssist_FocusTheme_HideTaskbarFlashes_Enabled" => "FocusAssist_FocusTheme_HideTaskbarFlashes_Checkbox",
        "FocusAssist_FocusTheme_MuteNotifications_Enabled" => "FocusAssist_FocusTheme_MuteNotifications_Checkbox",
        "Notifications_QuietHours_MuteNotification_Enabled" => "Notifications_QuietHours_DoNotDisturb",
        "QuietMoments_On_FullScreen_Enabled" => "QuietMoments_FullScreen_Enabled",
        "QuietMoments_On_Game_Enabled" => "QuietMoments_PlayGame_Enabled",
        "QuietMoments_On_OOBE_Enabled" => "QuietMoments_WindowsUpdate_Enabled",
        "QuietMoments_On_Presentation_Enabled" => "QuietMoments_SharingScreen_Enabled",
        "Privacy_VoiceActivation_AgentAppSettingComboBox" => "SettingsGroupPrivacyVoiceActivation_DefaultApp",
        "Privacy_VoiceActivation_Allow2" => "SettingsGroupPrivacyVoiceActivation_Allow_AllApps",
        "Privacy_VoiceActivation_AllowOnLockScreen2" => "SettingsGroupPrivacyVoiceActivation_AllowOnLockScreen_AllApps",
        "SharedExperiences_NearShareAuthzLevelAndBluetooth" => "SharedExperiences_NearShareAuthzLevel",
        "Device_Phone_MobileOptInToggle" => "SettingsPage_Devices_YourPhone_MobileOptInToggle2",
        "CloudPC_PortsAndAccessories_Camera" => "SystemSettingsCloudPCPortsAndAccessories_Camera",
        "CloudPC_PortsAndAccessories_Clipboard" => "SystemSettingsCloudPCPortsAndAccessories_Clipboard",
        "CloudPC_PortsAndAccessories_COMPorts" => "SystemSettingsCloudPCPortsAndAccessories_COM_Ports",
        "CloudPC_PortsAndAccessories_LocalHardDrive" => "SystemSettingsCloudPCPortsAndAccessories_Local_Hard_Drive",
        "CloudPC_PortsAndAccessories_Location" => "SystemSettingsCloudPCPortsAndAccessories_Location",
        "CloudPC_PortsAndAccessories_Microphone" => "SystemSettingsCloudPCPortsAndAccessories_Microphone",
        "CloudPC_PortsAndAccessories_Printer" => "SystemSettingsCloudPCPortsAndAccessories_Printer",
        "CloudPC_PortsAndAccessories_SmartCard" => "SystemSettingsCloudPCPortsAndAccessories_Smart_Card",
        "CloudPC_PortsAndAccessories_USBPorts" => "SystemSettingsCloudPCPortsAndAccessories_USB_Ports",
        "Misc_PointInTimeSettings_PointInTimeRestoreEnabled" => "Misc_RemediationSettings_PointInTimeRestoreEnabled",
        "Misc_PointInTimeSettings_SnapshotCadence" => "Recovery_PointInTimeSettings_SnapshotCadence",
        "Misc_PointInTimeSettings_SnapshotRetention" => "Recovery_PointInTimeSettings_SnapshotRetention",
        "Misc_PointInTimeSettings_SnapshotUsageLimit" => "Recovery_PointInTimeSettings_SnapshotUsageLimit",
        "Input_Touch_EdgyRight_C2D" => "Input_Touch_EdgyRight",
        "Keyboard_DefaultInputMethodList" => "SettingsGroupDefaultInputMethod",
        "Accessibility_Magnifier_ContrastTheme_IsEnabled" => "Accessibility_Magnifier_ContrastTheme",
        "FindMyDevice_SaveLocation2" => "FindMyDevice_PageDescription2",
        "Search_CloudSearchAAD" => "Search_RationalizedCloudSearchAADToggle",
        "Search_CloudSearchMSA" => "Search_RationalizedCloudSearchMSAToggle",
        _ => return None,
    })
}

/// Windows keeps these in no list that can be asked.
fn ours(id: &str) -> Option<&'static str> {
    Some(match id {
        "MusUpdate_ContinuousInnovationOptin2" => tr("Get the latest updates as soon as they're available", "Die neuesten Updates erhalten, sobald sie verfügbar sind"),
        "MusUpdate_IsMuOptInEnabled2" => tr("Receive updates for other Microsoft products", "Updates für andere Microsoft-Produkte erhalten"),
        "MusUpdate_IsExpeditedEnabled" => tr("Get me up to date", "Auf den neuesten Stand bringen"),
        "MusUpdate_AllowAutoWindowsUpdateDownloadOverMeteredNetwork" => tr("Download updates over metered connections", "Updates über getaktete Verbindungen herunterladen"),
        "MusUpdate_ActiveHoursComboBox" => tr("Active hours", "Nutzungszeit"),
        "AdvancedSharing_DomainDiscovery_Toggle" => tr("Network discovery (domain networks)", "Netzwerkerkennung (Domänennetzwerke)"),
        "AdvancedSharing_DomainFileSharing_Toggle" => tr("File and printer sharing (domain networks)", "Datei- und Druckerfreigabe (Domänennetzwerke)"),
        "MultiTasking_AltTabFilter" => tr("Show tabs from apps when snapping or pressing Alt+Tab", "Registerkarten aus Apps beim Andocken oder bei Alt+Tab anzeigen"),
        "Security_SystemGuard" => tr("Firmware protection", "Firmwareschutz"),
        "Accessibility_ColorFiltering_FilterType" => tr("Filter type", "Filtertyp"),
        "Device_BluetoothEnabledList" => "Bluetooth",
        _ => return None,
    })
}

/// The last way out for a switch without words: "SystemSettings_Taskbar_MultiMon" -> "Multi Mon".
pub fn from_id(id: &str) -> String {
    let parts: Vec<&str> = id.trim_start_matches("SystemSettings_").split('_').collect();
    let tail = match parts.as_slice() {
        [.., a, b] if matches!(*b, "Enabled" | "IsEnabled" | "Toggle" | "SystemGlobal" | "UserGlobal" | "ClassicGlobal" | "WindowsAndServicesGlobal") => format!("{a} {b}"),
        [.., b] => b.to_string(),
        [] => id.to_string(),
    };
    let mut out = String::new();
    let mut last = ' ';
    for c in tail.trim_end_matches(|c: char| c.is_ascii_digit()).chars() {
        if c.is_uppercase() && last.is_lowercase() {
            out.push(' ');
        }
        out.push(c);
        last = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_ids() {
        assert_eq!(from_id("SystemSettings_Taskbar_MultiMon"), "Multi Mon");
        assert_eq!(from_id("SystemSettings_FocusAssist_Focus_Enabled"), "Focus Enabled");
        assert_eq!(from_id("SystemSettings_FindMyDevice_SaveLocation2"), "Save Location");
    }

    #[test]
    fn settings_without_words_get_windows_own() {
        // (whatever the language: found, and not made from the id)
        for id in ["SystemSettings_PowerAndBattery_EnergySaverModeDropdown", "SystemSettings_QuietMoments_On_Game_Enabled", "SystemSettings_CloudPC_PortsAndAccessories_USBPorts", "SystemSettings_Privacy_VoiceActivation_Microphone2"] {
            assert!(named(id).is_some_and(|n| n != from_id(id) && !n.contains('_') || n == "Microphone"), "{id}: {:?}", named(id));
        }
        assert_eq!(named("SystemSettings_CM_AL"), None);
        assert!(from_handler("HardwareConfirmator_Option_TopLeft").is_some_and(|n| !n.contains('_')));
        assert_eq!(from_handler("my_file").as_deref(), Some("my_file"));
    }

    #[test]
    fn icon_characters_go() {
        assert_eq!(clean("Press \u{f23f} + \n Ctrl"), "Press + Ctrl");
    }
}
