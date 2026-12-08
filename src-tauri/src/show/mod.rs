//! Console live (iterazione 21): REAPER è il centro dello show.
//!
//! In REAPER (JSFX in `show/jsfx`, installati in `Effects/Thak/`):
//! - **Thak Colpo** sulle tracce della batteria (o di voce e altro) riconosce i colpi;
//! - **Thak Luce** (un faro per traccia) e **Thak Canali** (canali DMX liberi) calcolano i valori
//!   DMX da automazioni e reazioni;
//! - **Thak Uscita**, con ReaStream dopo, manda colpi, valori DMX e tempo all'app via UDP;
//! - **Thak Timecode** (versione professionale, fase 2) genera LTC e MTC e manda i colpi come note
//!   MIDI, dalle uscite hardware della sua traccia (l'app non c'entra: solo REAPER e la scheda).
//!
//! Nell'app (questo modulo): ricezione (`proto`), uscita DMX (`dmx`), OSC (`osc`), scene legate ai
//! marker e alle regioni del progetto, eventi per la finestra Palco e per la console.

pub mod analisi;
pub mod dmx;
pub mod link;
pub mod osc;
pub mod proto;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const KEY_CONFIG: &str = "show_config";

/// Comando per Thak Show, dal motore (OSC) al ponte in REAPER: in un thread, perché il ponte risponde
/// al suo giro (fino a ~30 ms) e la ricezione OSC non deve aspettare.
fn luci_al_ponte(args: Value) {
    std::thread::spawn(move || {
        let _ = crate::bridge::send(&crate::bridge::ipc_dir(), "show_ts_set", args, Duration::from_secs(2));
    });
}
pub const KEY_SCENE: &str = "show_scene";
/// Libreria dei fari dell'utente (JSON, fase 4): i fari generici stanno nel frontend.
pub const KEY_FARI: &str = "show_fari";

/// JSFX inclusi nell'app, installati in `Effects/Thak/` della cartella risorse di REAPER.
pub const JSFX: [(&str, &str); 9] = [
    // Thak Show (iterazione 24): tutto lo show in un plugin solo, con le scene; gli altri restano
    // per i progetti di prima e per il rack dell'app
    ("thak_show.jsfx", include_str!("../../../show/jsfx/thak_show.jsfx")),
    ("colpo.jsfx", include_str!("../../../show/jsfx/colpo.jsfx")),
    ("luce.jsfx", include_str!("../../../show/jsfx/luce.jsfx")),
    ("canali.jsfx", include_str!("../../../show/jsfx/canali.jsfx")),
    ("uscita.jsfx", include_str!("../../../show/jsfx/uscita.jsfx")),
    ("timecode.jsfx", include_str!("../../../show/jsfx/timecode.jsfx")),
    ("kit.jsfx", include_str!("../../../show/jsfx/kit.jsfx")),
    ("note.jsfx", include_str!("../../../show/jsfx/note.jsfx")),
    // grafica comune dei JSFX (import thak_ui.jsfx-inc): va nella stessa cartella
    ("thak_ui.jsfx-inc", include_str!("../../../show/jsfx/thak_ui.jsfx-inc")),
];

/// Parti della console rese da `skin/tools/draw_console.py` (manopole, cappucci, tasti, LED, viti,
/// metallo), in `Effects/Thak/thak_console/`: la grafica dei JSFX le incolla con gfx_blit.
pub const JSFX_IMG: [(&str, &[u8]); 8] = [
    ("manopola.png", include_bytes!("../../../show/jsfx/thak_console/manopola.png")),
    ("cappuccio.png", include_bytes!("../../../show/jsfx/thak_console/cappuccio.png")),
    ("tasti.png", include_bytes!("../../../show/jsfx/thak_console/tasti.png")),
    ("led_spento.png", include_bytes!("../../../show/jsfx/thak_console/led_spento.png")),
    ("led_rosso.png", include_bytes!("../../../show/jsfx/thak_console/led_rosso.png")),
    ("led_ottone.png", include_bytes!("../../../show/jsfx/thak_console/led_ottone.png")),
    ("vite.png", include_bytes!("../../../show/jsfx/thak_console/vite.png")),
    ("metallo.png", include_bytes!("../../../show/jsfx/thak_console/metallo.png")),
];

