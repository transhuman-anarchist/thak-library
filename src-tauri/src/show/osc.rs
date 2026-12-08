//! OSC: in uscita verso i programmi del palco (Resolume, TouchDesigner, QLC+, MadMapper, console
//! luci…), in entrata da telecomandi e controller (TouchOSC, Open Stage Control, Companion…).
//!
//! In uscita ogni destinazione riceve, se lo vuole, i messaggi standard di Thak:
//!   /thak/colpo/<strumento> f forza 0..1     /thak/scena s nome        /thak/scena/numero i
//!   /thak/battito i                           /thak/misura i            /thak/play i 0|1
//!   /thak/tempo f BPM
//! più regole libere: evento → indirizzo e valore, per parlare la lingua del programma che riceve
//! (es. `colpo:rullante` → `/composition/layers/2/clips/1/connect` con `1`).
//!
//! Eventi delle regole: `colpo:<strumento>`, `colpo:*`, `scena:<nome>`, `scena:*`, `battito`,
//! `misura`, `play`, `stop`. Valore: vuoto (nessun argomento), `forza` (0..1), `forza127`,
//! `scena` (nome), `numero` (della scena, da 1), un intero, un decimale (con il punto) o un testo.
//!
//! In entrata (porta scelta, vuota = spento):
//!   /thak/scena s|i      /thak/scena/succ      /thak/scena/prec
//!   /thak/colpo/<strumento> [f]   (colpo finto, per provare o per pad esterni)
//!   /thak/buio i         /thak/prova i (-1 = spenta)

