//! The displays as a whole: where they stand, which one is the main one, how they are turned and scaled, HDR. A change that could leave
//! nothing to see is only tried: it goes away unless the user keeps it.

use std::sync::Mutex;

use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{COLORREF, ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINTL, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{HSTRING, w};

use crate::live::{self, text};
use crate::native::{Pick, Place, Row};
use crate::prefs::tr;

#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    /// `\\.\DISPLAY1`
    pub device: String,
    pub name: String,
    pub number: usize,
    pub at: Rect,
    pub main: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// What Windows shows on which displays.
#[derive(Debug, Clone, PartialEq)]
pub enum Show {
    Extend,
    Clone,
    Only(String),
}

type Setup = (Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>);

fn setup(which: QUERY_DISPLAY_CONFIG_FLAGS) -> Option<Setup> {
    unsafe {
        // (a display may come between the two calls)
        for _ in 0..3 {
            let (mut np, mut nm) = (0, 0);
            if GetDisplayConfigBufferSizes(which, &mut np, &mut nm) != ERROR_SUCCESS {
                return None;
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            if QueryDisplayConfig(which, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) == ERROR_SUCCESS {
                paths.truncate(np as usize);
                modes.truncate(nm as usize);
                return Some((paths, modes));
            }
        }
        None
    }
}

fn head(kind: i32, size: usize, adapter: windows::Win32::Foundation::LUID, id: u32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind), size: size as u32, adapterId: adapter, id }
}

fn device_of(p: &DISPLAYCONFIG_PATH_INFO) -> Option<String> {
    let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
    s.header = head(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME.0, size_of_val(&s), p.sourceInfo.adapterId, p.sourceInfo.id);
    (unsafe { DisplayConfigGetDeviceInfo(&mut s.header) } == 0).then(|| text(&s.viewGdiDeviceName))
}

fn name_of(p: &DISPLAYCONFIG_PATH_INFO) -> String {
    let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    t.header = head(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME.0, size_of_val(&t), p.targetInfo.adapterId, p.targetInfo.id);
    let name = if unsafe { DisplayConfigGetDeviceInfo(&mut t.header) } == 0 { text(&t.monitorFriendlyDeviceName) } else { String::new() };
    if name.is_empty() { tr("Built-in display", "Integrierter Bildschirm").to_string() } else { name }
}

/// The place in `modes` of a path's picture.
fn source_at(p: &DISPLAYCONFIG_PATH_INFO, modes: &[DISPLAYCONFIG_MODE_INFO]) -> Option<usize> {
    let i = unsafe { p.sourceInfo.Anonymous.modeInfoIdx } as usize;
    modes.get(i).filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE).map(|_| i)
}

pub fn screens() -> Vec<Screen> {
    let Some((paths, modes)) = setup(QDC_ONLY_ACTIVE_PATHS) else { return Vec::new() };
    let mut out: Vec<Screen> = Vec::new();
    for p in &paths {
        let (Some(device), Some(m)) = (device_of(p), source_at(p, &modes)) else { continue };
        if let Some(s) = out.iter_mut().find(|s| s.device == device) {
            // (the same picture on two displays)
            s.name = format!("{} + {}", s.name, name_of(p));
            continue;
        }
        let s = unsafe { modes[m].Anonymous.sourceMode };
        let at = Rect { x: s.position.x, y: s.position.y, w: s.width as i32, h: s.height as i32 };
        out.push(Screen { device, name: name_of(p), number: 0, at, main: (at.x, at.y) == (0, 0) });
    }
    out.sort_by(|a, b| (a.device.len(), &a.device).cmp(&(b.device.len(), &b.device)));
    out.iter_mut().enumerate().for_each(|(i, s)| s.number = i + 1);
    out
}