pub fn jsfx_dir(res: &Path) -> PathBuf {
    res.join("Effects").join("Thak")
}

/// Scrive i JSFX (solo quelli cambiati: REAPER ricompila un JSFX quando il file cambia).
pub fn install_jsfx(res: &Path) -> Result<usize, String> {
    let dir = jsfx_dir(res);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut n = 0;
    for (name, text) in JSFX {
        let p = dir.join(name);
        if std::fs::read_to_string(&p).ok().as_deref() != Some(text) {
            std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
            n += 1;
        }
    }
    let img = dir.join("thak_console");
    std::fs::create_dir_all(&img).map_err(|e| format!("{}: {e}", img.display()))?;
    for (name, data) in JSFX_IMG {
        let p = img.join(name);
        if std::fs::read(&p).ok().as_deref() != Some(data) {
            std::fs::write(&p, data).map_err(|e| format!("{}: {e}", p.display()))?;
            n += 1;
        }
    }
    Ok(n)
}

pub fn jsfx_installed(res: &Path) -> bool {
    JSFX.iter().all(|(n, t)| std::fs::read_to_string(jsfx_dir(res).join(n)).ok().as_deref() == Some(*t))
        && JSFX_IMG.iter().all(|(n, d)| std::fs::read(jsfx_dir(res).join("thak_console").join(n)).ok().as_deref() == Some(*d))
}

pub fn cleanup(res: &Path) -> Vec<String> {
    let d = jsfx_dir(res);
    if !d.exists() {
        return vec![];
    }
    vec![match std::fs::remove_dir_all(&d) {
        Ok(()) => format!("cancellata {}", d.display()),
        Err(e) => format!("ERRORE {}: {e}", d.display()),
    }]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub dmx: dmx::Output,
    pub osc: Vec<osc::Target>,
    /// Porta OSC in entrata; `None` = spenta.
    pub osc_in: Option<u16>,
    /// Porta e identificatore di ReaStream.
    pub porta: u16,
    pub ident: String,
    /// Scene scelte dai marker e dalle regioni del progetto.
    pub scene_da_marker: bool,
    /// Monitor della finestra Palco (indice nell'elenco dei monitor).
    pub palco_monitor: Option<usize>,
    /// Palco nel motore (non si interrompe mai) invece che nell'app (si riapre dopo un crash).
    pub palco_nel_motore: bool,
    /// Se l'app si chiude in modo anomalo, il motore la riapre.
    pub riapri_app: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            dmx: dmx::Output::default(),
            osc: vec![],
            osc_in: None,
            porta: proto::PORT,
            ident: proto::IDENT.into(),
            scene_da_marker: true,
            palco_monitor: None,
            palco_nel_motore: false,
            riapri_app: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    /// Inizio e fine in secondi (fine = inizio per i marker).
    pub pos: f64,
    pub end: f64,
    pub nome: String,
    pub regione: bool,
}

/// Quello che il motore sa di una scena (il resto lo usa solo il Palco).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SceneRef {
    pub id: String,
    pub nome: String,
    /// Nome del marker o della regione che la attiva (vuoto = il nome della scena).
    #[serde(default)]
    pub segnale: String,
}

impl SceneRef {
    fn key(&self) -> String {
        let s = if self.segnale.trim().is_empty() { &self.nome } else { &self.segnale };
        s.trim().to_lowercase()
    }
}

pub fn scene_refs(json: &str) -> Vec<SceneRef> {
    #[derive(Deserialize)]
    struct Doc {
        #[serde(default)]
        scene: Vec<SceneRef>,
    }
    serde_json::from_str::<Doc>(json).map(|d| d.scene).unwrap_or_default()
}

