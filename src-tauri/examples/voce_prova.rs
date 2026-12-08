//! Prova del riconoscimento vocale sul PC (voce.rs) senza telefono: legge WAV a 16 kHz mono 16 bit,
//! aggiunge silenzio e rumore, li passa a blocchi come farebbe il WebSocket e stampa testo e tempi.
//! Uso: cargo run --release --example voce_prova -- <snr_db|-> file.wav [altri.wav]
//!      (snr "-" = senza rumore; i modelli da resources/voce, `node tools/modello-whisper.mjs`)

use serde_json::json;
use std::path::PathBuf;
use thak_library_lib::voce::{Evento, Motore, SR, Segmentatore, da_trascrivere, prompt, pulisci};

fn wav(p: &str) -> Vec<f32> {
    let b = std::fs::read(p).expect("wav");
    let i = b.windows(4).position(|w| w == b"data").expect("chunk data") + 8;
    b[i..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect()
}

/// Rumore: fruscio più ronzio a 50 Hz e un "brusio" modulato, al rapporto segnale/rumore dato.
fn rumore(x: &mut [f32], snr_db: f32) {
    let pot = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
    let target = pot / 10f32.powf(snr_db / 10.0);
    let mut seme = 12345u32;
    let mut caso = || {
        seme ^= seme << 13;
        seme ^= seme >> 17;
        seme ^= seme << 5;
        seme as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let mut n: Vec<f32> = (0..x.len())
        .map(|i| {
            let t = i as f32 / SR as f32;
            caso() * 0.6 + (t * 50.0 * std::f32::consts::TAU).sin() * 0.3 + (t * 220.0 * std::f32::consts::TAU).sin() * (t * 3.0).sin().abs() * 0.4
        })
        .collect();
    let pn = n.iter().map(|v| v * v).sum::<f32>() / n.len() as f32;
    let k = (target / pn).sqrt();
    n.iter_mut().for_each(|v| *v *= k);
    x.iter_mut().zip(n).for_each(|(a, b)| *a += b);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let snr = args.first().and_then(|s| s.parse::<f32>().ok());
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/voce");
    let t0 = std::time::Instant::now();
    let m = Motore::carica(&dir.join("whisper.bin"), &dir.join("vad.bin")).expect("motore");
    println!("modelli caricati in {} ms", t0.elapsed().as_millis());
    let lib = json!({ "plugin": [
        { "nome": "Pro-Q 4 (FabFilter)", "preferito": true }, { "nome": "ReaEQ (Cockos)" },
        { "nome": "ValhallaVintageVerb (Valhalla DSP)" }, { "nome": "Pro-C 2 (FabFilter)" } ], "preset": [] });
    let pr = prompt(&lib);
    println!("suggerimento: {pr}");
    // primo giro a vuoto: la scheda video compila gli shader
    let t0 = std::time::Instant::now();
    let _ = m.trascrivi(&vec![0.0; SR], &pr);
    println!("riscaldamento {} ms\n", t0.elapsed().as_millis());
    for f in &args[1..] {
        let mut x = vec![0.0; SR];
        x.extend(wav(f));
        x.extend(vec![0.0; 2 * SR]);
        if let Some(s) = snr {
            rumore(&mut x, s);
        }
        let mut seg = Segmentatore::default();
        println!("{f} ({} ms){}", x.len() * 1000 / SR, snr.map(|s| format!(", rumore a {s} dB")).unwrap_or_default());
        for blocco in x.chunks(4096) {
            for e in da_trascrivere(seg.spingi(blocco, &mut |w| m.parla(w))) {
                let (tipo, pcm) = match &e {
                    Evento::Parziale(p) => ("parziale", p),
                    Evento::Finale(p) => ("FINALE  ", p),
                };
                let t0 = std::time::Instant::now();
                let t = m.trascrivi(pcm, &pr).unwrap_or_else(|e| e);
                println!("  {tipo} {:>5} ms audio · {:>4} ms  {:?}", pcm.len() * 1000 / SR, t0.elapsed().as_millis(), pulisci(&t));
            }
        }
    }
}