/// Displays that are plugged in and show nothing.
fn dark() -> Vec<String> {
    let Some((paths, _)) = setup(QDC_ALL_PATHS) else { return Vec::new() };
    let key = |p: &DISPLAYCONFIG_PATH_INFO| (p.targetInfo.adapterId.LowPart, p.targetInfo.adapterId.HighPart, p.targetInfo.id);
    let mut had: Vec<_> = paths.iter().filter(|p| p.flags & 1 != 0).map(key).collect();
    let mut out = Vec::new();
    for p in paths.iter().filter(|p| p.targetInfo.targetAvailable.as_bool()) {
        if !had.contains(&key(p)) {
            had.push(key(p));
            out.push(name_of(p));
        }
    }
    out
}

// ------------------------------------------------------------ scale and HDR

const SCALES: [i32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];

/// Windows counts the steps of a display's scale from the one it recommends. (Not documented; its own Settings app asks like this.)
#[repr(C)]
#[derive(Default)]
struct GetScale {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    min: i32,
    now: i32,
    max: i32,
}

#[repr(C)]
#[derive(Default)]
struct Set {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    value: i32,
}

/// `(percent, steps from the recommended one)` of every choice, and the place of the one in use.
fn scale_steps(min: i32, now: i32, max: i32) -> Option<(Vec<(i32, i32)>, usize)> {
    let base = -min;
    let all: Vec<(i32, i32)> = (min..=max).filter_map(|r| Some((*SCALES.get(usize::try_from(base + r).ok()?)?, r))).collect();
    let at = all.iter().position(|s| s.1 == now)?;
    Some((all, at))
}

fn path_of(device: &str) -> Option<DISPLAYCONFIG_PATH_INFO> {
    setup(QDC_ONLY_ACTIVE_PATHS)?.0.into_iter().find(|p| device_of(p).as_deref() == Some(device))
}

fn scale(p: &DISPLAYCONFIG_PATH_INFO) -> Option<(Vec<(i32, i32)>, usize)> {
    let mut g = GetScale::default();
    g.header = head(-3, size_of::<GetScale>(), p.sourceInfo.adapterId, p.sourceInfo.id);
    (unsafe { DisplayConfigGetDeviceInfo(&mut g.header) } == 0).then(|| scale_steps(g.min, g.now.clamp(g.min, g.max), g.max))?
}

pub fn set_scale(device: &str, step: i32) -> Result<(), String> {
    let p = path_of(device).ok_or_else(gone)?;
    let s = Set { header: head(-4, size_of::<Set>(), p.sourceInfo.adapterId, p.sourceInfo.id), value: step };
    if unsafe { DisplayConfigSetDeviceInfo(&s.header) } == 0 { Ok(()) } else { Err(refused()) }
}

/// Since Windows 11 24H2: HDR apart from the wide colours of other displays.
#[repr(C)]
#[derive(Default)]
struct Colors {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    bits: u32,
    encoding: i32,
    depth: u32,
    mode: i32,
}

/// `None`: this display has no HDR.
fn hdr(p: &DISPLAYCONFIG_PATH_INFO) -> Option<bool> {
    let mut c = Colors::default();
    c.header = head(15, size_of::<Colors>(), p.targetInfo.adapterId, p.targetInfo.id);
    if unsafe { DisplayConfigGetDeviceInfo(&mut c.header) } == 0 {
        return (c.bits & 1 << 4 != 0).then_some(c.bits & 1 << 5 != 0);
    }
    c.header = head(9, size_of::<Colors>() - 4, p.targetInfo.adapterId, p.targetInfo.id);
    (unsafe { DisplayConfigGetDeviceInfo(&mut c.header) } == 0 && c.bits & 1 != 0).then_some(c.bits & 2 != 0)
}

pub fn set_hdr(device: &str, on: bool) -> Result<(), String> {
    let p = path_of(device).ok_or_else(gone)?;
    let done = [16, 10].into_iter().any(|kind| {
        let s = Set { header: head(kind, size_of::<Set>(), p.targetInfo.adapterId, p.targetInfo.id), value: on as i32 };
        unsafe { DisplayConfigSetDeviceInfo(&s.header) == 0 }
    });
    if done && hdr(&p) == Some(on) { Ok(()) } else { Err(refused()) }
}

// ------------------------------------------------------------ trying a change

fn gone() -> String {
    tr("The display is not there any more", "Der Bildschirm ist nicht mehr da").into()
}