use rosc::{OscMessage, OscPacket, OscType};
use serde::{Deserialize, Serialize};
use std::net::UdpSocket;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Regola {
    pub evento: String,
    pub indirizzo: String,
    pub valore: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Target {
    pub nome: String,
    pub host: String,
    pub porta: u16,
    pub attivo: bool,
    /// Manda anche i messaggi /thak/… standard.
    pub standard: bool,
    pub regole: Vec<Regola>,
}

impl Default for Target {
    fn default() -> Self {
        Target { nome: "Nuova destinazione".into(), host: "127.0.0.1".into(), porta: 7000, attivo: true, standard: true, regole: vec![] }
    }
}

/// Un evento dello show, come lo vedono le regole.
#[derive(Debug, Clone, PartialEq)]
pub enum Evento {
    Colpo { strumento: String, forza: u8 },
    Scena { nome: String, numero: usize },
    Battito(i64),
    Misura(i64),
    Play(bool),
    Tempo(f32),
}

impl Evento {
    fn chiavi(&self) -> Vec<String> {
        match self {
            Evento::Colpo { strumento, .. } => vec![format!("colpo:{strumento}"), "colpo:*".into()],
            Evento::Scena { nome, .. } => vec![format!("scena:{}", nome.to_lowercase()), "scena:*".into()],
            Evento::Battito(_) => vec!["battito".into()],
            Evento::Misura(_) => vec!["misura".into()],
            Evento::Play(true) => vec!["play".into()],
            Evento::Play(false) => vec!["stop".into()],
            Evento::Tempo(_) => vec![],
        }
    }

    fn standard(&self) -> OscMessage {
        let (addr, args) = match self {
            Evento::Colpo { strumento, forza } => (format!("/thak/colpo/{strumento}"), vec![OscType::Float(*forza as f32 / 127.0)]),
            Evento::Scena { nome, .. } => ("/thak/scena".into(), vec![OscType::String(nome.clone())]),
            Evento::Battito(n) => ("/thak/battito".into(), vec![OscType::Int(*n as i32)]),
            Evento::Misura(n) => ("/thak/misura".into(), vec![OscType::Int(*n as i32)]),
            Evento::Play(on) => ("/thak/play".into(), vec![OscType::Int(*on as i32)]),
            Evento::Tempo(b) => ("/thak/tempo".into(), vec![OscType::Float(*b)]),
        };
        OscMessage { addr, args }
    }
}

/// Argomenti di una regola per un evento.
pub fn valore(v: &str, ev: &Evento) -> Vec<OscType> {
    let v = v.trim();
    let forza = match ev {
        Evento::Colpo { forza, .. } => *forza as f32 / 127.0,
        _ => 1.0,
    };
    match v {
        "" => vec![],
        "forza" => vec![OscType::Float(forza)],
        "forza127" => vec![OscType::Int((forza * 127.0).round() as i32)],
        "scena" => match ev {
            Evento::Scena { nome, .. } => vec![OscType::String(nome.clone())],
            _ => vec![],
        },
        "numero" => match ev {
            Evento::Scena { numero, .. } => vec![OscType::Int(*numero as i32)],
            Evento::Battito(n) | Evento::Misura(n) => vec![OscType::Int(*n as i32)],
            _ => vec![],
        },
        _ => {
            if let Ok(i) = v.parse::<i32>() {
                vec![OscType::Int(i)]
            } else if let Ok(f) = v.parse::<f32>() {
                vec![OscType::Float(f)]
            } else {
                vec![OscType::String(v.to_string())]
            }
        }
    }
}

/// Messaggi per una destinazione (standard e regole).
pub fn messages(t: &Target, ev: &Evento) -> Vec<OscMessage> {
    let mut out = Vec::new();
    if t.standard {
        out.push(ev.standard());
        if let Evento::Scena { numero, .. } = ev {
            out.push(OscMessage { addr: "/thak/scena/numero".into(), args: vec![OscType::Int(*numero as i32)] });
        }
    }
    let keys = ev.chiavi();
    for r in &t.regole {
        let e = r.evento.trim().to_lowercase();
        if !r.indirizzo.starts_with('/') || !keys.contains(&e) {
            continue;
        }
        out.push(OscMessage { addr: r.indirizzo.trim().to_string(), args: valore(&r.valore, ev) });
    }
    out
}

#[derive(Clone)]
pub struct Out {
    sock: Arc<Option<UdpSocket>>,
    targets: Arc<Mutex<Vec<Target>>>,
    pub errore: Arc<Mutex<Option<String>>>,
}

impl Out {
    pub fn new(targets: Vec<Target>) -> Self {
        let sock = UdpSocket::bind("0.0.0.0:0").ok();
        if let Some(s) = &sock {
            let _ = s.set_broadcast(true);
        }
        Out { sock: Arc::new(sock), targets: Arc::new(Mutex::new(targets)), errore: Default::default() }
    }

    pub fn set_targets(&self, t: Vec<Target>) {
        *self.targets.lock().unwrap() = t;
    }

    pub fn send(&self, ev: &Evento) {
        let Some(sock) = self.sock.as_ref() else { return };
        let targets = self.targets.lock().unwrap().clone();
        for t in targets.iter().filter(|t| t.attivo) {
            for m in messages(t, ev) {
                let Ok(buf) = rosc::encoder::encode(&OscPacket::Message(m)) else { continue };
                if let Err(e) = sock.send_to(&buf, (t.host.trim(), t.porta)) {
                    *self.errore.lock().unwrap() = Some(format!("{}: {e}", t.nome));
                }
            }
        }
    }
}

/// Comando arrivato da OSC.
#[derive(Debug, Clone, PartialEq)]
pub enum Comando {
    Scena(String),
    ScenaNumero(usize),
    ScenaPasso(i32),
    Colpo { src: usize, forza: u8 },
    Buio(bool),
    Prova(Option<u8>),
    /// Luci di Thak Show (le scene del plugin in REAPER, attraverso il ponte): scena 1-32, GO (+1)
    /// e INDIETRO (-1), master 0-100.
    LuciScena(u8),
    LuciPasso(i32),
    LuciMaster(f64),
}

fn num(a: Option<&OscType>) -> Option<f64> {
    match a? {
        OscType::Int(i) => Some(*i as f64),
        OscType::Float(f) => Some(*f as f64),
        OscType::Double(d) => Some(*d),
        OscType::Long(l) => Some(*l as f64),
        OscType::Bool(b) => Some(*b as i32 as f64),
        _ => None,
    }
}

pub fn parse_comando(m: &OscMessage) -> Option<Comando> {
    let a = m.args.first();
    match m.addr.as_str() {
        "/thak/scena" => match a? {
            OscType::String(s) => Some(Comando::Scena(s.clone())),
            other => num(Some(other)).map(|n| Comando::ScenaNumero(n.max(1.0) as usize)),
        },
        "/thak/scena/succ" => Some(Comando::ScenaPasso(1)),
        "/thak/scena/prec" => Some(Comando::ScenaPasso(-1)),
        "/thak/buio" => Some(Comando::Buio(num(a).unwrap_or(1.0) >= 0.5)),
        "/thak/prova" => Some(Comando::Prova(num(a).filter(|v| *v >= 0.0).map(|v| v.min(255.0) as u8))),
        "/thak/luci/scena" => num(a).map(|n| Comando::LuciScena(n.clamp(1.0, 32.0) as u8)),
        "/thak/luci/go" => Some(Comando::LuciPasso(1)),
        "/thak/luci/indietro" => Some(Comando::LuciPasso(-1)),
        // 0..1 come un fader OSC, o già in percentuale
        "/thak/luci/master" => num(a).map(|v| Comando::LuciMaster(if v <= 1.0 { v * 100.0 } else { v.min(100.0) }.max(0.0))),
        addr => {
            let s = addr.strip_prefix("/thak/colpo/")?;
            let src = crate::show::proto::SOURCES.iter().position(|n| *n == s)?;
            // forza da 0..1, o già da 1..127
            let f = num(a).unwrap_or(1.0);
            let forza = if f <= 1.0 { (f * 127.0).round() } else { f.min(127.0) } as u8;
            Some(Comando::Colpo { src, forza: forza.max(1) })
        }
    }
}

/// Ascolta i comandi OSC su una porta (tutte le interfacce). Il thread finisce quando `stop` diventa vero.
pub fn listen(port: u16, stop: Arc<std::sync::atomic::AtomicBool>, on: impl Fn(Comando) + Send + 'static) -> Result<(), String> {
    let sock = UdpSocket::bind(("0.0.0.0", port)).map_err(|e| format!("porta OSC {port}: {e}"))?;
    sock.set_read_timeout(Some(std::time::Duration::from_millis(300))).map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name("thak-osc-in".into())
        .spawn(move || {
            let mut buf = [0u8; 4096];
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                let Ok((n, _)) = sock.recv_from(&mut buf) else { continue };
                let Ok((_, pkt)) = rosc::decoder::decode_udp(&buf[..n]) else { continue };
                let mut stack = vec![pkt];
                while let Some(p) = stack.pop() {
                    match p {
                        OscPacket::Message(m) => {
                            if let Some(c) = parse_comando(&m) {
                                on(c);
                            }
                        }
                        OscPacket::Bundle(b) => stack.extend(b.content),
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(addr: &str, args: Vec<OscType>) -> OscMessage {
        OscMessage { addr: addr.into(), args }
    }

    #[test]
    fn standard_e_regole() {
        let t = Target {
            regole: vec![
                Regola { evento: "colpo:rullante".into(), indirizzo: "/composition/layers/2/clips/1/connect".into(), valore: "1".into() },
                Regola { evento: "colpo:*".into(), indirizzo: "/flash".into(), valore: "forza".into() },
                Regola { evento: "colpo:cassa".into(), indirizzo: "/kick".into(), valore: "".into() },
                Regola { evento: "scena:ritornello".into(), indirizzo: "/cue/go".into(), valore: "numero".into() },
                Regola { evento: "battito".into(), indirizzo: "senza-barra".into(), valore: "".into() },
            ],
            ..Default::default()
        };
        let ev = Evento::Colpo { strumento: "rullante".into(), forza: 127 };
        let m = messages(&t, &ev);
        assert_eq!(m.len(), 3);
        assert_eq!(m[0], msg("/thak/colpo/rullante", vec![OscType::Float(1.0)]));
        assert_eq!(m[1], msg("/composition/layers/2/clips/1/connect", vec![OscType::Int(1)]));
        assert_eq!(m[2], msg("/flash", vec![OscType::Float(1.0)]));

        let sc = Evento::Scena { nome: "Ritornello".into(), numero: 3 };
        let m = messages(&t, &sc);
        assert_eq!(m.len(), 3);
        assert_eq!(m[1], msg("/thak/scena/numero", vec![OscType::Int(3)]));
        assert_eq!(m[2], msg("/cue/go", vec![OscType::Int(3)]));

        assert_eq!(messages(&Target { standard: false, ..t.clone() }, &Evento::Battito(5)).len(), 0, "regola senza / ignorata");
    }

    #[test]
    fn valori() {
        let ev = Evento::Colpo { strumento: "cassa".into(), forza: 64 };
        assert_eq!(valore("forza127", &ev), vec![OscType::Int(64)]);
        assert_eq!(valore("0.5", &ev), vec![OscType::Float(0.5)]);
        assert_eq!(valore("go", &ev), vec![OscType::String("go".into())]);
        assert_eq!(valore("scena", &ev), vec![]);
    }

    #[test]
    fn comandi() {
        assert_eq!(parse_comando(&msg("/thak/scena", vec![OscType::String("Strofa".into())])), Some(Comando::Scena("Strofa".into())));
        assert_eq!(parse_comando(&msg("/thak/scena", vec![OscType::Float(2.0)])), Some(Comando::ScenaNumero(2)));
        assert_eq!(parse_comando(&msg("/thak/scena/succ", vec![])), Some(Comando::ScenaPasso(1)));
        assert_eq!(parse_comando(&msg("/thak/colpo/cassa", vec![OscType::Float(0.5)])), Some(Comando::Colpo { src: 1, forza: 64 }));
        assert_eq!(parse_comando(&msg("/thak/colpo/rullante", vec![OscType::Int(100)])), Some(Comando::Colpo { src: 0, forza: 100 }));
        assert_eq!(parse_comando(&msg("/thak/colpo/kazoo", vec![])), None);
        assert_eq!(parse_comando(&msg("/thak/buio", vec![OscType::Int(0)])), Some(Comando::Buio(false)));
        assert_eq!(parse_comando(&msg("/thak/prova", vec![OscType::Int(-1)])), Some(Comando::Prova(None)));
        assert_eq!(parse_comando(&msg("/thak/prova", vec![OscType::Int(300)])), Some(Comando::Prova(Some(255))));
        assert_eq!(parse_comando(&msg("/thak/luci/scena", vec![OscType::Int(40)])), Some(Comando::LuciScena(32)));
        assert_eq!(parse_comando(&msg("/thak/luci/go", vec![])), Some(Comando::LuciPasso(1)));
        assert_eq!(parse_comando(&msg("/thak/luci/indietro", vec![OscType::Float(1.0)])), Some(Comando::LuciPasso(-1)));
        assert_eq!(parse_comando(&msg("/thak/luci/master", vec![OscType::Float(0.5)])), Some(Comando::LuciMaster(50.0)));
    }

    #[test]
    fn andata_e_ritorno_udp() {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        // porta libera scelta dal sistema, poi rilasciata per l'ascolto
        let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        listen(port, stop.clone(), move |c| tx.send(c).unwrap()).unwrap();
        let out = Out::new(vec![Target { host: "127.0.0.1".into(), porta: port, ..Default::default() }]);
        out.send(&Evento::Colpo { strumento: "tom".into(), forza: 127 });
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap(), Comando::Colpo { src: 3, forza: 127 });
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}
