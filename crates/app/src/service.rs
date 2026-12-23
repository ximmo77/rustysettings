//! The threads behind the window: one reads the open page again and again, one writes, one gathers the words for the search.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use futures::channel::mpsc::UnboundedSender;
use rs_engine::client::{Answer, Engine};
use rs_engine::{Child, Kind, Reading, Val};

use crate::layout::{self, Page, Row};
use crate::{native, words};

/// How long after one look at a page the next one follows, so a change made elsewhere shows here.
const AGAIN: Duration = Duration::from_millis(1500);

/// A setting with its words, ready to be drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub r: Reading,
    pub title: Option<String>,
    pub sub: Option<String>,
    pub options: Vec<String>,
    /// The words of a collection's entries, by place.
    pub children: Vec<Option<String>>,
}

pub enum Event {
    Entry(u64, Box<Entry>),
    /// The first look at the page is complete.
    Loaded(u64),
    Native(u64, Vec<native::Row>),
    Written { key: String, error: Option<String> },
    /// New words are there (names of pages, search).
    Words(Option<Arc<Vec<Hit>>>),
    Me(crate::more::Me),
    Status(Box<crate::status::Status>),
}

/// One line of the search.
#[derive(Debug)]
pub struct Hit {
    pub cat: usize,
    pub page: usize,
    pub id: &'static str,
    pub title: String,
    pub folded: String,
    pub keywords: String,
}

enum Read {
    Page(u64, &'static Page),
    Again,
}

enum Write {
    Setting { key: String, id: String, child: Option<Child>, value: Val },
    Native { key: String, place: native::Place, value: Val },
}

pub struct Service {
    read: Sender<Read>,
    write: Sender<Write>,
    turn: Arc<AtomicU64>,
    /// The window is in front: only then the page is read again on its own.
    pub awake: Arc<AtomicBool>,
    /// An overview is open: only then the state of the radios and the connection is read.
    pub overview: Arc<AtomicBool>,
}

impl Service {
    pub fn start(to: UnboundedSender<Event>) -> Service {
        let (read, from) = channel();
        let (write, orders) = channel();
        let turn = Arc::new(AtomicU64::new(0));
        let awake = Arc::new(AtomicBool::new(true));
        let exe = std::env::current_exe().unwrap_or_default();
        {
            let (to, turn, awake, exe) = (to.clone(), turn.clone(), awake.clone(), exe.clone());
            std::thread::spawn(move || reader(exe, from, to, turn, awake));
        }
        {
            let (to, again) = (to.clone(), read.clone());
            std::thread::spawn(move || writer(exe, orders, to, again));
        }
        let overview = Arc::new(AtomicBool::new(true));
        {
            let (to, awake, overview) = (to.clone(), awake.clone(), overview.clone());
            std::thread::spawn(move || watch(to, awake, overview));
        }
        std::thread::spawn(move || index(to));
        Service { read, write, turn, awake, overview }
    }

    /// Reads this page from now on; the answer's events carry the number given back.
    pub fn open(&self, page: Option<&'static Page>) -> u64 {
        let n = self.turn.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(p) = page {
            let _ = self.read.send(Read::Page(n, p));
        }
        n
    }

    pub fn set(&self, key: String, id: &str, child: Option<Child>, value: Val) {
        let _ = self.write.send(Write::Setting { key, id: id.into(), child, value });
    }

    pub fn set_native(&self, key: String, place: native::Place, value: Val) {
        let _ = self.write.send(Write::Native { key, place, value });
    }
}

/// The handler DLL Windows names for a setting.
fn dll_of(id: &str) -> Option<String> {
    let k = windows_registry::LOCAL_MACHINE.open(format!(r"SOFTWARE\Microsoft\SystemSettings\SettingId\{id}")).ok()?;
    let p = k.get_string("DllPath").ok()?;
    Some(p.replace("%SystemRoot%", &std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())))
}

/// Settings whose handler crashed or hung before on this Windows build: remembered, so a page does not wait for them each time.
fn bad_file() -> Option<PathBuf> {
    Some(words::cache_dir()?.join(format!("handlers-{}.txt", words::stamp())))
}