fn refused() -> String {
    tr("The display cannot show this", "Der Bildschirm kann das nicht anzeigen").into()
}

/// How it was before the change the user has not kept yet.
static BEFORE: Mutex<Option<Setup>> = Mutex::new(None);

fn before() -> std::sync::MutexGuard<'static, Option<Setup>> {
    BEFORE.lock().unwrap_or_else(|e| e.into_inner())
}

fn apply(s: &Setup, more: SET_DISPLAY_CONFIG_FLAGS) -> bool {
    unsafe { SetDisplayConfig(Some(&s.0), Some(&s.1), SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | more) == 0 }
}

/// Changes the setup without storing it.
fn attempt(change: impl FnOnce(&mut Setup) -> bool) -> Result<(), String> {
    let mut s = setup(QDC_ONLY_ACTIVE_PATHS).ok_or_else(gone)?;
    before().get_or_insert_with(|| s.clone());
    if change(&mut s) && apply(&s, SET_DISPLAY_CONFIG_FLAGS(0)) {
        return Ok(());
    }
    revert();
    Err(refused())
}

/// `true` when there was something to keep.
pub fn keep() -> Option<Result<(), String>> {
    before().take()?;
    let stored = setup(QDC_ONLY_ACTIVE_PATHS).is_some_and(|s| apply(&s, SDC_SAVE_TO_DATABASE));
    Some(if stored { Ok(()) } else { Err(tr("Windows did not store the change", "Windows hat die Änderung nicht gespeichert").into()) })
}

pub fn revert() {
    let old = before().take();
    if let Some(s) = old {
        apply(&s, SDC_SAVE_TO_DATABASE);
    }
}

fn move_all(s: &mut Setup, to: impl Fn(&str, POINTL) -> POINTL) {
    let places: Vec<(usize, String)> = s.0.iter().filter_map(|p| Some((source_at(p, &s.1)?, device_of(p)?))).collect();
    let mut had = Vec::new();
    for (i, device) in places {
        if !had.contains(&i) {
            had.push(i);
            unsafe { s.1[i].Anonymous.sourceMode.position = to(&device, s.1[i].Anonymous.sourceMode.position) };
        }
    }
}

/// New places for the displays; the main one stays at 0, 0.
pub fn try_places(places: &[(String, i32, i32)]) -> Result<(), String> {
    attempt(|s| {
        move_all(s, |d, old| places.iter().find(|p| p.0 == d).map_or(old, |p| POINTL { x: p.1, y: p.2 }));
        true
    })
}

pub fn try_main(device: &str) -> Result<(), String> {
    let at = screens().into_iter().find(|s| s.device == device).ok_or_else(gone)?.at;
    attempt(|s| {
        move_all(s, |_, old| POINTL { x: old.x - at.x, y: old.y - at.y });
        true
    })
}

pub fn try_show(show: &Show) -> Result<(), String> {
    let topology = match show {
        Show::Extend => SDC_TOPOLOGY_EXTEND,
        Show::Clone => SDC_TOPOLOGY_CLONE,
        Show::Only(device) => {
            return attempt(|s| {
                s.0.retain(|p| device_of(p).as_deref() == Some(device));
                move_all(s, |_, _| POINTL::default());
                !s.0.is_empty()
            });
        }
    };
    let now = setup(QDC_ONLY_ACTIVE_PATHS).ok_or_else(gone)?;
    before().get_or_insert(now);
    if unsafe { SetDisplayConfig(None, None, SDC_APPLY | topology) } == 0 {
        return Ok(());
    }
    revert();
    Err(refused())
}

// ------------------------------------------------------------ the rows

