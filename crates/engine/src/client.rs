//! The window's side: starts the worker, asks it, and starts it again when a handler takes it down.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use crate::{Ask, Reading, Say, Val, worker};

/// One setting may take this long before it counts as hung.
const PATIENCE: Duration = Duration::from_secs(6);

pub struct Engine {
    exe: PathBuf,
    run: Option<Run>,
    /// Settings that crashed or hung the worker: not asked again.
    pub bad: HashSet<String>,
    /// Failed once: some handlers only hang now and then, so each gets a second try in a fresh worker.
    doubt: HashSet<String>,
}

struct Run {
    child: Child,
    to: ChildStdin,
    from: Receiver<Say>,
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub enum Answer {
    Read(Reading),
    Missing(String, String),
    /// This one took the worker down (or never answered).
    Crashed(String),
}

impl Engine {
    /// `exe` is a program that calls [`worker::run`] when its first argument is [`worker::ARG`].
    pub fn new(exe: PathBuf) -> Engine {
        Engine { exe, run: None, bad: HashSet::new(), doubt: HashSet::new() }
    }

    fn run(&mut self) -> std::io::Result<&mut Run> {
        if self.run.is_none() {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let mut child = Command::new(&self.exe)
                .arg(worker::ARG)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()?;
            let (tx, from) = channel();
            let out = BufReader::new(child.stdout.take().ok_or(std::io::ErrorKind::BrokenPipe)?);
            let to = child.stdin.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
            std::thread::spawn(move || {
                for l in out.lines().map_while(Result::ok) {
                    if let Ok(s) = serde_json::from_str(&l)
                        && tx.send(s).is_err()
                    {
                        break;
                    }
                }
            });
            self.run = Some(Run { child, to, from });
        }
        self.run.as_mut().ok_or_else(|| std::io::ErrorKind::BrokenPipe.into())
    }

    fn send(&mut self, ask: &Ask) -> std::io::Result<()> {
        let mut line = serde_json::to_vec(ask)?;
        line.push(b'\n');
        let r = self.run()?;
        r.to.write_all(&line)?;
        r.to.flush()
    }

    /// Reads every `(dll, id)`, telling `each` as they come.
    pub fn read(&mut self, list: &[(String, String)], each: &mut dyn FnMut(Answer)) {
        let mut left: Vec<(String, String)> = list.iter().filter(|(_, id)| !self.bad.contains(id)).cloned().collect();
        let mut barren = 0;
        while !left.is_empty() && barren < 3 {
            let before = left.len();
            if self.send(&Ask::Read(left.clone())).is_err() {
                self.run = None;
                barren += 1;
                continue;
            }
            let (mut at, mut doubted) = (None::<String>, false);
            loop {
                let Some(run) = self.run.as_ref() else { break };
                match run.from.recv_timeout(PATIENCE) {
                    Ok(Say::Begin(id)) => at = Some(id),
                    Ok(Say::Read(r)) => {
                        left.retain(|(_, id)| *id != r.id);
                        each(Answer::Read(r));
                    }
                    Ok(Say::Missing(id, why)) => {
                        left.retain(|(_, x)| *x != id);
                        each(Answer::Missing(id, why));
                    }
                    Ok(Say::Set { .. }) => {}
                    Ok(Say::Done) => return,
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                        self.run = None;
                        if let Some(id) = at.take() {
                            let one = left.iter().position(|(_, x)| *x == id).map(|i| left.remove(i));
                            if self.doubt.insert(id.clone()) {
                                left.extend(one);
                                doubted = true;
                            } else {
                                self.bad.insert(id.clone());
                                each(Answer::Crashed(id));
                            }
                        }
                        break;
                    }
                }
            }
            barren = if left.len() == before && !doubted { barren + 1 } else { 0 };
        }
    }

    /// Writes one setting. `child` is the entry of a collection (one app of a permission page).
    pub fn set(&mut self, dll: &str, id: &str, child: Option<crate::Child>, value: Val) -> Result<(), String> {
        let ask = Ask::Set { dll: dll.into(), id: id.into(), child, value };
        self.send(&ask).map_err(|e| e.to_string())?;
        let mut result = Err("no answer".to_string());
        loop {
            let Some(run) = self.run.as_ref() else { return result };
            // (longer: Windows may ask for administrator rights here)
            match run.from.recv_timeout(Duration::from_secs(60)) {
                Ok(Say::Set { error, .. }) => result = error.map_or(Ok(()), Err),
                Ok(Say::Done) => return result,
                Ok(_) => {}
                Err(_) => {
                    self.run = None;
                    return Err("the Windows handler stopped while changing this setting".into());
                }
            }
        }
    }
}