/// Marker o regione che vale alla posizione `ms` e la scena che attiva: tra quelli già passati (le
/// regioni solo finché ci si è dentro) e col nome di una scena, il più recente.
pub fn resolve(markers: &[Marker], scenes: &[SceneRef], ms: u32) -> Option<(usize, String)> {
    let t = ms as f64 / 1000.0 + 0.0005;
    let mut best: Option<(usize, f64, String)> = None;
    for (i, m) in markers.iter().enumerate() {
        if m.pos > t || (m.regione && t >= m.end) {
            continue;
        }
        let key = m.nome.trim().to_lowercase();
        let Some(sc) = scenes.iter().find(|s| s.key() == key) else { continue };
        if best.as_ref().is_none_or(|(_, p, _)| m.pos >= *p) {
            best = Some((i, m.pos, sc.id.clone()));
        }
    }
    best.map(|(i, _, id)| (i, id))
}

#[derive(Debug, Clone, Copy, Default)]
struct Stat {
    count: u64,
    vel: u8,
    at: Option<Instant>,
}

#[derive(Default)]
struct State {
    transport: proto::Transport,
    transport_at: Option<Instant>,
    transport_emit: Option<Instant>,
    packets: u64,
    last_packet: Option<Instant>,
    /// Pacchetti degli ultimi 10 s con il buco che li precede (salute del collegamento).
    recenti: std::collections::VecDeque<(Instant, Duration)>,
    hits: [Stat; 8],
    markers: Vec<Marker>,
    markers_rev: i64,
    scenes: Vec<SceneRef>,
    scena: Option<String>,
    /// Marker che ha deciso la scena (o che valeva quando la si è scelta a mano).
    anchor: Option<usize>,
    last_beat: Option<i64>,
    ascolto_errore: Option<String>,
    cfg: Config,
}

type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

#[derive(Clone)]
pub struct Show {
    st: Arc<Mutex<State>>,
    pub dmx: dmx::Dmx,
    pub osc: osc::Out,
    emit: Emit,
    osc_in_stop: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    osc_in_errore: Arc<Mutex<Option<String>>>,
}

impl Show {
    pub fn start(cfg: Config, scenes_json: &str, emit: impl Fn(&str, Value) + Send + Sync + 'static) -> Show {
        let show = Show {
            st: Arc::new(Mutex::new(State { scenes: scene_refs(scenes_json), cfg: cfg.clone(), ..Default::default() })),
            dmx: dmx::Dmx::start(cfg.dmx.clone()),
            osc: osc::Out::new(cfg.osc.clone()),
            emit: Arc::new(emit),
            osc_in_stop: Default::default(),
            osc_in_errore: Default::default(),
        };
        show.restart_osc_in(cfg.osc_in);
        let s2 = show.clone();
        std::thread::Builder::new().name("thak-show-in".into()).spawn(move || s2.receive_loop()).expect("thread show");
        show
    }

