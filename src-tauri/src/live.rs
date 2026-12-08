//! Modalità live (P4, iterazione 11): un banco di 16 posizioni con preset di tono, richiamate dal
//! MIDI (nota o CC per posizione, Program Change, successivo e precedente) o dallo schermo live.
//!
//! Regole:
//! - un colpo entro 300 ms dall'ultimo accettato si ignora (doppio colpo, rimbalzo del pad);
//! - un colpo sulla posizione già attiva, o già in caricamento, si ignora;
//! - i cambi passano da un solo esecutore: se ne arrivano altri mentre un preset si carica, al
//!   termine si carica solo l'ultimo richiesto. Nessun caricamento si sovrappone o si ripete.

use rusqlite::{Connection, OptionalExtension, params};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

type R<T> = rusqlite::Result<T>;

pub const POSIZIONI: i64 = 16;
pub const DOPPIO_COLPO: Duration = Duration::from_millis(300);

/// Program Change: vuoto = spento, `0` = ogni canale, `1`..`16` = solo quel canale. PC n → posizione n+1.
pub const KEY_PC: &str = "live_pc";
/// `replace` (default: il tono prende il posto della catena) o `append`.
pub const KEY_MODO: &str = "live_modo";
pub const KEY_SUCC: &str = "live_midi_succ";
pub const KEY_PREC: &str = "live_midi_prec";

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Voce {
    pub pos: i64,
    pub preset_id: i64,
    pub variante_id: Option<i64>,
    pub midi: Option<String>,
    pub nome: String,
    pub strumento: String,
    /// Nome della variante, solo se ne è scelta una precisa.
    pub variante: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Config {
    pub pc: Option<u8>,
    pub modo: String,
    pub succ: Option<String>,
    pub prec: Option<String>,
}

pub fn list(c: &Connection) -> R<Vec<Voce>> {
    c.prepare(
        "SELECT l.pos, l.preset_id, l.variante_id, l.midi, p.nome, p.strumento, v.nome
         FROM live_voce l JOIN preset_tono p ON p.id = l.preset_id
         LEFT JOIN variante v ON v.id = l.variante_id ORDER BY l.pos",
    )?
    .query_map([], |r| {
        Ok(Voce {
            pos: r.get(0)?,
            preset_id: r.get(1)?,
            variante_id: r.get(2)?,
            midi: r.get(3)?,
            nome: r.get(4)?,
            strumento: r.get(5)?,
            variante: r.get(6)?,
        })
    })?
    .collect()
}

fn check_pos(pos: i64) -> R<()> {
    if (1..=POSIZIONI).contains(&pos) {
        Ok(())
    } else {
        Err(rusqlite::Error::InvalidParameterName(format!("posizione fuori dal banco: {pos}")))
    }
}

/// Mette un preset (o una sua variante) in una posizione; la nota assegnata alla posizione resta.
pub fn set(c: &Connection, pos: i64, preset_id: i64, variante_id: Option<i64>) -> R<()> {
    check_pos(pos)?;
    c.execute(
        "INSERT INTO live_voce (pos, preset_id, variante_id) VALUES (?1, ?2, ?3)
         ON CONFLICT(pos) DO UPDATE SET preset_id = excluded.preset_id, variante_id = excluded.variante_id",
        params![pos, preset_id, variante_id],
    )?;
    Ok(())
}

/// Prima posizione libera, o `None` se il banco è pieno.
pub fn first_free(c: &Connection) -> R<Option<i64>> {
    let used: Vec<i64> = c.prepare("SELECT pos FROM live_voce")?.query_map([], |r| r.get(0))?.collect::<R<_>>()?;
    Ok((1..=POSIZIONI).find(|p| !used.contains(p)))
}

pub fn clear(c: &Connection, pos: i64) -> R<()> {
    c.execute("DELETE FROM live_voce WHERE pos = ?1", [pos])?;
    Ok(())
}

/// Scambia due posizioni (con le loro note).
pub fn swap(c: &mut Connection, a: i64, b: i64) -> R<()> {
    check_pos(a)?;
    check_pos(b)?;
    let tx = c.transaction()?;
    tx.execute("UPDATE live_voce SET pos = -pos WHERE pos IN (?1, ?2)", [a, b])?;
    tx.execute("UPDATE live_voce SET pos = CASE pos WHEN -?1 THEN ?2 ELSE ?1 END WHERE pos IN (-?1, -?2)", [a, b])?;
    tx.commit()
}

/// Libera un codice MIDI da ogni uso live (posizioni, successivo, precedente).
pub fn release_code(c: &Connection, codice: &str) -> R<()> {
    c.execute("UPDATE live_voce SET midi = NULL WHERE midi = ?1", [codice])?;
    for k in [KEY_SUCC, KEY_PREC] {
        if crate::index::db::get_setting(c, k).as_deref() == Some(codice) {
            crate::index::db::set_setting(c, k, "")?;
        }
    }
    Ok(())
}

/// Assegna (o toglie, con `None`) il codice MIDI di una posizione. Il codice lascia ogni altro
/// uso: le altre posizioni, successivo/precedente e le mappature MIDI normali.
pub fn set_midi(c: &mut Connection, pos: i64, codice: Option<&str>) -> R<()> {
    let tx = c.transaction()?;
    if let Some(code) = codice {
        release_code(&tx, code)?;
        crate::keymap::delete_in(&tx, "midi", code)?;
    }
    tx.execute("UPDATE live_voce SET midi = ?2 WHERE pos = ?1", params![pos, codice])?;
    tx.commit()
}

/// Note consecutive alle posizioni occupate, a partire da `codice` (una nota): con l'LPK25 basta
/// premere il primo tasto e il banco si dispone sulla tastiera.
pub fn set_sequence(c: &mut Connection, codice: &str) -> R<usize> {
    let Some(("nota", ch, n0)) = crate::midi::parse_code(codice) else {
        return Err(rusqlite::Error::InvalidParameterName(format!("serve una nota, non {codice}")));
    };
    let pos: Vec<i64> = c.prepare("SELECT pos FROM live_voce ORDER BY pos")?.query_map([], |r| r.get(0))?.collect::<R<_>>()?;
    let mut n = 0;
    for (i, p) in pos.iter().enumerate() {
        let num = n0 as usize + i;
        if num > 127 {
            break;
        }
        set_midi(c, *p, Some(&format!("nota:{ch}:{num}")))?;
        n += 1;
    }
    Ok(n)
}

pub fn config(c: &Connection) -> Config {
    let get = |k| crate::index::db::get_setting(c, k).filter(|s| !s.is_empty());
    Config {
        pc: get(KEY_PC).and_then(|s| s.parse().ok()).filter(|n| *n <= 16),
        modo: get(KEY_MODO).filter(|m| m == "append").unwrap_or_else(|| "replace".into()),
        succ: get(KEY_SUCC),
        prec: get(KEY_PREC),
    }
}

pub fn set_config(c: &mut Connection, cfg: &Config) -> R<()> {
    let tx = c.transaction()?;
    let set = |k, v: &str| crate::index::db::set_setting(&tx, k, v);
    set(KEY_PC, &cfg.pc.map(|n| n.to_string()).unwrap_or_default())?;
    set(KEY_MODO, if cfg.modo == "append" { "append" } else { "replace" })?;
    for (k, v) in [(KEY_SUCC, &cfg.succ), (KEY_PREC, &cfg.prec)] {
        if let Some(code) = v {
            tx.execute("UPDATE live_voce SET midi = NULL WHERE midi = ?1", [code])?;
            crate::keymap::delete_in(&tx, "midi", code)?;
        }
        set(k, v.as_deref().unwrap_or_default())?;
    }
    if cfg.succ.is_some() && cfg.succ == cfg.prec {
        set(KEY_PREC, "")?;
    }
    tx.commit()
}

/// Cosa chiede un colpo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Richiesta {
    Pos(i64),
    /// +1 successivo, -1 precedente.
    Passo(i64),
}

