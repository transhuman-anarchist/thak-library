//! Coda dei comandi verso il ponte: un solo thread li invia in ordine di arrivo, così due
//! clic ravvicinati non si sovrappongono in REAPER e le risposte tornano a chi le ha chieste.

use crate::bridge::{self, Reply};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

struct Job {
    cmd: String,
    args: Value,
    timeout: Duration,
    reply: Sender<Result<Reply, String>>,
}

#[derive(Clone)]
pub struct Queue {
    tx: Sender<Job>,
}

impl Queue {
    pub fn start(dir: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let d = dir;
        std::thread::spawn(move || {
            for job in rx {
                // REAPER non collegato: errore subito, invece di aspettare il timeout
                let st = bridge::status(&d);
                let res = if !st.connected {
                    Err("REAPER non collegato: avvia bridge.lua (Actions > Load ReaScript)".to_string())
                } else {
                    bridge::send(&d, &job.cmd, job.args, job.timeout)
                };
                let _ = job.reply.send(res);
            }
        });
        Queue { tx }
    }

    /// Accoda un comando e attende la risposta (bloccante: chiamare fuori dal thread della UI).
    pub fn call(&self, cmd: &str, args: Value, timeout: Duration) -> Result<Reply, String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(Job { cmd: cmd.into(), args, timeout, reply })
            .map_err(|_| "coda dei comandi chiusa".to_string())?;
        rx.recv().map_err(|_| "coda dei comandi chiusa".to_string())?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::sync::{Arc, Mutex};

    /// Finto ponte con heartbeat: risponde a ogni comando annotando l'ordine di arrivo.
    fn fake(dir: PathBuf, n: usize, seen: Arc<Mutex<Vec<String>>>) -> std::thread::JoinHandle<()> {
        fs::create_dir_all(dir.join("in")).unwrap();
        fs::create_dir_all(dir.join("out")).unwrap();
        std::thread::spawn(move || {
            let mut done = 0;
            while done < n {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
                // scrittura atomica come nel ponte vero: altrimenti la coda può leggere un file a metà
                fs::write(dir.join("heartbeat.tmp"), format!(r#"{{"t":{now}}}"#)).unwrap();
                fs::rename(dir.join("heartbeat.tmp"), dir.join("heartbeat")).unwrap();
                let mut names: Vec<_> = fs::read_dir(dir.join("in")).unwrap().flatten()
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| n.ends_with(".json")).collect();
                names.sort();
                for name in names {
                    let path = dir.join("in").join(&name);
                    let msg: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
                    fs::remove_file(&path).unwrap();
                    seen.lock().unwrap().push(msg["args"]["n"].to_string());
                    let id = name.trim_end_matches(".json");
                    let out = json!({ "id": id, "ok": msg["args"]["n"] != 3, "error": "finto errore" });
                    fs::write(dir.join("out").join(name), out.to_string()).unwrap();
                    done += 1;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    }

    #[test]
    fn comandi_in_ordine_ed_errori_esatti() {
        let d = std::env::temp_dir().join(format!("thak-queue-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let seen = Arc::new(Mutex::new(vec![]));
        let h = fake(d.clone(), 5, seen.clone());
        std::thread::sleep(Duration::from_millis(30));
        let q = Queue::start(d.clone());
        let handles: Vec<_> = (0..5)
            .map(|n| {
                let q = q.clone();
                std::thread::sleep(Duration::from_millis(3));
                std::thread::spawn(move || q.call("add_fx", json!({ "n": n }), Duration::from_secs(3)))
            })
            .collect();
        let res: Vec<_> = handles.into_iter().map(|h| h.join().unwrap().unwrap()).collect();
        h.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), ["0", "1", "2", "3", "4"], "un comando alla volta, in ordine");
        assert_eq!(res[3].resp["ok"], false);
        assert_eq!(res[3].resp["error"], "finto errore");
    }

    #[test]
    fn non_collegato_risponde_subito() {
        let d = std::env::temp_dir().join(format!("thak-queue-off-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let q = Queue::start(d);
        let t0 = std::time::Instant::now();
        let e = q.call("ping", json!({}), Duration::from_secs(5)).unwrap_err();
        assert!(e.contains("non collegato"));
        assert!(t0.elapsed() < Duration::from_millis(500));
    }
}
