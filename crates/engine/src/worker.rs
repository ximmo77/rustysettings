//! The child process: one JSON line in, JSON lines out.

use std::collections::HashMap;
use std::io::{BufRead, Write};

use windows_core::Interface;

use crate::item::{self, ISettingItem};
use crate::{Ask, Child, Say, Val, describe, value};

pub const ARG: &str = "--engine";

fn say(s: &Say) {
    let mut o = std::io::stdout().lock();
    let _ = serde_json::to_writer(&mut o, s);
    let _ = o.write_all(b"\n");
    let _ = o.flush();
}

pub fn run() {
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        // a handler that crashes must not put a Windows error box on the screen
        use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    }
    // kept open: many handlers fill their value in after they were opened
    let mut open: HashMap<String, ISettingItem> = HashMap::new();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(ask) = serde_json::from_str::<Ask>(&line) else { continue };
        match ask {
            Ask::Read(list) => {
                for (dll, id) in list {
                    say(&Say::Begin(id.clone()));
                    match get(&mut open, &dll, &id) {
                        Ok(i) => say(&Say::Read(describe(&i, &id, 2))),
                        Err(e) => say(&Say::Missing(id, e.message())),
                    }
                }
            }
            Ask::Set { dll, id, child, value } => {
                say(&Say::Begin(id.clone()));
                let r = get(&mut open, &dll, &id).and_then(|i| match &child {
                    None => set(&i, &value),
                    Some(c) => set(&child_of(&i, c)?, &value),
                });
                say(&Say::Set { id, error: r.err().map(|e| format!("{} (0x{:08X})", e.message(), e.code().0)) });
            }
        }
        say(&Say::Done);
    }
    // the handlers' own threads are not waited for
    std::process::exit(0);
}

fn get(open: &mut HashMap<String, ISettingItem>, dll: &str, id: &str) -> windows_core::Result<ISettingItem> {
    if let Some(i) = open.get(id) {
        return Ok(i.clone());
    }
    let i = item::open(dll, id)?;
    open.insert(id.to_string(), i.clone());
    Ok(i)
}

fn set(i: &ISettingItem, v: &Val) -> windows_core::Result<()> {
    let old = i.value("Value").ok().flatten();
    i.set_value("Value", &value::write_like(old.as_ref(), v)?)
}

fn child_of(i: &ISettingItem, child: &Child) -> windows_core::Result<ISettingItem> {
    let gone = || windows_core::Error::new(windows_core::HRESULT(0x80070490u32 as i32), "not in the list any more");
    // (a list just opened fills in a moment later)
    let mut c = Err(gone());
    for _ in 0..40 {
        let l = i.value("Value")?.ok_or_else(gone)?.cast::<windows_collections::IVector<ISettingItem>>()?;
        c = l.GetAt(child.at).map_err(|_| gone());
        if c.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let c = c?;
    let same = c.id().is_ok_and(|x| x == child.id.as_str()) && c.description().is_ok_and(|x| x == child.description.as_str());
    if same { Ok(c) } else { Err(gone()) }
}