/// Il codice MIDI tocca il banco live? (nota di una posizione, successivo, precedente, Program Change)
pub fn resolve(c: &Connection, codice: &str) -> Option<Richiesta> {
    if let Some(p) = c.query_row("SELECT pos FROM live_voce WHERE midi = ?1", [codice], |r| r.get(0)).optional().ok().flatten() {
        return Some(Richiesta::Pos(p));
    }
    let cfg = config(c);
    if cfg.succ.as_deref() == Some(codice) {
        return Some(Richiesta::Passo(1));
    }
    if cfg.prec.as_deref() == Some(codice) {
        return Some(Richiesta::Passo(-1));
    }
    match (cfg.pc, crate::midi::parse_code(codice)) {
        (Some(want), Some(("pc", ch, n))) if (want == 0 || want == ch) && (n as i64) < POSIZIONI => Some(Richiesta::Pos(n as i64 + 1)),
        _ => None,
    }
}

// ------------------------------------------------------------------ esecutore

/// Finestra del doppio colpo: solo i colpi accettati la spostano.
#[derive(Debug, Default)]
pub struct Gate {
    last: Option<Instant>,
}

impl Gate {
    pub fn admit(&mut self, now: Instant) -> bool {
        if self.last.is_some_and(|l| now.saturating_duration_since(l) < DOPPIO_COLPO) {
            return false;
        }
        self.last = Some(now);
        true
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Evento {
    pub pos: i64,
    pub nome: String,
    pub ok: bool,
    pub errore: Option<String>,
    pub ms: f64,
    /// Millisecondi dall'epoca, alla fine del caricamento.
    pub quando: i64,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Stato {
    pub attivo: Option<i64>,
    pub in_corso: Option<i64>,
    pub in_attesa: Option<i64>,
    pub errore: Option<String>,
    pub caricamenti: u64,
    pub ignorati: u64,
    /// Motivo dell'ultimo colpo ignorato.
    pub ultimo_ignorato: Option<String>,
    /// Ultimi caricamenti, il più recente per primo (al massimo 20).
    pub registro: Vec<Evento>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Esito {
    Accettato(i64),
    Ignorato(&'static str),
}

struct Inner {
    gate: Gate,
    stato: Stato,
}

/// Carica la posizione: restituisce (nome, ms) o l'errore.
pub type Loader = dyn Fn(i64) -> Result<(String, f64), String> + Send + Sync;
pub type Notifier = dyn Fn(&Stato) + Send + Sync;

#[derive(Clone)]
pub struct Engine {
    inner: Arc<(Mutex<Inner>, Condvar)>,
    notify: Arc<Notifier>,
}

impl Engine {
    pub fn start(load: impl Fn(i64) -> Result<(String, f64), String> + Send + Sync + 'static, notify: impl Fn(&Stato) + Send + Sync + 'static) -> Self {
        let e = Engine {
            inner: Arc::new((Mutex::new(Inner { gate: Gate::default(), stato: Stato::default() }), Condvar::new())),
            notify: Arc::new(notify),
        };
        let (e2, load): (Engine, Box<Loader>) = (e.clone(), Box::new(load));
        std::thread::spawn(move || e2.worker(&*load));
        e
    }

    pub fn stato(&self) -> Stato {
        self.inner.0.lock().unwrap().stato.clone()
    }

    /// Un colpo: `voci` sono le posizioni occupate del banco, in ordine.
    pub fn request(&self, req: Richiesta, voci: &[i64], now: Instant) -> Esito {
        let esito = {
            let mut g = self.inner.0.lock().unwrap();
            let current = g.stato.in_attesa.or(g.stato.in_corso).or(g.stato.attivo);
            let pos = match req {
                Richiesta::Pos(p) => Some(p).filter(|p| voci.contains(p)),
                Richiesta::Passo(d) => step(voci, current, d),
            };
            let esito = match pos {
                None if matches!(req, Richiesta::Passo(_)) => Esito::Ignorato("fine del banco"),
                None => Esito::Ignorato("posizione vuota"),
                Some(_) if !g.gate.admit(now) => Esito::Ignorato("doppio colpo entro 300 ms"),
                Some(p) if Some(p) == current => Esito::Ignorato("già attivo"),
                Some(p) => Esito::Accettato(p),
            };
            match &esito {
                Esito::Accettato(p) => g.stato.in_attesa = Some(*p),
                Esito::Ignorato(m) => {
                    g.stato.ignorati += 1;
                    g.stato.ultimo_ignorato = Some((*m).into());
                }
            }
            (self.notify)(&g.stato);
            esito
        };
        if matches!(esito, Esito::Accettato(_)) {
            self.inner.1.notify_all();
        }
        esito
    }

    fn worker(&self, load: &Loader) {
        let (m, cv) = &*self.inner;
        loop {
            let pos = {
                let mut g = m.lock().unwrap();
                while g.stato.in_attesa.is_none() {
                    g = cv.wait(g).unwrap();
                }
                let p = g.stato.in_attesa.take().unwrap();
                g.stato.in_corso = Some(p);
                (self.notify)(&g.stato);
                p
            };
            let res = load(pos);
            let mut g = m.lock().unwrap();
            g.stato.in_corso = None;
            let quando = crate::now_ms();
            let ev = match res {
                Ok((nome, ms)) => {
                    g.stato.attivo = Some(pos);
                    g.stato.errore = None;
                    g.stato.caricamenti += 1;
                    Evento { pos, nome, ok: true, errore: None, ms, quando }
                }
                Err(e) => {
                    g.stato.errore = Some(e.clone());
                    Evento { pos, nome: String::new(), ok: false, errore: Some(e), ms: 0.0, quando }
                }
            };
            g.stato.registro.insert(0, ev);
            g.stato.registro.truncate(20);
            (self.notify)(&g.stato);
        }
    }
}

/// Posizione successiva o precedente tra quelle occupate; senza posizione attiva, la prima (o l'ultima).
fn step(voci: &[i64], current: Option<i64>, d: i64) -> Option<i64> {
    match current {
        None => if d > 0 { voci.first() } else { voci.last() }.copied(),
        Some(c) if d > 0 => voci.iter().copied().find(|p| *p > c),
        Some(c) => voci.iter().rev().copied().find(|p| *p < c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn db() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        c.pragma_update(None, "foreign_keys", true).unwrap();
        crate::index::db::migrate(&mut c).unwrap();
        for (id, nome) in [(1, "Pulito"), (2, "Spinto"), (3, "Solo")] {
            c.execute("INSERT INTO preset_tono (id, nome, strumento, note, preferito, creato_il) VALUES (?1, ?2, 'basso', '', 0, 0)", params![id, nome]).unwrap();
            c.execute("INSERT INTO variante (id, preset_id, nome, rfxchain_path, ordine) VALUES (?1, ?1, 'principale', 'x.RfxChain', 0)", [id]).unwrap();
        }
        c
    }

    #[test]
    fn banco_note_e_program_change() {
        let mut c = db();
        set(&c, 1, 1, None).unwrap();
        set(&c, 2, 2, Some(2)).unwrap();
        set(&c, 5, 3, None).unwrap();
        assert!(set(&c, 17, 1, None).is_err());
        assert_eq!(first_free(&c).unwrap(), Some(3));
        let l = list(&c).unwrap();
        assert_eq!(l.iter().map(|v| v.pos).collect::<Vec<_>>(), vec![1, 2, 5]);
        assert_eq!(l[1].variante.as_deref(), Some("principale"));

        // una mappatura MIDI normale sullo stesso codice lascia il posto alla posizione live
        crate::keymap::set_in(&c, "midi", &crate::keymap::Mapping { codice: "nota:1:60".into(), tipo: "preset".into(), ref_: "1".into(), nome: None, contesto: None }).unwrap();
        assert_eq!(set_sequence(&mut c, "nota:1:60").unwrap(), 3);
        assert!(crate::keymap::get_in(&c, "midi", "nota:1:60").unwrap().is_none());
        assert_eq!(resolve(&c, "nota:1:60"), Some(Richiesta::Pos(1)));
        assert_eq!(resolve(&c, "nota:1:62"), Some(Richiesta::Pos(5)));
        assert_eq!(resolve(&c, "nota:1:63"), None);
        // stessa nota su un'altra posizione: la prima la perde
        set_midi(&mut c, 2, Some("nota:1:60")).unwrap();
        assert_eq!(resolve(&c, "nota:1:60"), Some(Richiesta::Pos(2)));
        assert_eq!(list(&c).unwrap()[0].midi, None);

        assert_eq!(resolve(&c, "pc:1:4"), None, "Program Change spento di default");
        set_config(&mut c, &Config { pc: Some(0), modo: "replace".into(), succ: Some("cc:1:64".into()), prec: Some("cc:1:65".into()) }).unwrap();
        assert_eq!(resolve(&c, "pc:3:4"), Some(Richiesta::Pos(5)));
        assert_eq!(resolve(&c, "pc:1:16"), None, "solo 16 posizioni");
        assert_eq!(resolve(&c, "cc:1:64"), Some(Richiesta::Passo(1)));
        assert_eq!(resolve(&c, "cc:1:65"), Some(Richiesta::Passo(-1)));
        let cfg = Config { pc: Some(2), ..config(&c) };
        set_config(&mut c, &cfg).unwrap();
        assert_eq!(resolve(&c, "pc:1:4"), None);
        assert_eq!(resolve(&c, "pc:2:0"), Some(Richiesta::Pos(1)));

        swap(&mut c, 1, 5).unwrap();
        let l = list(&c).unwrap();
        assert_eq!((l[0].pos, l[0].preset_id), (1, 3));
        assert_eq!((l[2].pos, l[2].preset_id), (5, 1));

        // eliminare il preset lo toglie dal banco
        c.execute("DELETE FROM preset_tono WHERE id = 3", []).unwrap();
        assert_eq!(list(&c).unwrap().len(), 2);
    }

    #[test]
    fn doppio_colpo() {
        let t = Instant::now();
        let mut g = Gate::default();
        assert!(g.admit(t));
        assert!(!g.admit(t + Duration::from_millis(120)));
        assert!(!g.admit(t + Duration::from_millis(299)));
        assert!(g.admit(t + Duration::from_millis(300)));
        // i colpi ignorati non allungano la finestra
        assert!(!g.admit(t + Duration::from_millis(500)));
        assert!(g.admit(t + Duration::from_millis(601)));
    }

    #[test]
    fn passi() {
        let v = [1, 2, 5];
        assert_eq!(step(&v, None, 1), Some(1));
        assert_eq!(step(&v, None, -1), Some(5));
        assert_eq!(step(&v, Some(2), 1), Some(5));
        assert_eq!(step(&v, Some(5), 1), None);
        assert_eq!(step(&v, Some(1), -1), None);
    }

    /// Dieci cambi di fila, ciascuno con un doppio colpo a 80 ms: dieci caricamenti esatti.
    #[test]
    fn dieci_cambi_senza_doppi() {
        let (tx, rx) = mpsc::channel::<i64>();
        let loads = Arc::new(Mutex::new(Vec::new()));
        let l2 = loads.clone();
        let e = Engine::start(
            move |p| {
                l2.lock().unwrap().push(p);
                std::thread::sleep(Duration::from_millis(20));
                tx.send(p).unwrap();
                Ok((format!("p{p}"), 20.0))
            },
            |_| {},
        );
        let voci: Vec<i64> = (1..=10).collect();
        let t = Instant::now();
        for (i, p) in voci.iter().enumerate() {
            let at = t + Duration::from_millis(400 * i as u64);
            assert_eq!(e.request(Richiesta::Pos(*p), &voci, at), Esito::Accettato(*p));
            assert_eq!(e.request(Richiesta::Pos(*p), &voci, at + Duration::from_millis(80)), Esito::Ignorato("doppio colpo entro 300 ms"));
            rx.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        // la stessa posizione già attiva, oltre i 300 ms, non si ricarica
        assert_eq!(e.request(Richiesta::Pos(10), &voci, t + Duration::from_secs(10)), Esito::Ignorato("già attivo"));
        assert_eq!(e.request(Richiesta::Pos(11), &voci, t + Duration::from_secs(11)), Esito::Ignorato("posizione vuota"));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(*loads.lock().unwrap(), voci);
        let s = e.stato();
        assert_eq!((s.caricamenti, s.ignorati, s.attivo), (10, 12, Some(10)));
        assert_eq!(s.registro.len(), 10);
    }

    /// Cambi più rapidi del caricamento: si carica solo l'ultimo richiesto.
    #[test]
    fn cambi_rapidi_si_accorpano() {
        let (go_tx, go_rx) = mpsc::channel::<()>();
        let go_rx = Mutex::new(go_rx);
        let loads = Arc::new(Mutex::new(Vec::new()));
        let l2 = loads.clone();
        let e = Engine::start(
            move |p| {
                go_rx.lock().unwrap().recv().unwrap(); // il caricamento finisce quando lo dice il test
                l2.lock().unwrap().push(p);
                Ok((String::new(), 0.0))
            },
            |_| {},
        );
        let voci = [1, 2, 3, 4];
        let t = Instant::now();
        e.request(Richiesta::Pos(1), &voci, t);
        std::thread::sleep(Duration::from_millis(50)); // l'esecutore prende la 1
        e.request(Richiesta::Pos(2), &voci, t + Duration::from_millis(400));
        e.request(Richiesta::Pos(3), &voci, t + Duration::from_millis(800));
        assert_eq!(e.request(Richiesta::Passo(1), &voci, t + Duration::from_millis(1200)), Esito::Accettato(4), "il passo parte da quella in attesa");
        go_tx.send(()).unwrap();
        go_tx.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(*loads.lock().unwrap(), vec![1, 4]);
        assert_eq!(e.stato().attivo, Some(4));
    }
}
