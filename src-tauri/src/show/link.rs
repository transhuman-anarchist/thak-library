//! Collegamento tra l'app e il motore dello show (fase 1 della versione professionale).
//!
//! Il motore è un processo a parte (`thak-motore.exe --motore`): riceve da REAPER, manda DMX e OSC,
//! tiene lo stato di sicurezza. L'app è solo l'interfaccia: se si blocca o si chiude, le luci restano.
//!
//! Protocollo: TCP su 127.0.0.1, una riga JSON per messaggio.
//! - richiesta (app → motore): `{"id": 1, "cmd": "stato", "args": {...}}`; la prima è `ciao`;
//! - risposta: `{"id": 1, "ok": true, "data": ...}` oppure `{"id": 1, "ok": false, "errore": "..."}`;
//! - evento (motore → app): `{"ev": "show-hit", "data": {...}}`, gli stessi nomi degli eventi Tauri.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const PORTA: u16 = 58721;
/// Prima riga attesa da un client: altro che parli su questa porta viene chiuso.
pub const SALUTO: &str = "thak-motore/1";

// ------------------------------------------------------------------ lato motore

/// Chi c'è dall'altra parte di una connessione.
#[derive(Debug, Clone, Default)]
pub struct Sessione {
    pub id: u64,
    /// `app` per Thak Library; altro per strumenti e prove.
    pub ruolo: String,
    /// Ha detto `addio`: si è chiusa apposta, non è un crash.
    pub addio: bool,
}

type Handler = dyn Fn(&str, Value, &mut Sessione) -> Result<Value, String> + Send + Sync;
type OnClose = dyn Fn(&Sessione) + Send + Sync;

#[derive(Clone)]
pub struct Server {
    clients: Arc<Mutex<Vec<(u64, TcpStream)>>>,
    pub porta: u16,
}

impl Server {
    /// Accetta connessioni in un thread; ogni richiesta va a `handler`, la chiusura a `on_close`.
    pub fn start(listener: TcpListener, handler: Arc<Handler>, on_close: Arc<OnClose>) -> Server {
        let porta = listener.local_addr().map(|a| a.port()).unwrap_or(0);
        let server = Server { clients: Default::default(), porta };
        let s2 = server.clone();
        std::thread::Builder::new()
            .name("thak-motore-link".into())
            .spawn(move || {
                let next = AtomicU64::new(1);
                for conn in listener.incoming() {
                    let Ok(stream) = conn else { continue };
                    let _ = stream.set_nodelay(true);
                    let id = next.fetch_add(1, Ordering::SeqCst);
                    let (s3, h, c) = (s2.clone(), handler.clone(), on_close.clone());
                    std::thread::spawn(move || s3.session(id, stream, h, c));
                }
            })
            .expect("thread del motore");
        server
    }

    fn session(&self, id: u64, stream: TcpStream, handler: Arc<Handler>, on_close: Arc<OnClose>) {
        let Ok(writer) = stream.try_clone() else { return };
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() || line.trim() != SALUTO {
            let _ = writer.shutdown(Shutdown::Both);
            return;
        }
        self.clients.lock().unwrap().push((id, writer.try_clone().expect("socket")));
        let mut ses = Sessione { id, ..Default::default() };
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let Ok(req) = serde_json::from_str::<Value>(&line) else { continue };
            let rid = req["id"].clone();
            let cmd = req["cmd"].as_str().unwrap_or_default().to_string();
            let args = req.get("args").cloned().unwrap_or(Value::Null);
            let resp = match handler(&cmd, args, &mut ses) {
                Ok(data) => json!({ "id": rid, "ok": true, "data": data }),
                Err(e) => json!({ "id": rid, "ok": false, "errore": e }),
            };
            if !self.send_to(id, &resp) {
                break;
            }
        }
        self.clients.lock().unwrap().retain(|(i, _)| *i != id);
        on_close(&ses);
    }

    fn send_to(&self, id: u64, v: &Value) -> bool {
        let mut line = v.to_string();
        line.push('\n');
        let mut cl = self.clients.lock().unwrap();
        let Some((_, s)) = cl.iter_mut().find(|(i, _)| *i == id) else { return false };
        s.write_all(line.as_bytes()).is_ok()
    }

    /// Evento a tutti i client collegati.
    pub fn broadcast(&self, ev: &str, data: &Value) {
        let mut line = json!({ "ev": ev, "data": data }).to_string();
        line.push('\n');
        self.clients.lock().unwrap().retain_mut(|(_, s)| s.write_all(line.as_bytes()).is_ok());
    }

    pub fn clients(&self) -> usize {
        self.clients.lock().unwrap().len()
    }
}

