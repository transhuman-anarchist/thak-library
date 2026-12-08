//! Client del ponte con REAPER: IPC su cartella (descrizione §6.2).
//! L'app scrive `in/<id>.json.tmp`, lo rinomina in `in/<id>.json` e attende `out/<id>.json`.

use serde::Serialize;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Oltre questa età (secondi) l'heartbeat indica "REAPER non collegato".
pub const HEARTBEAT_MAX_AGE_S: f64 = 3.0;

static SEQ: AtomicU64 = AtomicU64::new(0);

/// Cartella IPC: `THAK_IPC` se impostata, altrimenti `%APPDATA%\REAPER\thak-library-ipc`.
pub fn ipc_dir() -> PathBuf {
    if let Ok(p) = std::env::var("THAK_IPC") {
        return PathBuf::from(p);
    }
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    Path::new(&appdata).join("REAPER").join("thak-library-ipc")
}

fn now_s() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn new_id() -> String {
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("{ms}-{}-{:06}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))
}

#[derive(Serialize, Debug)]
pub struct Reply {
    /// Risposta del ponte: `{ id, ok, data | error, bridge_ms }`.
    pub resp: Value,
    /// Andata e ritorno misurato dall'app, in ms.
    pub ms: f64,
}

/// Invia un comando e attende la risposta (bloccante: va chiamato fuori dal thread della UI).
pub fn send(dir: &Path, cmd: &str, args: Value, timeout: Duration) -> Result<Reply, String> {
    let dir_in = dir.join("in");
    let dir_out = dir.join("out");
    fs::create_dir_all(&dir_in).map_err(|e| format!("cartella IPC non creata: {e}"))?;

    let id = new_id();
    let fin = dir_in.join(format!("{id}.json"));
    let tmp = dir_in.join(format!("{id}.json.tmp"));
    let out = dir_out.join(format!("{id}.json"));
    let body = json!({ "id": id, "cmd": cmd, "args": args }).to_string();

    let t0 = Instant::now();
    fs::write(&tmp, body).map_err(|e| format!("comando non scritto: {e}"))?;
    fs::rename(&tmp, &fin).map_err(|e| format!("comando non rinominato: {e}"))?;

    while t0.elapsed() < timeout {
        if let Ok(raw) = fs::read_to_string(&out) {
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            let _ = fs::remove_file(&out);
            let resp: Value =
                serde_json::from_str(&raw).map_err(|e| format!("risposta non valida: {e}"))?;
            return Ok(Reply { resp, ms });
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let _ = fs::remove_file(&fin);
    Err(format!(
        "nessuna risposta da REAPER a '{cmd}' entro {} ms: il ponte è avviato?",
        timeout.as_millis()
    ))
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Status {
    pub connected: bool,
    pub age_s: Option<f64>,
    pub reaper: Option<String>,
    /// Versione del ponte in esecuzione (iterazione 12: la procedura guidata la confronta con quella inclusa).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridge: Option<String>,
}

/// Stato del collegamento letto da `heartbeat`.
pub fn status(dir: &Path) -> Status {
    status_at(dir, now_s())
}

fn status_at(dir: &Path, now: f64) -> Status {
    let hb = fs::read_to_string(dir.join("heartbeat"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let Some(hb) = hb else {
        return Status { connected: false, age_s: None, reaper: None, bridge: None };
    };
    let age = hb["t"].as_f64().map(|t| now - t);
    let stopped = hb["stopped"].as_bool().unwrap_or(false);
    Status {
        connected: !stopped && age.is_some_and(|a| a <= HEARTBEAT_MAX_AGE_S),
        age_s: age,
        reaper: hb["reaper"].as_str().map(String::from),
        bridge: hb["version"].as_str().map(String::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("thak-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("in")).unwrap();
        fs::create_dir_all(d.join("out")).unwrap();
        d
    }

    /// Finto ponte: risponde al primo comando che trova, come farebbe bridge.lua.
    fn fake_bridge(dir: PathBuf) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            for _ in 0..1000 {
                for e in fs::read_dir(dir.join("in")).unwrap().flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if let Some(id) = name.strip_suffix(".json") {
                        let msg: Value = serde_json::from_str(&fs::read_to_string(e.path()).unwrap()).unwrap();
                        fs::remove_file(e.path()).unwrap();
                        let resp = json!({ "id": id, "ok": true, "data": { "echo": msg["cmd"] } });
                        fs::write(dir.join("out").join(format!("{id}.json")), resp.to_string()).unwrap();
                        return;
                    }
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        })
    }

    #[test]
    fn andata_e_ritorno() {
        let d = temp_dir("rt");
        let h = fake_bridge(d.clone());
        let r = send(&d, "ping", json!({}), Duration::from_secs(2)).unwrap();
        h.join().unwrap();
        assert_eq!(r.resp["ok"], true);
        assert_eq!(r.resp["data"]["echo"], "ping");
        assert!(fs::read_dir(d.join("in")).unwrap().next().is_none(), "in/ deve restare vuota");
        assert!(fs::read_dir(d.join("out")).unwrap().next().is_none(), "la risposta va consumata");
    }

    #[test]
    fn timeout_pulisce_il_comando() {
        let d = temp_dir("to");
        let e = send(&d, "ping", json!({}), Duration::from_millis(50)).unwrap_err();
        assert!(e.contains("nessuna risposta"));
        assert!(fs::read_dir(d.join("in")).unwrap().next().is_none());
    }

    #[test]
    fn stato_da_heartbeat() {
        let d = temp_dir("hb");
        assert!(!status_at(&d, 100.0).connected);
        fs::write(d.join("heartbeat"), r#"{"t":100,"reaper":"7.82/x64","version":"0.8.0"}"#).unwrap();
        assert_eq!(
            status_at(&d, 102.0),
            Status { connected: true, age_s: Some(2.0), reaper: Some("7.82/x64".into()), bridge: Some("0.8.0".into()) }
        );
        assert!(!status_at(&d, 104.0).connected, "più di 3 s: non collegato");
        fs::write(d.join("heartbeat"), r#"{"t":100,"stopped":true}"#).unwrap();
        assert!(!status_at(&d, 100.5).connected, "ponte fermato");
    }
}
