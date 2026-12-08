//! Uscita DMX: 4 universi da 512 canali, scritti da REAPER (Thak Luce e Thak Canali via Thak Uscita)
//! e mandati a frequenza fissa in Art-Net, sACN (E1.31) o a un'interfaccia USB Enttec DMX USB Pro
//! (e compatibili, sulla porta seriale virtuale).
//!
//! Il motore aggiunge sopra due comandi, che valgono qualunque cosa mandi REAPER: buio totale e
//! prova (tutti i canali a un valore, per controllare i cavi senza REAPER). E lo stato di
//! sicurezza: se REAPER smette di mandare dati, le luci restano, sfumano su un aspetto base o a buio
//! (vedi [`Sicurezza`]).

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::net::{SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const UNIVERSI: usize = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Output {
    /// `spento`, `artnet`, `sacn` o `enttec`.
    pub protocollo: String,
    /// Destinazione: IP del nodo o di broadcast (Art-Net), IP unicast o vuoto per multicast (sACN).
    pub ip: String,
    /// Porta seriale per `enttec` (es. `COM3`).
    pub porta: String,
    /// Universo Art-Net/sACN del primo universo di REAPER (Art-Net parte di solito da 0, sACN da 1).
    pub universo_base: u16,
    /// Pacchetti al secondo per universo (Art-Net consiglia al massimo 44).
    pub frequenza: u32,
    /// Universi mandati sempre, anche tutti a zero (gli altri solo dopo il primo valore non nullo).
    pub universi_sempre: u8,
    pub sicurezza: Sicurezza,
}

/// Cosa fanno le luci se REAPER smette di mandare dati (si blocca, la scheda audio si ferma).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sicurezza {
    /// `tieni` (restano come sono), `base` (sfumano sull'aspetto base) o `buio` (sfumano a buio).
    pub modo: String,
    /// Silenzio tollerato prima di intervenire: un singhiozzo breve non si deve vedere.
    pub attesa_ms: u32,
    /// Durata della sfumatura verso l'aspetto base o il buio.
    pub dissolvenza_ms: u32,
    /// Aspetto base: i valori di ogni universo, catturati dalla console (mancanti = 0).
    pub base: Vec<Vec<u8>>,
}

impl Default for Sicurezza {
    fn default() -> Self {
        // `tieni` finché l'utente non sceglie: senza un aspetto base catturato, `base` sarebbe buio
        Sicurezza { modo: "tieni".into(), attesa_ms: 3000, dissolvenza_ms: 2000, base: vec![] }
    }
}

/// Quanto pesa lo stato di sicurezza dopo `silenzio` senza dati da REAPER: 0 = valori di REAPER,
/// 1 = aspetto di sicurezza pieno. `None` = REAPER non si è ancora mai sentito.
pub fn peso_sicurezza(c: &Sicurezza, silenzio: Option<Duration>) -> f32 {
    let Some(s) = silenzio else { return 0.0 };
    if c.modo != "base" && c.modo != "buio" {
        return 0.0;
    }
    let oltre = s.as_millis() as f32 - c.attesa_ms as f32;
    if oltre <= 0.0 {
        0.0
    } else if c.dissolvenza_ms == 0 {
        1.0
    } else {
        (oltre / c.dissolvenza_ms as f32).min(1.0)
    }
}

impl Default for Output {
    fn default() -> Self {
        Output { protocollo: "spento".into(), ip: "2.255.255.255".into(), porta: String::new(), universo_base: 0, frequenza: 40, universi_sempre: 1, sicurezza: Sicurezza::default() }
    }
}

struct State {
    data: [[u8; 512]; UNIVERSI],
    /// Universo che ha ricevuto almeno un valore non nullo: da quel momento si manda.
    usato: [bool; UNIVERSI],
    buio: bool,
    prova: Option<u8>,
    seq: u8,
    errore: Option<String>,
    inviati: u64,
    /// Ultimo pacchetto da REAPER (per lo stato di sicurezza).
    ultimo_dato: Option<Instant>,
    cfg: Output,
}