    fn receive_loop(&self) {
        let mut sock: Option<(UdpSocket, u16)> = None;
        let mut asm = proto::Assembler::default();
        let mut buf = vec![0u8; 65536];
        // spia "l'app riceve" di Thak Show: l'ora dell'ultimo pacchetto, al più una volta al secondo,
        // nella cartella del ponte (che la passa al plugin)
        let ricevo = crate::bridge::ipc_dir().join("show-ricevo");
        let mut ricevo_t = Instant::now() - Duration::from_secs(10);
        loop {
            let (port, ident) = {
                let s = self.st.lock().unwrap();
                (s.cfg.porta, s.cfg.ident.clone())
            };
            if sock.as_ref().map(|(_, p)| *p) != Some(port) {
                // 127.0.0.1 e non 0.0.0.0: ReaStream tiene la porta su tutte le interfacce, e
                // Windows consegna i pacchetti per 127.0.0.1 al socket più specifico
                sock = match UdpSocket::bind(("127.0.0.1", port)) {
                    Ok(s) => {
                        let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
                        self.st.lock().unwrap().ascolto_errore = None;
                        Some((s, port))
                    }
                    Err(e) => {
                        self.st.lock().unwrap().ascolto_errore = Some(format!("porta {port}: {e}"));
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                };
            }
            let Some((s, _)) = &sock else { continue };
            let Ok((n, _)) = s.recv_from(&mut buf) else { continue };
            let Some(events) = proto::reastream_midi(&buf[..n], &ident) else { continue };
            {
                let mut st = self.st.lock().unwrap();
                let now = Instant::now();
                st.packets += 1;
                let gap = st.last_packet.map(|t| now - t).unwrap_or_default();
                st.last_packet = Some(now);
                st.recenti.push_back((now, gap));
                while st.recenti.front().is_some_and(|(t, _)| now - *t > Duration::from_secs(10)) {
                    st.recenti.pop_front();
                }
            }
            self.dmx.vivo();
            if ricevo_t.elapsed() >= Duration::from_secs(1) {
                ricevo_t = Instant::now();
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let _ = std::fs::write(&ricevo, t.to_string());
            }
            for e in events {
                match proto::decode(e) {
                    Some(proto::Msg::Hit { src, vel }) => self.hit(src as usize, vel),
                    Some(proto::Msg::Dmx { index, value }) => self.dmx.set(index, value),
                    Some(proto::Msg::Cc { n, v }) => {
                        if let Some(t) = asm.feed(n, v) {
                            self.transport(t);
                        }
                    }
                    None => {}
                }
            }
        }
    }

    /// Un colpo, vero (da REAPER) o finto (dalla console o da OSC).
    pub fn hit(&self, src: usize, vel: u8) {
        if src >= proto::SOURCES.len() {
            return;
        }
        {
            let mut st = self.st.lock().unwrap();
            let h = &mut st.hits[src];
            h.count += 1;
            h.vel = vel;
            h.at = Some(Instant::now());
        }
        let nome = proto::SOURCES[src];
        (self.emit)("show-hit", json!({ "src": src, "nome": nome, "forza": vel }));
        self.osc.send(&osc::Evento::Colpo { strumento: nome.into(), forza: vel });
    }

    fn transport(&self, t: proto::Transport) {
        let mut events = Vec::new();
        let (emit_now, scene) = {
            let mut st = self.st.lock().unwrap();
            let prev = st.transport;
            st.transport = t;
            st.transport_at = Some(Instant::now());
            if prev.playing() != t.playing() {
                events.push(osc::Evento::Play(t.playing()));
            }
            if (prev.bpm - t.bpm).abs() > 0.05 {
                events.push(osc::Evento::Tempo(t.bpm));
            }
            // battito e misura: solo in riproduzione, al passaggio di un intero
            if t.playing() {
                let b = t.beat.floor() as i64;
                if st.last_beat.is_some_and(|l| l != b) {
                    let num = t.ts_num.max(1) as i64;
                    events.push(osc::Evento::Battito(b));
                    if b.rem_euclid(num) == 0 {
                        events.push(osc::Evento::Misura(b.div_euclid(num)));
                    }
                }
                st.last_beat = Some(b);
            } else {
                st.last_beat = None;
            }
            let emit_now = st.transport_emit.is_none_or(|e| e.elapsed() >= Duration::from_millis(50)) || prev.play != t.play;
            if emit_now {
                st.transport_emit = Some(Instant::now());
            }
            // scena dai marker: cambia quando cambia il marker che vale
            let mut scene = None;
            if st.cfg.scene_da_marker {
                let r = resolve(&st.markers, &st.scenes, t.ms);
                let idx = r.as_ref().map(|(i, _)| *i);
                if idx != st.anchor {
                    st.anchor = idx;
                    if let Some((_, id)) = r {
                        if st.scena.as_deref() != Some(&id) {
                            scene = Some(id);
                        }
                    }
                }
            }
            (emit_now, scene)
        };
        if emit_now {
            (self.emit)("show-transport", json!({ "play": t.play, "ms": t.ms, "bpm": t.bpm, "beat": t.beat, "ts_num": t.ts_num }));
        }
        for e in &events {
            if let osc::Evento::Battito(b) = e {
                (self.emit)("show-beat", json!({ "beat": b, "misura": b.rem_euclid(t.ts_num.max(1) as i64) == 0 }));
            }
            self.osc.send(e);
        }
        if let Some(id) = scene {
            self.select_scene(&id, false);
        }
    }

    /// Attiva una scena per id. A mano (`manual`), resta fino al prossimo marker di una scena.
    pub fn select_scene(&self, id: &str, manual: bool) -> bool {
        let (nome, numero) = {
            let mut st = self.st.lock().unwrap();
            let Some(i) = st.scenes.iter().position(|s| s.id == id) else { return false };
            st.scena = Some(id.to_string());
            if manual {
                let ms = st.transport.ms;
                st.anchor = resolve(&st.markers, &st.scenes, ms).map(|(i, _)| i);
            }
            (st.scenes[i].nome.clone(), i + 1)
        };
        (self.emit)("show-scene", json!({ "id": id, "nome": nome, "numero": numero }));
        self.osc.send(&osc::Evento::Scena { nome, numero });
        true
    }

    pub fn select_scene_name(&self, name: &str) -> bool {
        let key = name.trim().to_lowercase();
        let id = self.st.lock().unwrap().scenes.iter().find(|s| s.nome.trim().to_lowercase() == key || s.key() == key).map(|s| s.id.clone());
        id.is_some_and(|id| self.select_scene(&id, true))
    }

    pub fn select_scene_number(&self, n: usize) -> bool {
        let id = self.st.lock().unwrap().scenes.get(n.saturating_sub(1)).map(|s| s.id.clone());
        id.is_some_and(|id| self.select_scene(&id, true))
    }

    pub fn step_scene(&self, delta: i32) -> bool {
        let id = {
            let st = self.st.lock().unwrap();
            let n = st.scenes.len() as i32;
            if n == 0 {
                return false;
            }
            let cur = st.scena.as_ref().and_then(|c| st.scenes.iter().position(|s| &s.id == c)).map(|i| i as i32).unwrap_or(-1);
            let next = (cur + delta).clamp(0, n - 1);
            st.scenes[next as usize].id.clone()
        };
        self.select_scene(&id, true)
    }

    pub fn set_scenes_json(&self, json: &str) {
        let mut st = self.st.lock().unwrap();
        st.scenes = scene_refs(json);
        st.anchor = None; // si ricalcola al prossimo trasporto
        if st.scena.as_ref().is_some_and(|c| !st.scenes.iter().any(|s| &s.id == c)) {
            st.scena = None;
        }
    }

    pub fn markers_rev(&self) -> i64 {
        self.st.lock().unwrap().markers_rev
    }

    pub fn set_markers(&self, rev: i64, markers: Vec<Marker>) {
        let mut st = self.st.lock().unwrap();
        st.markers_rev = rev;
        st.markers = markers;
        st.anchor = None;
    }

    pub fn config(&self) -> Config {
        self.st.lock().unwrap().cfg.clone()
    }

    pub fn configure(&self, cfg: Config) {
        let old = std::mem::replace(&mut self.st.lock().unwrap().cfg, cfg.clone());
        self.dmx.configure(cfg.dmx.clone());
        self.osc.set_targets(cfg.osc.clone());
        if old.osc_in != cfg.osc_in {
            self.restart_osc_in(cfg.osc_in);
        }
    }

    fn restart_osc_in(&self, port: Option<u16>) {
        if let Some(stop) = self.osc_in_stop.lock().unwrap().take() {
            stop.store(true, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(350)); // il thread esce al prossimo timeout di lettura
        }
        *self.osc_in_errore.lock().unwrap() = None;
        let Some(port) = port else { return };
        let stop = Arc::new(AtomicBool::new(false));
        let me = self.clone();
        match osc::listen(port, stop.clone(), move |c| me.command(c)) {
            Ok(()) => *self.osc_in_stop.lock().unwrap() = Some(stop),
            Err(e) => *self.osc_in_errore.lock().unwrap() = Some(e),
        }
    }

    pub fn command(&self, c: osc::Comando) {
        match c {
            osc::Comando::Scena(n) => {
                self.select_scene_name(&n);
            }
            osc::Comando::ScenaNumero(n) => {
                self.select_scene_number(n);
            }
            osc::Comando::ScenaPasso(d) => {
                self.step_scene(d);
            }
            osc::Comando::Colpo { src, forza } => self.hit(src, forza),
            osc::Comando::Buio(on) => {
                self.dmx.set_buio(on);
                (self.emit)("show-dmx", json!({ "buio": on }));
            }
            osc::Comando::LuciScena(n) => luci_al_ponte(json!({ "scena": n })),
            osc::Comando::LuciPasso(d) => luci_al_ponte(json!({ "go": d })),
            osc::Comando::LuciMaster(v) => luci_al_ponte(json!({ "master": v })),
            osc::Comando::Prova(v) => {
                self.dmx.set_prova(v);
                (self.emit)("show-dmx", json!({ "prova": v }));
            }
        }
    }

    /// Stato per la console.
    pub fn status(&self) -> Value {
        let st = self.st.lock().unwrap();
        let age = |t: Option<Instant>| t.map(|t| t.elapsed().as_millis() as u64);
        json!({
            "collegato": st.last_packet.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)),
            "pacchetti": st.packets,
            "ultimo_pacchetto_ms": age(st.last_packet),
            // salute: pacchetti al secondo e buco più lungo negli ultimi 10 s
            "pacchetti_al_secondo": st.recenti.iter().filter(|(t, _)| t.elapsed() <= Duration::from_secs(10)).count() as f64 / 10.0,
            "buco_max_ms": st.recenti.iter().filter(|(t, _)| t.elapsed() <= Duration::from_secs(10)).map(|(_, g)| g.as_millis() as u64).max(),
            "ascolto_errore": st.ascolto_errore,
            "trasporto": st.transport,
            "colpi": st.hits.iter().enumerate().map(|(i, h)| json!({
                "nome": proto::SOURCES[i], "conteggio": h.count, "forza": h.vel, "fa_ms": age(h.at),
            })).collect::<Vec<_>>(),
            "marker": st.markers,
            "scena": st.scena,
            "dmx": self.dmx.status(),
            "osc_errore": self.osc.errore.lock().unwrap().clone(),
            "osc_in_errore": self.osc_in_errore.lock().unwrap().clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(pos: f64, end: f64, nome: &str, regione: bool) -> Marker {
        Marker { pos, end, nome: nome.into(), regione }
    }

    #[test]
    fn scene_dai_marker() {
        let scenes = scene_refs(r#"{"scene":[{"id":"a","nome":"Intro"},{"id":"b","nome":"Rit","segnale":"Ritornello"},{"id":"c","nome":"Canzone 2"}]}"#);
        assert_eq!(scenes.len(), 3);
        let mk = vec![
            m(0.0, 0.0, "intro", false),
            m(10.0, 0.0, "Ritornello ", false),
            m(15.0, 0.0, "nota a caso", false),
            m(30.0, 60.0, "Canzone 2", true),
        ];
        assert_eq!(resolve(&mk, &scenes, 0), Some((0, "a".into())));
        assert_eq!(resolve(&mk, &scenes, 9_999), Some((0, "a".into())));
        assert_eq!(resolve(&mk, &scenes, 10_000), Some((1, "b".into())));
        assert_eq!(resolve(&mk, &scenes, 20_000), Some((1, "b".into())), "un marker senza scena non conta");
        assert_eq!(resolve(&mk, &scenes, 45_000), Some((3, "c".into())));
        assert_eq!(resolve(&mk, &scenes, 61_000), Some((1, "b".into())), "fuori dalla regione vale l'ultimo marker");
        assert_eq!(resolve(&[], &scenes, 0), None);
    }

    #[test]
    fn colpi_scene_e_battiti() {
        let (tx, rx) = std::sync::mpsc::channel::<(String, Value)>();
        let tx = Mutex::new(tx);
        let show = Show::start(
            Config { porta: 0, ..Default::default() },
            r#"{"scene":[{"id":"a","nome":"Intro"},{"id":"b","nome":"Strofa"}]}"#,
            move |e, v| tx.lock().unwrap().send((e.to_string(), v)).unwrap(),
        );
        let next = |want: &str| loop {
            let (e, v) = rx.recv_timeout(Duration::from_secs(2)).unwrap();
            if e == want {
                return v;
            }
        };
        show.hit(0, 99);
        assert_eq!(next("show-hit")["nome"], "rullante");
        show.set_markers(1, vec![m(0.0, 0.0, "Intro", false), m(2.0, 0.0, "strofa", false)]);
        let tr = |ms, beat| proto::Transport { play: 1, ms, bpm: 120.0, beat, ts_num: 4 };
        show.transport(tr(100, 0.2));
        assert_eq!(next("show-scene")["id"], "a");
        show.transport(tr(600, 1.2));
        assert_eq!(next("show-beat")["beat"], 1);
        // a mano: resta finché non si passa un altro marker di scena
        assert!(show.select_scene_number(2));
        assert_eq!(next("show-scene")["id"], "b");
        assert!(show.select_scene_name("intro"));
        assert_eq!(next("show-scene")["id"], "a");
        show.transport(tr(1_000, 2.0));
        show.transport(tr(2_100, 4.2));
        assert_eq!(next("show-scene")["id"], "b");
        assert!(!show.select_scene_name("nessuna"));
    }

    #[test]
    fn jsfx_con_la_grafica_di_thak() {
        // la libreria della grafica si installa con i plugin, che la importano tutti
        assert!(JSFX.iter().any(|(n, _)| *n == "thak_ui.jsfx-inc"));
        for (n, t) in JSFX.iter().filter(|(n, _)| n.ends_with(".jsfx")) {
            assert!(t.contains("import thak_ui.jsfx-inc"), "{n} non importa la grafica");
            assert!(t.contains("tu_inizio("), "{n} senza la finestra di Thak");
            // i cursori di REAPER sono nascosti: la finestra mostra tutto
            for l in t.lines().filter(|l| l.starts_with("slider") && l.split(':').next().is_some_and(|k| k[6..].chars().all(|c| c.is_ascii_digit()) && k.len() > 6)) {
                assert!(l.contains(">-"), "{n}: cursore visibile: {l}");
            }
        }
        // ogni parte della console che la grafica carica è installata, ed è un PNG
        let inc = JSFX.iter().find(|(n, _)| *n == "thak_ui.jsfx-inc").unwrap().1;
        for (n, d) in JSFX_IMG {
            assert!(inc.contains(&format!("\"{n}\"")), "{n} non usata dalla grafica");
            assert!(d.starts_with(&[0x89, b'P', b'N', b'G']), "{n} non è un PNG");
        }
    }

    #[test]
    fn thak_show_al_suo_posto() {
        // le azioni "prepara" e "cue al cursore" contano sugli indici dei parametri
        let t = JSFX[0].1;
        let sliders: Vec<u32> = t.lines().filter_map(|l| l.strip_prefix("slider")?.split(':').next()?.parse().ok()).collect();
        assert_eq!(sliders[3], 4, "la Scena è il quarto parametro");
        assert_eq!(sliders.iter().position(|&n| n == 40), Some(6), "l'ingresso 1 parte dal parametro 6");
        assert!(sliders.len() <= 256);
        // nessun nome con le maiuscole che si scontra con una variabile minuscola (EEL non le distingue)
        assert!(!t.contains("nsc ="), "nsc = NSC in EEL");
    }
}