pub fn rows() -> Vec<Row> {
    let all = screens();
    let off = dark();
    let mut out: Vec<Row> = all.iter().map(|s| Row { screen: Some(s.clone()), ..Row::default() }).collect();
    let paths = setup(QDC_ONLY_ACTIVE_PATHS).map(|s| s.0).unwrap_or_default();
    for s in &all {
        let Some(p) = paths.iter().find(|p| device_of(p).as_ref() == Some(&s.device)) else { continue };
        let of = |r: Row| Row { of: Some(s.device.clone()), ..r };
        if let Some((steps, now)) = scale(p) {
            let named = |(percent, step): &(i32, i32)| if *step == 0 { format!("{percent} % ({})", tr("recommended", "empfohlen")) } else { format!("{percent} %") };
            let options = steps.iter().map(|s2| (named(s2), Place::Scale { device: s.device.clone(), step: s2.1 })).collect();
            out.push(of(Row { title: tr("Scale", "Skalierung").into(), sub: tr("Size of text, apps and other items", "Größe von Text, Apps und anderen Elementen").into(), pick: Some(Pick { options, now: Some(now) }), ..Row::default() }));
        }
        out.extend(live::modes_of(&s.device).into_iter().map(of));
        if let Some(on) = hdr(p) {
            out.push(of(Row { title: "HDR".into(), sub: tr("Brighter and more vivid pictures in apps that can do it", "Hellere und kräftigere Bilder in Apps, die das können").into(), on: Some(on), place: Some(Place::Hdr { device: s.device.clone() }), ..Row::default() }));
        }
        if all.len() > 1 {
            // (another one has to take over: the main display cannot be turned off here)
            let place = (!s.main).then(|| Place::Main { device: s.device.clone() });
            out.push(of(Row { title: tr("Make this my main display", "Diese Anzeige als Hauptanzeige verwenden").into(), on: Some(s.main), place, ..Row::default() }));
        }
    }
    if all.len() + off.len() > 1 {
        let mut options = vec![(tr("Extend these displays", "Diese Anzeigen erweitern").to_string(), Place::Show(Show::Extend)), (tr("Duplicate these displays", "Diese Anzeigen duplizieren").to_string(), Place::Show(Show::Clone))];
        options.extend(all.iter().map(|s| (format!("{} {}: {}", tr("Show only on", "Nur anzeigen auf"), s.number, s.name), Place::Show(Show::Only(s.device.clone())))));
        let now = match all.len() {
            1 if paths.len() > 1 => 1,
            1 => 2,
            _ => 0,
        };
        let sub = if off.is_empty() { String::new() } else { format!("{}: {}", tr("Turned off", "Ausgeschaltet"), off.join(", ")) };
        out.push(Row { head: Some(tr("Multiple displays", "Mehrere Anzeigen").into()), title: tr("Use of the displays", "Verwendung der Anzeigen").into(), sub, pick: Some(Pick { options, now: Some(now) }), ..Row::default() });
    }
    out
}

// ------------------------------------------------------------ arranging: no gaps, no overlaps

impl Rect {
    fn right(&self) -> i32 {
        self.x + self.w
    }
    fn bottom(&self) -> i32 {
        self.y + self.h
    }
    fn across(&self, o: &Rect) -> i32 {
        self.right().min(o.right()) - self.x.max(o.x)
    }
    fn down(&self, o: &Rect) -> i32 {
        self.bottom().min(o.bottom()) - self.y.max(o.y)
    }
    fn covers(&self, o: &Rect) -> bool {
        self.across(o) > 0 && self.down(o) > 0
    }
    /// A common edge the pointer can cross.
    fn touches(&self, o: &Rect) -> bool {
        (self.across(o) == 0 && self.down(o) > 0) || (self.down(o) == 0 && self.across(o) > 0)
    }
}

/// Along an edge: level with the other's start, end or middle when near, else where it is, but touching.
fn along(at: i32, len: i32, other: i32, other_len: i32) -> i32 {
    let near = len.min(other_len) / 8;
    let level = [other, other + other_len - len, other + (other_len - len) / 2];
    match level.into_iter().filter(|l| (l - at).abs() <= near).min_by_key(|l| (l - at).abs()) {
        Some(l) => l,
        None => at.clamp(other - len + len / 8, other + other_len - other_len / 8),
    }
}