impl Default for State {
    fn default() -> Self {
        State { data: [[0; 512]; UNIVERSI], usato: [false; UNIVERSI], buio: false, prova: None, seq: 0, errore: None, inviati: 0, ultimo_dato: None, cfg: Output::default() }
    }
}

#[derive(Clone)]
pub struct Dmx {
    st: Arc<Mutex<State>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub protocollo: String,
    pub errore: Option<String>,
    pub inviati: u64,
    pub buio: bool,
    pub prova: Option<u8>,
    pub usati: Vec<bool>,
    /// Peso dello stato di sicurezza adesso (0 = valori di REAPER).
    pub sicurezza: f32,
    /// Da quanto REAPER non manda dati (`None` = mai sentito).
    pub silenzio_ms: Option<u64>,
}

impl Dmx {
    pub fn start(cfg: Output) -> Self {
        let me = Dmx { st: Arc::new(Mutex::new(State { cfg, ..Default::default() })) };
        let st = me.st.clone();
        std::thread::Builder::new()
            .name("thak-dmx".into())
            .spawn(move || sender(st))
            .expect("thread DMX");
        me
    }

    pub fn set(&self, index: u16, value: u8) {
        let (u, ch) = (index as usize / 512, index as usize % 512);
        if u < UNIVERSI {
            let mut s = self.st.lock().unwrap();
            s.data[u][ch] = value;
            if value > 0 {
                s.usato[u] = true;
            }
        }
    }

    pub fn configure(&self, cfg: Output) {
        let mut s = self.st.lock().unwrap();
        s.cfg = cfg;
        s.errore = None;
    }

    pub fn set_buio(&self, on: bool) {
        self.st.lock().unwrap().buio = on;
    }

    pub fn set_prova(&self, v: Option<u8>) {
        self.st.lock().unwrap().prova = v;
    }

    /// È arrivato un pacchetto da REAPER: lo stato di sicurezza si ritira subito.
    pub fn vivo(&self) {
        self.st.lock().unwrap().ultimo_dato = Some(Instant::now());
    }

    /// Valori correnti (prima di buio e prova), per il monitor.
    pub fn snapshot(&self) -> Vec<Vec<u8>> {
        self.st.lock().unwrap().data.iter().map(|u| u.to_vec()).collect()
    }

    pub fn status(&self) -> Status {
        let s = self.st.lock().unwrap();
        let silenzio = s.ultimo_dato.map(|t| t.elapsed());
        Status {
            protocollo: s.cfg.protocollo.clone(),
            errore: s.errore.clone(),
            inviati: s.inviati,
            buio: s.buio,
            prova: s.prova,
            usati: s.usato.to_vec(),
            sicurezza: peso_sicurezza(&s.cfg.sicurezza, silenzio),
            silenzio_ms: silenzio.map(|d| d.as_millis() as u64),
        }
    }
}

/// Valori da mandare per un universo, con prova, buio e stato di sicurezza applicati.
fn frame(s: &State, u: usize) -> [u8; 512] {
    match (s.buio, s.prova) {
        (_, Some(v)) => [v; 512],
        (true, None) => [0; 512],
        (false, None) => {
            let c = &s.cfg.sicurezza;
            let w = peso_sicurezza(c, s.ultimo_dato.map(|t| t.elapsed()));
            if w <= 0.0 {
                return s.data[u];
            }
            let base = if c.modo == "base" { c.base.get(u) } else { None };
            let mut out = [0u8; 512];
            for (ch, o) in out.iter_mut().enumerate() {
                let a = s.data[u][ch] as f32;
                let b = base.and_then(|b| b.get(ch)).copied().unwrap_or(0) as f32;
                *o = (a + (b - a) * w).round() as u8;
            }
            out
        }
    }
}

enum Link {
    None,
    Udp(UdpSocket),
    Serial(Box<dyn serialport::SerialPort>),
}