// ------------------------------------------------------------------ lato app

type OnEvent = dyn Fn(&str, Value) + Send + Sync;
type OnConnect = dyn Fn(&Client) + Send + Sync;
type Ensure = dyn Fn() + Send + Sync;

struct Inner {
    porta: u16,
    stream: Mutex<Option<TcpStream>>,
    pending: Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>,
    next: AtomicU64,
    collegato: AtomicBool,
}

/// Client dell'app: si collega da solo, si ricollega, e se il motore non risponde chiama `ensure`
/// (che lo avvia). Gli eventi del motore vanno a `on_event`; a ogni collegamento `on_connect`
/// rimanda al motore quello che l'app sa (configurazione, scene, marker).
#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

impl Client {
    pub fn start(porta: u16, on_event: Arc<OnEvent>, on_connect: Arc<OnConnect>, ensure: Arc<Ensure>) -> Client {
        let c = Client {
            inner: Arc::new(Inner { porta, stream: Mutex::new(None), pending: Default::default(), next: AtomicU64::new(1), collegato: AtomicBool::new(false) }),
        };
        let me = c.clone();
        std::thread::Builder::new().name("thak-motore-client".into()).spawn(move || me.run(on_event, on_connect, ensure)).expect("thread client");
        c
    }

    fn run(&self, on_event: Arc<OnEvent>, on_connect: Arc<OnConnect>, ensure: Arc<Ensure>) {
        let mut tentativi = 0u32;
        loop {
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], self.inner.porta));
            let stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(400)) {
                Ok(s) => s,
                Err(_) => {
                    // il primo tentativo fallito avvia il motore; poi lo si riavvia ogni ~5 s
                    if tentativi.is_multiple_of(16) {
                        ensure();
                    }
                    tentativi += 1;
                    std::thread::sleep(Duration::from_millis(300));
                    continue;
                }
            };
            tentativi = 0;
            let _ = stream.set_nodelay(true);
            let Ok(mut w) = stream.try_clone() else { continue };
            if w.write_all(format!("{SALUTO}\n").as_bytes()).is_err() {
                continue;
            }
            *self.inner.stream.lock().unwrap() = Some(w);
            self.inner.collegato.store(true, Ordering::SeqCst);
            let me = self.clone();
            let oc = on_connect.clone();
            std::thread::spawn(move || oc(&me));
            // lettura fino alla caduta del collegamento
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                if let Some(ev) = v["ev"].as_str() {
                    on_event(ev, v["data"].clone());
                } else if let Some(tx) = v["id"].as_u64().and_then(|id| self.inner.pending.lock().unwrap().remove(&id)) {
                    let r = if v["ok"].as_bool() == Some(true) { Ok(v["data"].clone()) } else { Err(v["errore"].as_str().unwrap_or("errore del motore").to_string()) };
                    let _ = tx.send(r);
                }
            }
            self.inner.collegato.store(false, Ordering::SeqCst);
            *self.inner.stream.lock().unwrap() = None;
            for (_, tx) in self.inner.pending.lock().unwrap().drain() {
                let _ = tx.send(Err("motore scollegato".into()));
            }
            on_event("show-motore", json!({ "collegato": false }));
        }
    }

    pub fn collegato(&self) -> bool {
        self.inner.collegato.load(Ordering::SeqCst)
    }

    /// Richiesta al motore con risposta; fallisce subito se il motore non è collegato.
    pub fn call(&self, cmd: &str, args: Value, timeout: Duration) -> Result<Value, String> {
        let id = self.inner.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        self.inner.pending.lock().unwrap().insert(id, tx);
        let mut line = json!({ "id": id, "cmd": cmd, "args": args }).to_string();
        line.push('\n');
        let sent = match self.inner.stream.lock().unwrap().as_mut() {
            Some(s) => s.write_all(line.as_bytes()).is_ok(),
            None => false,
        };
        if !sent {
            self.inner.pending.lock().unwrap().remove(&id);
            return Err("il motore dello show non è collegato".into());
        }
        let r = rx.recv_timeout(timeout).unwrap_or_else(|_| Err(format!("il motore non ha risposto a {cmd}")));
        self.inner.pending.lock().unwrap().remove(&id);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn andata_ritorno_eventi_e_chiusura() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let (close_tx, close_rx) = mpsc::channel::<Sessione>();
        let close_tx = Mutex::new(close_tx);
        let server = Server::start(
            l,
            Arc::new(|cmd, args, ses| match cmd {
                "ciao" => {
                    ses.ruolo = args["ruolo"].as_str().unwrap_or_default().into();
                    Ok(json!({ "versione": "x" }))
                }
                "somma" => Ok(json!(args["a"].as_i64().unwrap() + args["b"].as_i64().unwrap())),
                "addio" => {
                    ses.addio = true;
                    Ok(Value::Null)
                }
                _ => Err(format!("comando sconosciuto: {cmd}")),
            }),
            Arc::new(move |s| close_tx.lock().unwrap().send(s.clone()).unwrap()),
        );
        let (ev_tx, ev_rx) = mpsc::channel::<(String, Value)>();
        let ev_tx = Mutex::new(ev_tx);
        let (con_tx, con_rx) = mpsc::channel::<()>();
        let con_tx = Mutex::new(con_tx);
        let client = Client::start(
            server.porta,
            Arc::new(move |e, v| ev_tx.lock().unwrap().send((e.into(), v)).unwrap()),
            Arc::new(move |c| {
                c.call("ciao", json!({ "ruolo": "app" }), Duration::from_secs(2)).unwrap();
                con_tx.lock().unwrap().send(()).unwrap();
            }),
            Arc::new(|| {}),
        );
        con_rx.recv_timeout(Duration::from_secs(3)).expect("collegato");
        assert!(client.collegato());
        assert_eq!(client.call("somma", json!({ "a": 2, "b": 3 }), Duration::from_secs(2)).unwrap(), json!(5));
        assert!(client.call("boh", Value::Null, Duration::from_secs(2)).unwrap_err().contains("sconosciuto"));
        server.broadcast("show-hit", &json!({ "src": 0 }));
        let (e, v) = ev_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!((e.as_str(), v["src"].as_i64()), ("show-hit", Some(0)));
        client.call("addio", Value::Null, Duration::from_secs(2)).unwrap();
        // il server chiude la sessione quando il client cade: qui si chiude il socket dal lato server
        for (_, s) in server.clients.lock().unwrap().iter() {
            let _ = s.shutdown(Shutdown::Both);
        }
        let ses = close_rx.recv_timeout(Duration::from_secs(3)).expect("sessione chiusa");
        assert_eq!(ses.ruolo, "app");
        assert!(ses.addio, "chiusa apposta: niente riavvio");
    }

    #[test]
    fn senza_motore_avvia_e_fallisce_subito() {
        // una porta libera, nessuno in ascolto
        let porta = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let avvii = Arc::new(AtomicU64::new(0));
        let a2 = avvii.clone();
        let client = Client::start(porta, Arc::new(|_, _| {}), Arc::new(|_| {}), Arc::new(move || {
            a2.fetch_add(1, Ordering::SeqCst);
        }));
        std::thread::sleep(Duration::from_millis(700));
        assert!(avvii.load(Ordering::SeqCst) >= 1, "il client prova ad avviare il motore");
        let t = std::time::Instant::now();
        assert!(client.call("stato", Value::Null, Duration::from_secs(5)).is_err());
        assert!(t.elapsed() < Duration::from_millis(200), "senza motore non si aspetta");
    }

    #[test]
    fn chi_non_saluta_viene_chiuso() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server::start(l, Arc::new(|_, _, _| Ok(Value::Null)), Arc::new(|_| {}));
        let mut s = TcpStream::connect(("127.0.0.1", server.porta)).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut buf = [0u8; 16];
        assert_eq!(std::io::Read::read(&mut s, &mut buf).unwrap_or(0), 0);
        assert_eq!(server.clients(), 0);
    }
}
