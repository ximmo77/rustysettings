//! Windows' own words for its settings, in the user's Windows language, from the Settings app's resources on this PC.

use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows_core::HSTRING;

fn load(source: &str) -> Option<String> {
    let mut buf = [0u16; 2048];
    unsafe { SHLoadIndirectString(&HSTRING::from(source), &mut buf, None) }.ok()?;
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..n]).replace(['\u{200e}', '\u{200f}'], "");
    let s = s.trim();
    (!s.is_empty() && !s.starts_with("ms-resource:")).then(|| s.to_string())
}

/// `name` is the path below the settings resources: `<setting>/DisplayName`.
pub fn resource(name: &str) -> Option<String> {
    load(&format!("@{{windows?ms-resource://Windows.UI.SettingsAppThreshold/SystemSettings/Resources/{name}}}"))
}

/// The words Windows' own search uses: `<entry>/Description` and `<entry>/HighKeywords`.
pub fn search(name: &str) -> Option<String> {
    load(&format!("@{{windows?ms-resource://Windows.UI.SettingsAppThreshold/SearchResources/{name}}}"))
}
