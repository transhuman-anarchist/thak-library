//! Diagnostica (iterazione 4): traduce le scorciatoie di REAPER in combinazioni fisiche.
//! Uso: cargo run --example shortcuts_dump -- <actions.json> [reaper-kb.ini]
//! `actions.json` è la risposta di `list_actions` (campo `actions`) salvata su file.
use thak_library_lib::keys::{self, Action, parse_desc, win::WinLayout};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let actions: Vec<Action> = serde_json::from_slice(&std::fs::read(&args[0]).expect("actions.json")).unwrap();
    let kb = args.get(1).and_then(|p| std::fs::read_to_string(p).ok());
    let layout = WinLayout::current();
    let mut skipped = std::collections::BTreeSet::new();
    for a in &actions {
        for d in &a.keys {
            if parse_desc(d, &layout).is_none() {
                skipped.insert(d.clone());
            }
        }
    }
    let map = keys::reaper_shortcuts(kb.as_deref(), &actions, &layout);
    for (combo, refs) in &map {
        let names: Vec<_> = refs.iter().map(|r| format!("{} [{}]", r.name, r.command)).collect();
        println!("{combo:32} {}", names.join(" | "));
    }
    println!("\n{} combinazioni; descrizioni ignorate: {:?}", map.len(), skipped);
}