/// The nearest place for `r` at the edge of one of the others.
fn dock(r: Rect, others: &[Rect]) -> Rect {
    let mut best: Option<(i64, Rect)> = None;
    for o in others {
        let (y, x) = (along(r.y, r.h, o.y, o.h), along(r.x, r.w, o.x, o.w));
        for (x, y) in [(o.x - r.w, y), (o.right(), y), (x, o.y - r.h), (x, o.bottom())] {
            let c = Rect { x, y, ..r };
            let far = i64::from(x - r.x).pow(2) + i64::from(y - r.y).pow(2);
            if !others.iter().any(|o| c.covers(o)) && best.is_none_or(|b| far < b.0) {
                best = Some((far, c));
            }
        }
    }
    best.map_or(r, |b| b.1)
}

fn together(all: &[Rect]) -> bool {
    let mut seen = vec![0];
    let mut i = 0;
    while i < seen.len() {
        let a = all[seen[i]];
        for (n, b) in all.iter().enumerate() {
            if !seen.contains(&n) && a.touches(b) {
                seen.push(n);
            }
        }
        i += 1;
    }
    seen.len() == all.len()
}

/// Every display at the edge of another after `moved` was let go somewhere.
pub fn settle(all: &mut [Rect], moved: usize) {
    if all.len() < 2 {
        return;
    }
    let others: Vec<Rect> = all.iter().enumerate().filter(|(i, _)| *i != moved).map(|(_, r)| *r).collect();
    let docked = dock(all[moved], &others);
    let mut whole = all.to_vec();
    whole[moved] = docked;
    if together(&whole) {
        all[moved] = docked;
        return;
    }
    // it left a gap: the others close up first
    let mut left: Vec<usize> = (0..all.len()).filter(|i| *i != moved).collect();
    let mut done = vec![all[left.remove(0)]];
    while !left.is_empty() {
        let n = left.iter().position(|i| done.iter().any(|d| all[*i].touches(d))).unwrap_or(0);
        let i = left.remove(n);
        if !done.iter().any(|d| all[i].touches(d)) {
            all[i] = dock(all[i], &done);
        }
        done.push(all[i]);
    }
    all[moved] = dock(all[moved], &done);
}

// ------------------------------------------------------------ numbers on the displays

unsafe extern "system" fn number_window(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe {
        if m != WM_PAINT {
            return DefWindowProcW(h, m, a, b);
        }
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let mut r = RECT::default();
        let _ = GetClientRect(h, &mut r);
        let back = CreateSolidBrush(COLORREF(0x202020));
        FillRect(dc, &r, back);
        let font = CreateFontW(-(r.bottom * 7 / 10), 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let old = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0xFFFFFF));
        let mut t = [0u16; 8];
        let n = GetWindowTextW(h, &mut t) as usize;
        DrawTextW(dc, &mut t[..n], &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(back.into());
        let _ = EndPaint(h, &ps);
        LRESULT(0)
    }
}