fn sender(st: Arc<Mutex<State>>) {
    let mut link = Link::None;
    let mut cfg_used: Option<Output> = None;
    let mut last_err = Instant::now() - Duration::from_secs(10);
    loop {
        let (cfg, frames, seq) = {
            let mut s = st.lock().unwrap();
            s.seq = s.seq.wrapping_add(1).max(1);
            let n = s.cfg.universi_sempre as usize;
            let frames: Vec<(usize, [u8; 512])> = (0..UNIVERSI)
                .filter(|&u| u < n || s.usato[u] || s.prova.is_some())
                .map(|u| (u, frame(&s, u)))
                .collect();
            (s.cfg.clone(), frames, s.seq)
        };
        let period = Duration::from_millis(1000 / cfg.frequenza.clamp(1, 60) as u64);
        if cfg.protocollo == "spento" {
            link = Link::None;
            cfg_used = None;
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        // collegamento da (ri)aprire se la configurazione è cambiata o è caduto
        if cfg_used.as_ref() != Some(&cfg) || matches!(link, Link::None) {
            link = Link::None;
            if last_err.elapsed() >= Duration::from_secs(2) {
                match open(&cfg) {
                    Ok(l) => {
                        link = l;
                        cfg_used = Some(cfg.clone());
                        st.lock().unwrap().errore = None;
                    }
                    Err(e) => {
                        last_err = Instant::now();
                        st.lock().unwrap().errore = Some(e);
                    }
                }
            }
            if matches!(link, Link::None) {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
        }
        let mut res = Ok(());
        for (u, data) in &frames {
            let uni = cfg.universo_base + *u as u16;
            res = match &mut link {
                Link::Udp(sock) => send_udp(sock, &cfg, uni, seq, data),
                Link::Serial(port) if *u == 0 => port.write_all(&enttec_packet(data)).map_err(|e| e.to_string()),
                _ => Ok(()), // l'interfaccia USB porta un universo solo: il primo
            };
            if res.is_err() {
                break;
            }
        }
        {
            let mut s = st.lock().unwrap();
            match res {
                Ok(()) => s.inviati += frames.len() as u64,
                Err(e) => {
                    s.errore = Some(e);
                    link = Link::None;
                    last_err = Instant::now();
                }
            }
        }
        std::thread::sleep(period);
    }
}

fn open(cfg: &Output) -> Result<Link, String> {
    match cfg.protocollo.as_str() {
        "artnet" | "sacn" => {
            let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("socket UDP: {e}"))?;
            sock.set_broadcast(true).map_err(|e| e.to_string())?;
            let _ = sock.set_multicast_ttl_v4(4);
            Ok(Link::Udp(sock))
        }
        "enttec" => {
            if cfg.porta.trim().is_empty() {
                return Err("scegli la porta dell'interfaccia USB".into());
            }
            let p = serialport::new(cfg.porta.trim(), 57_600)
                .timeout(Duration::from_millis(200))
                .open()
                .map_err(|e| format!("{}: {e}", cfg.porta))?;
            Ok(Link::Serial(p))
        }
        p => Err(format!("protocollo sconosciuto: {p}")),
    }
}

fn send_udp(sock: &UdpSocket, cfg: &Output, uni: u16, seq: u8, data: &[u8; 512]) -> Result<(), String> {
    let (pkt, dest) = if cfg.protocollo == "artnet" {
        let ip = if cfg.ip.trim().is_empty() { "2.255.255.255" } else { cfg.ip.trim() };
        (artnet_packet(uni, seq, data), format!("{ip}:6454"))
    } else {
        let ip = if cfg.ip.trim().is_empty() { sacn_multicast(uni) } else { cfg.ip.trim().to_string() };
        (sacn_packet(uni, seq, data), format!("{ip}:5568"))
    };
    let addr: SocketAddr = dest.parse().map_err(|_| format!("indirizzo non valido: {}", cfg.ip))?;
    sock.send_to(&pkt, addr).map(|_| ()).map_err(|e| format!("invio a {dest}: {e}"))
}

/// ArtDmx (Art-Net 4): 18 byte di intestazione e 512 di dati.
pub fn artnet_packet(port_address: u16, seq: u8, data: &[u8; 512]) -> Vec<u8> {
    let mut p = Vec::with_capacity(530);
    p.extend(b"Art-Net\0");
    p.extend(0x5000u16.to_le_bytes()); // OpDmx
    p.extend([0, 14]); // versione del protocollo
    p.push(seq);
    p.push(0); // fisico
    p.push((port_address & 0xFF) as u8); // SubUni
    p.push(((port_address >> 8) & 0x7F) as u8); // Net
    p.extend(512u16.to_be_bytes());
    p.extend(data);
    p
}

/// Identificativo della sorgente sACN: fisso per questa app (CID, 16 byte).
const CID: [u8; 16] = *b"ThakLibraryShow1";

/// Pacchetto E1.31 (sACN) di dati: 638 byte.
pub fn sacn_packet(universe: u16, seq: u8, data: &[u8; 512]) -> Vec<u8> {
    let universe = universe.max(1);
    let mut p = Vec::with_capacity(638);
    // livello radice
    p.extend(0x0010u16.to_be_bytes());
    p.extend(0x0000u16.to_be_bytes());
    p.extend(b"ASC-E1.17\0\0\0");
    p.extend((0x7000u16 | (638 - 16)).to_be_bytes());
    p.extend(0x0000_0004u32.to_be_bytes());
    p.extend(CID);
    // livello di inquadramento
    p.extend((0x7000u16 | (638 - 38)).to_be_bytes());
    p.extend(0x0000_0002u32.to_be_bytes());
    let mut name = b"Thak Library".to_vec();
    name.resize(64, 0);
    p.extend(name);
    p.push(100); // priorità
    p.extend(0u16.to_be_bytes()); // indirizzo di sincronizzazione
    p.push(seq);
    p.push(0); // opzioni
    p.extend(universe.to_be_bytes());
    // livello DMP
    p.extend((0x7000u16 | (638 - 115)).to_be_bytes());
    p.push(0x02);
    p.push(0xa1);
    p.extend(0u16.to_be_bytes());
    p.extend(1u16.to_be_bytes());
    p.extend(513u16.to_be_bytes());
    p.push(0); // codice di inizio
    p.extend(data);
    p
}

/// Indirizzo multicast sACN di un universo: 239.255.alto.basso.
pub fn sacn_multicast(universe: u16) -> String {
    let u = universe.max(1);
    format!("239.255.{}.{}", u >> 8, u & 0xFF)
}

/// Pacchetto "Output Only Send DMX" (etichetta 6) di Enttec DMX USB Pro.
pub fn enttec_packet(data: &[u8; 512]) -> Vec<u8> {
    let len = 513u16;
    let mut p = Vec::with_capacity(518);
    p.push(0x7E);
    p.push(6);
    p.extend(len.to_le_bytes());
    p.push(0); // codice di inizio
    p.extend(data);
    p.push(0xE7);
    p
}

/// Porte seriali presenti (per scegliere l'interfaccia USB).
pub fn serial_ports() -> Vec<String> {
    serialport::available_ports().map(|v| v.into_iter().map(|p| p.port_name).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artnet() {
        let mut d = [0u8; 512];
        d[0] = 255;
        d[511] = 7;
        let p = artnet_packet(0x0123, 9, &d);
        assert_eq!(p.len(), 530);
        assert_eq!(&p[..8], b"Art-Net\0");
        assert_eq!(&p[8..10], &[0x00, 0x50]);
        assert_eq!(&p[10..12], &[0, 14]);
        assert_eq!(p[12], 9);
        assert_eq!((p[14], p[15]), (0x23, 0x01));
        assert_eq!(&p[16..18], &[0x02, 0x00]);
        assert_eq!((p[18], p[529]), (255, 7));
    }

    #[test]
    fn sacn() {
        let d = [3u8; 512];
        let p = sacn_packet(258, 5, &d);
        assert_eq!(p.len(), 638);
        assert_eq!(&p[4..16], b"ASC-E1.17\0\0\0");
        assert_eq!(u16::from_be_bytes([p[16], p[17]]) & 0x0FFF, 622);
        assert_eq!(u16::from_be_bytes([p[38], p[39]]) & 0x0FFF, 600);
        assert_eq!(p[108], 100, "priorità");
        assert_eq!(p[111], 5, "sequenza");
        assert_eq!(u16::from_be_bytes([p[113], p[114]]), 258, "universo");
        assert_eq!(u16::from_be_bytes([p[115], p[116]]) & 0x0FFF, 523);
        assert_eq!(u16::from_be_bytes([p[123], p[124]]), 513);
        assert_eq!(p[125], 0, "codice di inizio");
        assert_eq!(p[126], 3);
        assert_eq!(sacn_multicast(258), "239.255.1.2");
        assert_eq!(sacn_multicast(0), "239.255.0.1");
    }

    #[test]
    fn enttec() {
        let p = enttec_packet(&[1u8; 512]);
        assert_eq!(p.len(), 518);
        assert_eq!(&p[..5], &[0x7E, 6, 0x01, 0x02, 0]);
        assert_eq!(p[517], 0xE7);
    }

    #[test]
    fn buio_e_prova() {
        let mut s = State::default();
        s.data[0][3] = 200;
        assert_eq!(frame(&s, 0)[3], 200);
        s.buio = true;
        assert_eq!(frame(&s, 0)[3], 0);
        s.prova = Some(60);
        assert_eq!(frame(&s, 0)[100], 60, "la prova vince sul buio");
    }

    #[test]
    fn sicurezza() {
        let mut c = Sicurezza { modo: "base".into(), attesa_ms: 1000, dissolvenza_ms: 2000, base: vec![vec![0, 100]] };
        let ms = |n| Some(Duration::from_millis(n));
        assert_eq!(peso_sicurezza(&c, None), 0.0, "REAPER mai sentito: niente");
        assert_eq!(peso_sicurezza(&c, ms(900)), 0.0, "un singhiozzo non si vede");
        assert!((peso_sicurezza(&c, ms(2000)) - 0.5).abs() < 0.01);
        assert_eq!(peso_sicurezza(&c, ms(9000)), 1.0);
        c.dissolvenza_ms = 0;
        assert_eq!(peso_sicurezza(&c, ms(1001)), 1.0, "senza sfumatura: subito");
        c.modo = "tieni".into();
        assert_eq!(peso_sicurezza(&c, ms(60_000)), 0.0);

        // nella trama mandata: a metà sfumatura verso la base, poi base piena; il ritorno è subito
        let mut s = State::default();
        s.data[0][0] = 200;
        s.data[0][1] = 200;
        s.cfg.sicurezza = Sicurezza { modo: "base".into(), attesa_ms: 0, dissolvenza_ms: 0, base: vec![vec![0, 100]] };
        s.ultimo_dato = Some(Instant::now() - Duration::from_millis(50));
        let f = frame(&s, 0);
        assert_eq!((f[0], f[1], f[2]), (0, 100, 0));
        assert_eq!(frame(&s, 1)[0], 0, "universo senza base: zero");
        s.cfg.sicurezza.modo = "buio".into();
        assert_eq!(frame(&s, 0)[1], 0);
        s.ultimo_dato = Some(Instant::now() + Duration::from_secs(1));
        assert_eq!(frame(&s, 0)[1], 200, "REAPER è tornato");
        s.cfg.sicurezza.modo = "tieni".into();
        s.ultimo_dato = Some(Instant::now() - Duration::from_secs(60));
        assert_eq!(frame(&s, 0)[1], 200);
    }

    #[test]
    fn invio_artnet_in_locale() {
        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let port = rx.local_addr().unwrap().port();
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        let cfg = Output { protocollo: "artnet".into(), ip: "127.0.0.1".into(), ..Default::default() };
        // porta Art-Net fissa (6454): qui si manda a mano alla porta di prova
        let pkt = artnet_packet(cfg.universo_base, 1, &[9; 512]);
        sock.send_to(&pkt, ("127.0.0.1", port)).unwrap();
        let mut buf = [0u8; 600];
        let (n, _) = rx.recv_from(&mut buf).unwrap();
        assert_eq!(n, 530);
        assert_eq!(buf[18], 9);
    }
}
