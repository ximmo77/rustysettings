//! Reads settings, waits, reads them again (lists fill in late), then times the words.
use rs_engine::{client::{Answer, Engine}, text, worker};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).is_some_and(|x| x == worker::ARG) { return worker::run(); }
    let l: Vec<(String, String)> = std::fs::read_to_string(&a[1]).unwrap().lines().map(|l| { let mut c = l.split('\t'); let id = c.next().unwrap(); (c.next().unwrap().into(), id.into()) }).collect();
    let mut e = Engine::new(std::env::current_exe().unwrap());
    e.read(&l, &mut |_| {});
    std::thread::sleep(std::time::Duration::from_secs(4));
    let mut got = vec![];
    e.read(&l, &mut |x| match x { Answer::Read(r) => got.push(r), Answer::Missing(i, w) => println!("MISSING {i} {w}"), Answer::Crashed(i) => println!("CRASHED {i}") });
    for r in &got { println!("{}", serde_json::to_string(r).unwrap()); }
    let t = std::time::Instant::now();
    let n = got.iter().filter(|r| text::resource(&format!("{}/DisplayName", r.id)).is_some()).count();
    println!("words {n}/{} in {:?}; e.g. {:?}", got.len(), t.elapsed(), text::resource("SettingsPageColors/DisplayName"));
}