/// Shows each display its number for a moment.
pub fn identify() {
    std::thread::spawn(|| unsafe {
        let class = w!("RustySettingsNumber");
        let me = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(number_window), hInstance: me, lpszClassName: class, ..Default::default() });
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        let mut made = Vec::new();
        for s in screens() {
            let size = s.at.h.min(s.at.w) / 5;
            let made_one = CreateWindowExW(style, class, &HSTRING::from(s.number.to_string()), WS_POPUP, s.at.x + size / 4, s.at.y + s.at.h - size * 3 / 2, size, size, None, None, Some(me), None);
            let Ok(h) = made_one else { continue };
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 235, LWA_ALPHA);
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            made.push(h);
        }
        let end = std::time::Instant::now() + std::time::Duration::from_millis(2500);
        while std::time::Instant::now() < end {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        for h in made {
            let _ = DestroyWindow(h);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    fn fine(all: &[Rect]) -> bool {
        together(all) && !all.iter().enumerate().any(|(i, a)| all[i + 1..].iter().any(|b| a.covers(b)))
    }

    #[test]
    fn near_the_edge_it_is_level() {
        let mut a = [r(0, 0, 1920, 1080), r(1990, 60, 1920, 1080)];
        settle(&mut a, 1);
        assert_eq!(a[1], r(1920, 0, 1920, 1080));
    }

    #[test]
    fn above_and_dropped_on_top() {
        let mut a = [r(0, 0, 2560, 1440), r(300, -900, 1920, 1080)];
        settle(&mut a, 1);
        assert_eq!(a[1].bottom(), 0);
        let mut a = [r(0, 0, 1920, 1080), r(1500, 100, 1920, 1080)];
        settle(&mut a, 1);
        assert!(fine(&a) && a[1].x == 1920);
    }

    #[test]
    fn the_middle_one_leaves() {
        let mut a = [r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440), r(4480, 0, 1920, 1080)];
        // back where it was
        a[1].x += 90;
        settle(&mut a, 1);
        assert_eq!(a, [r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440), r(4480, 0, 1920, 1080)]);
        // to the far right: the others close up
        a[1].x = 7000;
        settle(&mut a, 1);
        assert!(fine(&a) && a[2].x == 1920 && a[1].x == 3840, "{a:?}");
    }

    #[test]
    fn wherever_it_falls_it_fits() {
        for x in (-6000..6000).step_by(430) {
            for y in (-3000..3000).step_by(370) {
                for moved in 0..3 {
                    let mut a = [r(0, 0, 1920, 1080), r(1920, -200, 2560, 1440), r(-1080, 0, 1080, 1920)];
                    (a[moved].x, a[moved].y) = (x, y);
                    settle(&mut a, moved);
                    assert!(fine(&a), "{x} {y} {moved} {a:?}");
                }
            }
        }
    }

    #[test]
    fn scale_counts_from_the_recommended() {
        let (all, now) = scale_steps(-2, 0, 3).unwrap();
        assert_eq!((all[0], all[now], all.len()), ((100, -2), (150, 0), 6));
        assert_eq!(scale_steps(0, 1, 2).unwrap().0[1], (125, 1));
        assert!(scale_steps(0, 5, 2).is_none());
    }

    /// Reads only.
    #[test]
    fn the_displays_of_this_pc() {
        let all = screens();
        if all.is_empty() {
            return; // (no display: a build machine)
        }
        assert_eq!(all.iter().filter(|s| s.main).count(), 1);
        assert!(all.iter().all(|s| s.at.w > 0 && s.at.h > 0));
        for r in rows() {
            assert!(r.pick.is_none_or(|p| p.now.is_some_and(|n| n < p.options.len())), "{}", r.title);
        }
    }

    /// Windows checks the setup in use, and changes nothing.
    #[test]
    fn windows_takes_our_way_of_asking() {
        if let Some(s) = setup(QDC_ONLY_ACTIVE_PATHS).filter(|s| !s.0.is_empty()) {
            let same = unsafe { SetDisplayConfig(Some(&s.0), Some(&s.1), SDC_VALIDATE | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES) };
            assert_eq!(same, 0);
            // other places, another main display, one alone: checked by Windows too, and not used
            let asks = |s: &Setup| unsafe { SetDisplayConfig(Some(&s.0), Some(&s.1), SDC_VALIDATE | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES) };
            let all = screens();
            for (i, one) in all.iter().enumerate().filter(|_| all.len() > 1) {
                let mut at: Vec<Rect> = all.iter().map(|s| s.at).collect();
                at[i].x += 20000;
                settle(&mut at, i);
                let main = at[all.iter().position(|s| s.main).unwrap()];
                let mut moved = s.clone();
                move_all(&mut moved, |d, _| all.iter().zip(&at).find(|(s, _)| s.device == d).map(|(_, r)| POINTL { x: r.x - main.x, y: r.y - main.y }).unwrap());
                assert_eq!(asks(&moved), 0, "moved {}", one.number);
                let mut other = s.clone();
                move_all(&mut other, |_, old| POINTL { x: old.x - one.at.x, y: old.y - one.at.y });
                assert_eq!(asks(&other), 0, "main {}", one.number);
                let mut alone = s.clone();
                alone.0.retain(|p| device_of(p).as_ref() == Some(&one.device));
                move_all(&mut alone, |_, _| POINTL::default());
                assert_eq!(asks(&alone), 0, "only {}", one.number);
            }
        }
    }
}
