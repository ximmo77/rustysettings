//! The settings engine: Windows' own settings handlers, asked in a process of their own.
//!
//! A handler is a DLL made for the Settings app; some crash when they are asked outside it. So nothing here is called from the
//! window's process: [`worker::run`] is the child, [`client::Engine`] starts it, notices when it dies, leaves the setting that
//! killed it out and starts it again.

pub mod client;
pub mod item;
pub mod text;
pub mod value;
pub mod worker;

use serde::{Deserialize, Serialize};
pub use value::Val;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Custom,
    Display,
    Labeled,
    Bool,
    Range,
    Text,
    List,
    Action,
    Collection,
}

impl Kind {
    pub fn from_raw(n: i32) -> Kind {
        use Kind::*;
        [Custom, Display, Labeled, Bool, Range, Text, List, Action, Collection].get(n as usize).copied().unwrap_or(Custom)
    }
}

/// One setting as its handler shows it now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub id: String,
    pub kind: Kind,
    pub enabled: bool,
    /// Whether it exists on this PC (no pen settings without a pen).
    pub applicable: bool,
    /// Locked by a group policy.
    pub policy: bool,
    pub updating: bool,
    pub description: String,
    pub value: Val,
    /// The choices of a list, as resource names or finished texts.
    #[serde(default)]
    pub options: Vec<String>,
    /// The ends of a slider, when the handler tells them.
    #[serde(default)]
    pub range: Option<(f64, f64)>,
}

pub fn describe(i: &item::ISettingItem, id: &str, depth: u8) -> Reading {
    let kind = Kind::from_raw(i.kind().unwrap_or(0));
    let mut r = Reading {
        id: if id.is_empty() { i.id().map(|s| s.to_string()).unwrap_or_default() } else { id.to_string() },
        kind,
        enabled: i.is_enabled().unwrap_or(false),
        applicable: i.is_applicable().unwrap_or(false),
        policy: i.is_set_by_group_policy().unwrap_or(false),
        updating: i.is_updating().unwrap_or(false),
        description: i.description().map(|s| s.to_string()).unwrap_or_default(),
        value: Val::None,
        options: Vec::new(),
        range: None,
    };
    if r.applicable && !matches!(kind, Kind::Action | Kind::Custom) {
        r.value = i.value("Value").ok().flatten().map(|v| value::read(&v, depth)).unwrap_or(Val::None);
        if kind == Kind::Range {
            let end = |name: &str| match i.value(name).ok().flatten().map(|v| value::read(&v, 0)) {
                Some(Val::Int(n)) => Some(n as f64),
                Some(Val::Num(n)) => Some(n),
                _ => None,
            };
            r.range = end("MinValue").zip(end("MaxValue")).filter(|(a, b)| a < b);
        }
        if kind == Kind::List
            && let Ok(Some(v)) = i.value("PossibleValues")
            && let Val::List(l) = value::read(&v, 1)
        {
            r.options = l
                .into_iter()
                .map(|v| match v {
                    Val::Text(s) => s,
                    Val::Int(n) => n.to_string(),
                    Val::Num(n) => n.to_string(),
                    Val::Item(i) => i.description.clone(),
                    _ => String::new(),
                })
                .collect();
        }
    }
    r
}

/// An entry of a collection. The place alone could name another app after the list changed, so id and words must match too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Child {
    pub at: u32,
    pub id: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Ask {
    /// `(dll, id)` of every setting wanted.
    Read(Vec<(String, String)>),
    Set { dll: String, id: String, child: Option<Child>, value: Val },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Say {
    /// About to touch this setting (if the process dies now, it was this one).
    Begin(String),
    Read(Reading),
    Missing(String, String),
    Set { id: String, error: Option<String> },
    Done,
}
