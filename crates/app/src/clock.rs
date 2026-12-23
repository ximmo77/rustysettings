//! The time in the words of the user's region.

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{DATE_LONGDATE, DATE_SHORTDATE, ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetTimeFormatEx, TIME_FORMAT_FLAGS, TIME_NOSECONDS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{GetDynamicTimeZoneInformation, SystemTimeToTzSpecificLocalTime};
use windows::Win32::System::Variant::VariantTimeToSystemTime;
use windows_core::PCWSTR;

use crate::live::text;
use crate::prefs::tr;

fn time(t: &SYSTEMTIME, how: TIME_FORMAT_FLAGS) -> String {
    let mut b = [0u16; 64];
    unsafe { GetTimeFormatEx(PCWSTR::null(), how, Some(t), None, Some(&mut b)) };
    text(&b)
}

fn date(t: &SYSTEMTIME, how: ENUM_DATE_FORMATS_FLAGS) -> String {
    let mut b = [0u16; 128];
    unsafe { GetDateFormatEx(PCWSTR::null(), how, Some(t), None, Some(&mut b), None) };
    text(&b)
}

/// Time, date and time zone of now.
pub fn now() -> (String, String, String) {
    let t = unsafe { GetLocalTime() };
    let mut z = Default::default();
    unsafe { GetDynamicTimeZoneInformation(&mut z) };
    (time(&t, TIME_NOSECONDS), date(&t, DATE_LONGDATE), text(&z.StandardName))
}

/// "today, 14:03" from days since 1899 in universal time.
pub fn from_days(days: f64) -> Option<String> {
    let (mut utc, mut t) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if days < 40_000. || VariantTimeToSystemTime(days, &mut utc) == 0 {
            return None;
        }
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut t).ok()?;
        let n = GetLocalTime();
        let day = if (n.wYear, n.wMonth, n.wDay) == (t.wYear, t.wMonth, t.wDay) { tr("today", "heute").to_string() } else { date(&t, DATE_SHORTDATE) };
        Some(format!("{day}, {}", time(&t, TIME_NOSECONDS)))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn speaks() {
        let n = super::now();
        assert!(!n.0.is_empty() && !n.1.is_empty() && !n.2.is_empty());
        assert_eq!(super::from_days(0.), None);
        assert!(super::from_days(45_000.5).is_some());
    }
}