fn reader(exe: PathBuf, from: Receiver<Read>, to: UnboundedSender<Event>, turn: Arc<AtomicU64>, awake: Arc<AtomicBool>) {
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
    let mut engine = Engine::new(exe);
    engine.bad = bad_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| t.lines().map(str::to_string).collect()).unwrap_or_default();
    let mut dlls: HashMap<&'static str, Option<String>> = HashMap::new();
    let mut now: Option<(u64, &'static Page)> = None;
    let mut seen: HashMap<String, Entry> = HashMap::new();
    let mut seen_native = Vec::new();
    loop {
        let mut first = false;
        match from.recv_timeout(AGAIN) {
            Ok(Read::Page(n, p)) => {
                (now, first) = (Some((n, p)), true);
                seen.clear();
                seen_native.clear();
            }
            Ok(Read::Again) => {}
            Err(RecvTimeoutError::Timeout) if !awake.load(Ordering::Relaxed) => continue,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some((n, page)) = now else { continue };
        let current = || turn.load(Ordering::Relaxed) == n;
        if !current() {
            continue;
        }
        if first || !matches!(page.native.as_str(), "apps" | "fonts" | "about") {
            let rows = native::rows(page);
            if rows != seen_native {
                seen_native = rows.clone();
                let _ = to.unbounded_send(Event::Native(n, rows));
            }
        }
        // (a permission's switches come from native.rs) (in small groups, so that another page is not kept waiting by this one)
        for rows in page.settings.chunks(6) {
            if !current() {
                break;
            }
            let list: Vec<(String, String)> = rows.iter().filter(|r| page.cap.is_empty() || !r.id.contains("_CapabilityAccess_")).filter_map(|r| Some((dlls.entry(&r.id).or_insert_with(|| dll_of(&r.id)).clone()?, r.id.clone()))).collect();
            let bad = engine.bad.len();
            engine.read(&list, &mut |a| {
                if let Answer::Read(r) = a
                    && let Some(row) = rows.iter().find(|x| x.id == r.id)
                {
                    let e = dress(row, r);
                    if seen.get(&row.id) != Some(&e) {
                        seen.insert(row.id.clone(), e.clone());
                        let _ = to.unbounded_send(Event::Entry(n, Box::new(e)));
                    }
                }
            });
            if engine.bad.len() != bad
                && let Some(f) = bad_file()
            {
                let _ = std::fs::create_dir_all(f.parent().unwrap_or(&f));
                let _ = std::fs::write(f, engine.bad.iter().cloned().collect::<Vec<_>>().join("\n"));
            }
        }
        if first && current() {
            let _ = to.unbounded_send(Event::Loaded(n));
        }
        words::save();
    }
}

/// Reads what the overviews show, every two seconds while one is open.
fn watch(to: UnboundedSender<Event>, awake: Arc<AtomicBool>, overview: Arc<AtomicBool>) {
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
    let mut looker = crate::status::Looker::default();
    let mut seen = false;
    loop {
        if !seen || awake.load(Ordering::Relaxed) && overview.load(Ordering::Relaxed) {
            let s = looker.look();
            seen = true;
            if to.unbounded_send(Event::Status(Box::new(s))).is_err() {
                return;
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Puts the words to a reading.
fn dress(row: &Row, r: Reading) -> Entry {
    let own = row.t.as_deref().and_then(words::resource);
    let told = words::from_handler(&r.description);
    let found = || row.s.as_deref().and_then(|s| words::search(&format!("{s}/Description")));
    let last = || matches!(r.kind, Kind::Bool | Kind::List | Kind::Range).then(|| words::named(&row.id).unwrap_or_else(|| words::from_id(&row.id)));
    let title = own.clone().or_else(|| told.clone()).or_else(found).or_else(last);
    let sub = row.d.as_deref().and_then(words::resource).or_else(|| own.and(told)).filter(|s| Some(s) != title.as_ref());
    let options = match r.range {
        Some(_) => row.e.iter().filter_map(|e| words::resource(e)).collect(),
        None => r.options.iter().map(|o| words::from_handler(o).unwrap_or_default()).collect(),
    };
    let children = match &r.value {
        Val::List(l) => l.iter().map(|v| if let Val::Item(i) = v { words::from_handler(&i.description) } else { None }).collect(),
        _ => Vec::new(),
    };
    Entry { r, title, sub, options, children }
}

fn writer(exe: PathBuf, orders: Receiver<Write>, to: UnboundedSender<Event>, again: Sender<Read>) {
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
    // (a process of its own: a write is not kept waiting by a page that is being read)
    let mut engine = Engine::new(exe);
    for o in orders {
        let (key, r) = match o {
            Write::Setting { key, id, child, value } => {
                let r = dll_of(&id).ok_or_else(|| "no handler".to_string()).and_then(|dll| engine.set(&dll, &id, child, value));
                (key, r)
            }
            Write::Native { key, place, value } => (key, native::set(&place, &value)),
        };
        let _ = to.unbounded_send(Event::Written { key, error: r.err() });
        let _ = again.send(Read::Again);
    }
}

pub fn fold(s: &str) -> String {
    s.to_lowercase().replace('ä', "a").replace('ö', "o").replace('ü', "u").replace('ß', "ss").replace("colour", "color").replace("isation", "ization")
}

fn index(to: UnboundedSender<Event>) {
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
    let _ = to.unbounded_send(Event::Me(crate::more::me()));
    for c in layout::cats() {
        words::resource(&c.text);
        for p in c.pages.iter().filter(|p| !p.text.is_empty()) {
            words::resource(&p.text);
        }
        for p in &c.pages {
            words::resource(&p.about());
        }
    }
    let _ = to.unbounded_send(Event::Words(None));
    let mut hits = Vec::new();
    for (cat, c) in layout::cats().iter().enumerate() {
        for (page, p) in c.pages.iter().enumerate() {
            let title = p.title();
            hits.push(Hit { cat, page, id: "", folded: fold(&title), title, keywords: String::new() });
            let mut had = HashSet::new();
            for r in &p.settings {
                let words = |s: &str| words::search(&format!("{s}/HighKeywords")).map(|k| fold(&k)).unwrap_or_default();
                let title = r.t.as_deref().and_then(words::resource).or_else(|| r.s.as_deref().and_then(|s| words::search(&format!("{s}/Description"))));
                if let Some(g) = &r.g {
                    words::resource(g);
                }
                let Some(title) = title.filter(|t| had.insert(t.clone())) else { continue };
                hits.push(Hit { cat, page, id: &r.id, folded: fold(&title), title, keywords: r.k.as_deref().map(words).unwrap_or_default() });
            }
        }
    }
    words::save();
    let _ = to.unbounded_send(Event::Words(Some(Arc::new(hits))));
}

/// The best lines for a query: every word must be in the title or the keywords.
pub fn search<'a>(hits: &'a [Hit], query: &str) -> Vec<&'a Hit> {
    let q = fold(query.trim());
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(u8, usize, &Hit)> = hits
        .iter()
        .filter(|h| words.iter().all(|w| h.folded.contains(w) || h.keywords.contains(w)))
        .map(|h| {
            let page = h.id.is_empty();
            let rank = match () {
                _ if h.folded == q => 0,
                _ if page && h.folded.starts_with(&q) => 1,
                _ if h.folded.starts_with(&q) => 2,
                _ if words.iter().all(|w| h.folded.contains(w)) => 3,
                _ => 4,
            };
            (rank, h.folded.len(), h)
        })
        .collect();
    found.sort_by_key(|(r, l, _)| (*r, *l));
    found.into_iter().map(|(_, _, h)| h).take(60).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(id: &'static str, title: &str, keywords: &str) -> Hit {
        Hit { cat: 0, page: 0, id, title: title.into(), folded: fold(title), keywords: keywords.into() }
    }

    #[test]
    fn titles_before_keywords() {
        let h = [hit("a", "Night light", "blue;screen"), hit("b", "Screen timeout", ""), hit("", "Screen", "")];
        let ids: Vec<_> = search(&h, "Screen").iter().map(|h| h.title.as_str()).collect();
        assert_eq!(ids, ["Screen", "Screen timeout", "Night light"]);
        assert!(search(&h, "screen nothing").is_empty() && search(&h, "  ").is_empty());
    }

    #[test]
    fn both_spellings() {
        assert_eq!(fold("Colours"), fold("colors"));
        assert_eq!(fold("Lautstärke"), "lautstarke");
    }
}
