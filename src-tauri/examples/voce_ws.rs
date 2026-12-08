//! Prova da capo a fondo del riconoscimento vocale sul PC: accende il server del telecomando con i
//! modelli veri, si abbina come un telefono, apre il WebSocket `/voce/ws` e manda i WAV a blocchi
//! di 4096 campioni **in tempo reale** (16 bit, 16 kHz), come la pagina. Stampa ogni messaggio con
//! il tempo dalla fine dell'audio parlato.
//! Uso: cargo run --example voce_ws -- file.wav [altri.wav]

use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use thak_library_lib::{index, remote};
use tungstenite::Message;

fn wav(p: &str) -> Vec<i16> {
    let b = std::fs::read(p).expect("wav");
    let i = b.windows(4).position(|w| w == b"data").expect("chunk data") + 8;
    b[i..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()
}

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/voce");
    let mut c = Connection::open_in_memory().unwrap();
    index::db::migrate(&mut c).unwrap();
    let db = Arc::new(Mutex::new(c));
    let api = remote::Api {
        library: Box::new(|| Ok(json!({ "plugin": [{ "id": 1, "nome": "Pro-Q 4", "preferito": true }, { "id": 2, "nome": "ReaEQ" }, { "id": 3, "nome": "ValhallaVintageVerb" }, { "id": 4, "nome": "Pro-C 2" }], "preset": [] }))),
        status: Box::new(|| json!({})),
        image: Box::new(|_| None),
        load: Box::new(|_, _, _| Ok(json!({}))),
        project: Box::new(|_| Ok(json!({ "tracks": [] }))),
        select: Box::new(|_| Ok(json!({}))),
        fx: Box::new(|_, _, _| Ok(json!({}))),
        chain: Box::new(|_, _| Ok(json!({}))),
        track: Box::new(|_, _| Ok(json!({}))),
        live: Box::new(|| Ok(json!({}))),
        live_go: Box::new(|_, _| Ok(json!({}))),
        voice_file: Box::new(move |n| Some(dir.join(n)).filter(|p| p.is_file())),
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let _g = rt.enter();
    tauri::async_runtime::set(rt.handle().clone());
    let port = 47541;
    let run = remote::start(port, db, api).expect("server");
    std::thread::sleep(Duration::from_millis(200));

    // abbinamento come il telefono
    let body = format!(r#"{{"code":"{}","nome":"prova"}}"#, run.code());
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "POST /api/pair HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let token = serde_json::from_str::<Value>(out.split("\r\n\r\n").nth(1).unwrap()).unwrap()["token"].as_str().unwrap().to_string();

    let t0 = Instant::now();
    let (mut ws, _) = tungstenite::connect(format!("ws://127.0.0.1:{port}/voce/ws?t={token}")).expect("websocket");
    let pronto = ws.read().unwrap();
    println!("{} dopo {} ms (caricamento dei modelli compreso)", pronto, t0.elapsed().as_millis());
    if let tungstenite::stream::MaybeTlsStream::Plain(t) = ws.get_ref() {
        t.set_nonblocking(true).unwrap();
    }
    for f in &files {
        println!("\n{f}");
        let mut x = vec![0i16; 16_000];
        let parlato = wav(f);
        x.extend(&parlato);
        x.extend(vec![0i16; 3 * 16_000]);
        let fine_voce = Duration::from_millis(((16_000 + parlato.len()) * 1000 / 16_000) as u64);
        let inizio = Instant::now();
        for (k, blocco) in x.chunks(4096).enumerate() {
            let b: Vec<u8> = blocco.iter().flat_map(|v| v.to_le_bytes()).collect();
            ws.send(Message::Binary(b.into())).unwrap();
            // tempo reale: il blocco k+1 parte quando il microfono l'avrebbe registrato
            let prossimo = Duration::from_millis(((k + 1) * 4096 * 1000 / 16_000) as u64);
            while inizio.elapsed() < prossimo {
                match ws.read() {
                    Ok(Message::Text(t)) => {
                        let dt = inizio.elapsed().as_millis() as i64 - fine_voce.as_millis() as i64;
                        println!("  {dt:>+6} ms dalla fine della voce  {t}");
                    }
                    Ok(_) => {}
                    Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(5)),
                    Err(e) => panic!("{e}"),
                }
            }
        }
    }
    let _ = ws.close(None);
    run.stop();
}
