//! Reads every setting in a "id<TAB>dll<TAB>type" file and writes the answers as JSON lines. Changes nothing.
use rs_engine::client::{Answer, Engine};
use std::io::Write;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).is_some_and(|x| x == rs_engine::worker::ARG) {
        return rs_engine::worker::run();
    }
    let list: Vec<(String, String)> =
        std::fs::read_to_string(&a[1]).unwrap().lines().map(|l| l.split('\t').collect::<Vec<_>>()).filter(|v| v.len() > 1).map(|v| (v[1].to_string(), v[0].to_string())).collect();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap());
    let mut e = Engine::new(std::env::current_exe().unwrap());
    e.read(&list, &mut |r| {
        let v = match r {
            Answer::Read(r) => serde_json::to_string(&r).unwrap(),
            Answer::Missing(id, why) => serde_json::json!({"id": id, "missing": why}).to_string(),
            Answer::Crashed(id) => serde_json::json!({"id": id, "crashed": true}).to_string(),
        };
        writeln!(out, "{v}").unwrap();
        out.flush().unwrap();
    });
}
