//! Accettazione dell'iterazione 5: "catena di 5 FX salvata, caricata su un'altra traccia e identica
//! (stessi parametri) all'originale". Usa il codice dell'app: coda dei comandi, ponte, `tone`.
//!
//! 1. traccia nuova con 5 FX (4 VST2 Cockos + 1 JSFX), parametri impostati a valori casuali;
//! 2. `get_chain` + `tone::write_chain` in FXChains\Thak Library\ (come "Salva tono");
//! 3. `add_chain` (append) su una traccia nuova: stessi FX, stesso stato, stessi parametri;
//! 4. `add_chain` (replace) sulla stessa traccia: di nuovo 5 FX, non 10, e parametri identici;
//! 5. pulizia: Ctrl+Z (40029) di tutti i passi, file di prova cancellato.
//!
//! Uso (REAPER aperto con il ponte ≥ 0.5.0, su un progetto di prova):
//!   cargo run --example accept_iter5
use serde_json::{Value, json};
use std::time::Duration;
use thak_library_lib::{bridge, queue::Queue, tone};

const FX: &[&str] = &[
    "VST2: ReaEQ (Cockos)",
    "VST2: ReaComp (Cockos)",
    "VST2: ReaDelay (Cockos)",
    "VST2: ReaGate (Cockos)",
    "JS: utility/channelmixer",
];

fn call(q: &Queue, cmd: &str, args: Value) -> Value {
    let r = q.call(cmd, args, Duration::from_secs(60)).unwrap_or_else(|e| panic!("{cmd}: {e}"));
    assert!(r.resp["ok"] == true, "{cmd}: {}", r.resp["error"]);
    r.resp["data"].clone()
}

/// Generatore pseudo-casuale deterministico (niente dipendenze).
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

fn main() {
    let q = Queue::start(bridge::ipc_dir());
    let ping = call(&q, "ping", json!({}));
    println!("ponte {} · REAPER {}", ping["bridge_version"], ping["reaper_version"]);
    let fxchains = std::path::PathBuf::from(ping["resource_path"].as_str().unwrap()).join("FXChains");
    let info0 = call(&q, "project_info", json!({}));
    let mut undo_steps = 0;

    // 1. catena di prova
    let first = call(&q, "add_fx", json!({ "fx": FX[0], "target": "new_track", "label": "prova iter5", "track_name": "originale" }));
    let track_a = first["track_guid"].as_str().unwrap().to_string();
    undo_steps += 1;
    for fx in &FX[1..] {
        call(&q, "add_fx", json!({ "fx": fx, "target": "selected", "label": "prova iter5" }));
        undo_steps += 1;
    }
    let before = call(&q, "fx_params", json!({ "track_guid": track_a }));
    let mut rng = Lcg(0x7ac0_2026);
    let mut values = vec![];
    for (i, f) in before["fx"].as_array().unwrap().iter().enumerate() {
        let n = f["params"].as_array().unwrap().len();
        // fino a 10 parametri per FX (non l'ultimo di ogni VST, spesso "Bypass"/"Wet")
        for k in 0..n.saturating_sub(2).min(10) {
            values.push(json!({ "fx": i, "param": k, "value": (rng.next() * 1000.0).round() / 1000.0 }));
        }
    }
    call(&q, "set_fx_params", json!({ "track_guid": track_a, "values": values }));
    undo_steps += 1;
    let a = call(&q, "fx_params", json!({ "track_guid": track_a }));
    println!("catena originale: {} FX, {} parametri impostati a caso", a["fx"].as_array().unwrap().len(), values.len());

    // 2. "Salva tono" (la traccia originale è ancora selezionata)
    let chain = call(&q, "get_chain", json!({}));
    let text = chain["text"].as_str().unwrap();
    let keys = tone::parse_chain(text);
    let rel = tone::new_chain_path(&fxchains, "_accettazione iter5", None);
    tone::write_chain(&fxchains, &rel, text).unwrap();
    println!("salvata: FXChains/{rel} ({} byte, {} FX: {})", text.len(), keys.len(), keys.join(", "));
    assert_eq!(keys, FX, "chiavi lette dal file = FX della catena");

    // 3. caricamento su un'altra traccia (append, traccia nuova)
    let t0 = std::time::Instant::now();
    let b1 = call(&q, "add_chain", json!({ "path": rel, "mode": "append", "target": "new_track", "label": "accettazione", "track_name": "copia" }));
    undo_steps += 1;
    let track_b = b1["track_guid"].as_str().unwrap().to_string();
    assert_ne!(track_a, track_b, "un'altra traccia");
    let b = call(&q, "fx_params", json!({ "track_guid": track_b }));
    println!("caricata (append) su traccia nuova in {} ms: {} FX", t0.elapsed().as_millis(), b["fx"].as_array().unwrap().len());
    compare(&a, &b);

    // 4. replace sulla stessa traccia: la catena viene sostituita, non raddoppiata
    let b2 = call(&q, "add_chain", json!({ "path": rel, "mode": "replace", "target": "selected", "label": "accettazione" }));
    undo_steps += 1;
    assert_eq!(b2["track_guid"], track_b);
    assert_eq!(b2["removed"], 5);
    let c = call(&q, "fx_params", json!({ "track_guid": track_b }));
    println!("replace: tolti {}, ora {} FX", b2["removed"], c["fx"].as_array().unwrap().len());
    compare(&a, &c);

    // 5. pulizia
    let undo = call(&q, "project_info", json!({}))["next_undo"].clone();
    println!("voce di undo dopo il replace: {undo}");
    for _ in 0..undo_steps {
        call(&q, "run_action", json!({ "command_id": 40029 }));
    }
    let info1 = call(&q, "project_info", json!({}));
    std::fs::remove_file(tone::abs_path(&fxchains, &rel)).unwrap();
    assert_eq!((info1["tracks"].clone(), info1["fx"].clone(), info1["next_undo"].clone()), (info0["tracks"].clone(), info0["fx"].clone(), info0["next_undo"].clone()), "Ctrl+Z riporta il progetto allo stato iniziale");
    println!("Ctrl+Z ×{undo_steps}: progetto come all'inizio ({} tracce, {} FX). File di prova cancellato.", info1["tracks"], info1["fx"]);
    println!("ACCETTAZIONE SUPERATA");
}

/// Stessi FX nello stesso ordine, stesso stato attivo, stessi parametri (tolleranza 1e-6).
fn compare(a: &Value, b: &Value) {
    let (fa, fb) = (a["fx"].as_array().unwrap(), b["fx"].as_array().unwrap());
    assert_eq!(fa.len(), fb.len(), "numero di FX");
    let mut n = 0;
    for (x, y) in fa.iter().zip(fb) {
        assert_eq!(x["name"], y["name"]);
        assert_eq!(x["enabled"], y["enabled"], "{}", x["name"]);
        let (pa, pb) = (x["params"].as_array().unwrap(), y["params"].as_array().unwrap());
        assert_eq!(pa.len(), pb.len(), "parametri di {}", x["name"]);
        for (k, (u, v)) in pa.iter().zip(pb).enumerate() {
            let (u, v) = (u.as_f64().unwrap(), v.as_f64().unwrap());
            assert!((u - v).abs() < 1e-6, "{} parametro {k}: {u} contro {v}", x["name"]);
            n += 1;
        }
    }
    println!("  identica: {} FX, {n} parametri uguali", fa.len());
}
