//! Cattura delle copertine (descrizione §6.5, iterazione 6).
//!
//! Per ogni plugin, nel progetto dedicato `thak-library-capture.RPP`: `capture_add` (il ponte
//! carica l'FX e ne apre la finestra flottante, restituendo l'HWND), attesa configurabile,
//! PrintWindow, ritaglio sulla GUI del plugin (senza barra del titolo e senza la barra di REAPER
//! con preset/Param/UI), WebP, `capture_remove`. Lo stato è nel DB: il lotto si riprende da dove
//! si era fermato.
//!
//! R5 — cosa succede quando un plugin non collabora:
//! - dialogo modale (licenza, attivazione): REAPER resta fermo dentro `TrackFX_AddByName`, quindi
//!   il comando va in timeout e l'heartbeat si ferma. Le finestre nuove dei processi di REAPER
//!   ricevono `WM_CLOSE`; se il ponte riparte, il plugin si marca fallito e si continua;
//! - finestre non modali in più (avvisi, attivazione): si chiudono con `WM_CLOSE` prima di togliere
//!   l'FX; la cattura vale comunque;
//! - crash di REAPER: il plugin si marca fallito e il lotto si ferma. Riaprendo REAPER si riprende
//!   dal successivo;
//! - finestra vuota (tutta di un colore): si riprova una volta dopo un'altra attesa, poi fallito.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::reaper_running;

use crate::{bridge, queue::Queue};

/// PID dei processi `reaper.exe` aperti (per trovare le finestre di REAPER).
#[cfg(windows)]
pub fn reaper_main_pids() -> Vec<u32> {
    win::reaper_processes().into_iter().filter(|p| p.1).map(|p| p.0).collect()
}
use rusqlite::{Connection, params};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const CAPTURE_PROJECT: &str = "thak-library-capture.RPP";
pub const COVERS_DIR: &str = "copertine";
pub const KEY_WAIT_MS: &str = "cattura_attesa_ms";
pub const DEFAULT_WAIT_MS: u64 = 1500;
/// Timeout per plugin (descrizione §6.5).
const ADD_TIMEOUT: Duration = Duration::from_secs(10);
/// Riprovando i falliti si concede di più: alcuni plugin (Ozone, i 32 bit) al primo caricamento
/// superano i 10 s senza essere bloccati.
const RETRY_TIMEOUT: Duration = Duration::from_secs(30);
/// Larghezza massima dell'immagine salvata: le carte sono larghe ~190 px, il resto è margine.
const MAX_W: u32 = 800;
const WEBP_QUALITY: f32 = 82.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl Rect {
    fn w(&self) -> i32 {
        self.r - self.l
    }
    fn h(&self) -> i32 {
        self.b - self.t
    }
    fn area(&self) -> i64 {
        self.w().max(0) as i64 * self.h().max(0) as i64
    }
    fn intersect(&self, o: &Rect) -> Rect {
        Rect { l: self.l.max(o.l), t: self.t.max(o.t), r: self.r.min(o.r), b: self.b.min(o.b) }
    }
}

/// Finestra figlia (visibile) della finestra del plugin.
#[derive(Clone, Debug)]
pub struct Kid {
    pub hwnd: isize,
    pub parent: isize,
    pub class: String,
    pub rect: Rect,
}

fn largest_child<'a>(kids: &'a [Kid], parent: isize) -> Option<&'a Kid> {
    kids.iter().filter(|k| k.parent == parent && k.rect.area() > 0).max_by_key(|k| k.rect.area())
}

/// Rettangolo (coordinate dello schermo) da tenere: la GUI del plugin.
/// - finestra flottante di REAPER: client → contenitore `#32770` di REAPER → suo figlio più
///   grande, che è la GUI del plugin (sopra resta la barra preset/Param/UI di REAPER);
/// - finestra di un plugin a 32 bit (`REAPERb32host`, processo ponte): client → figlio più grande;
/// - senza figli: l'area client (cioè senza barra del titolo).
pub fn pick_crop(top: isize, client: Rect, kids: &[Kid]) -> Rect {
    let Some(l1) = largest_child(kids, top) else { return client };
    let mut pick = l1.rect;
    if l1.class == "#32770" {
        if let Some(l2) = largest_child(kids, l1.hwnd) {
            // la GUI è la parte più grande del contenitore; se fosse piccola non è lei
            if l2.rect.area() * 10 >= l1.rect.area() * 3 {
                pick = l2.rect;
            }
        }
    }
    let r = pick.intersect(&client);
    if r.area() < 32 * 32 { client } else { r }
}

/// Ritaglia un'immagine BGRA (origine della finestra in `win`) su `crop`, in RGBA.
pub fn crop_rgba(w: u32, h: u32, bgra: &[u8], win: Rect, crop: Rect) -> (u32, u32, Vec<u8>) {
    let x0 = (crop.l - win.l).clamp(0, w as i32) as u32;
    let y0 = (crop.t - win.t).clamp(0, h as i32) as u32;
    let x1 = (crop.r - win.l).clamp(x0 as i32, w as i32) as u32;
    let y1 = (crop.b - win.t).clamp(y0 as i32, h as i32) as u32;
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut out = Vec::with_capacity((cw * ch * 4) as usize);
    for y in y0..y1 {
        let row = &bgra[((y * w + x0) * 4) as usize..((y * w + x1) * 4) as usize];
        for p in row.chunks_exact(4) {
            out.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
    }
    (cw, ch, out)
}

/// Finestra vuota: quasi tutti i pixel dello stesso colore (a 4 bit per canale).
pub fn is_blank(rgba: &[u8]) -> bool {
    let mut hist = vec![0u32; 4096];
    let mut n = 0u32;
    for p in rgba.chunks_exact(4).step_by(3) {
        hist[((p[0] as usize >> 4) << 8) | ((p[1] as usize >> 4) << 4) | (p[2] as usize >> 4)] += 1;
        n += 1;
    }
    let top = hist.iter().max().copied().unwrap_or(0);
    n == 0 || top as f64 / n as f64 > 0.985
}

/// GUI generica di Windows (plugin di REAPER, JSFX senza grafica): molti pixel del grigio dei
/// controlli di sistema (240,240,240) o del bianco dei campi.
pub fn is_generic(rgba: &[u8]) -> bool {
    let (mut n, mut grey) = (0u32, 0u32);
    let near = |v: u8, t: u8| v.abs_diff(t) <= 6;
    for p in rgba.chunks_exact(4).step_by(3) {
        n += 1;
        if (near(p[0], 240) && near(p[1], 240) && near(p[2], 240)) || (p[0] > 250 && p[1] > 250 && p[2] > 250) {
            grey += 1;
        }
    }
    // 20%: ReaFir e ReaEQ hanno grandi grafici neri, ma il resto è il pannello di sistema
    n > 0 && grey as f64 / n as f64 > 0.20
}

/// Riduce a `MAX_W` di larghezza (se serve) e codifica in WebP.
pub fn encode_webp(w: u32, h: u32, rgba: Vec<u8>) -> Result<Vec<u8>, String> {
    let img = image::RgbaImage::from_raw(w, h, rgba).ok_or("immagine non valida")?;
    let img = if w > MAX_W {
        let nh = ((h as f64) * MAX_W as f64 / w as f64).round().max(1.0) as u32;
        image::imageops::resize(&img, MAX_W, nh, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let enc = webp::Encoder::from_rgba(img.as_raw(), img.width(), img.height());
    Ok(enc.encode(WEBP_QUALITY).to_vec())
}

// ---------------------------------------------------------------- DB

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Solo i plugin mai catturati (ripresa di un lotto interrotto).
    Nuovi,
    /// Solo quelli falliti.
    Falliti,
    /// Tutti, tranne le immagini scelte dall'utente.
    Tutti,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub id: i64,
    pub chiave: String,
    pub nome: String,
}

pub fn pending(c: &Connection, mode: Mode) -> rusqlite::Result<Vec<Item>> {
    let filter = match mode {
        Mode::Nuovi => "stato = 'ok' AND immagine_path IS NULL",
        Mode::Falliti => "stato = 'cattura_fallita'",
        Mode::Tutti => "stato IN ('ok','cattura_fallita') AND immagine_manuale = 0",
    };
    let mut st = c.prepare(&format!("SELECT id, chiave_reaper, nome FROM plugin WHERE {filter} ORDER BY id"))?;
    st.query_map([], |r| Ok(Item { id: r.get(0)?, chiave: r.get(1)?, nome: r.get(2)? }))?.collect()
}

#[derive(Debug, Default, Clone, serde::Serialize, PartialEq)]
pub struct Counts {
    pub totale: i64,
    pub con_immagine: i64,
    pub falliti: i64,
    pub da_fare: i64,
}

pub fn counts(c: &Connection) -> rusqlite::Result<Counts> {
    c.query_row(
        "SELECT COUNT(*),
                SUM(immagine_path IS NOT NULL),
                SUM(stato = 'cattura_fallita'),
                SUM(stato = 'ok' AND immagine_path IS NULL)
         FROM plugin WHERE stato != 'mancante'",
        [],
        |r| {
            Ok(Counts {
                totale: r.get(0)?,
                con_immagine: r.get::<_, Option<i64>>(1)?.unwrap_or(0),
                falliti: r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                da_fare: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
            })
        },
    )
}

fn old_image(c: &Connection, id: i64) -> Option<String> {
    c.query_row("SELECT immagine_path FROM plugin WHERE id = ?1", [id], |r| r.get(0)).ok().flatten()
}

fn remove_old(c: &Connection, id: i64, new: &str) {
    if let Some(old) = old_image(c, id) {
        if old != new {
            let _ = std::fs::remove_file(old);
        }
    }
}

pub fn mark_ok(c: &Connection, id: i64, path: &str, generica: bool) -> rusqlite::Result<()> {
    remove_old(c, id, path);
    c.execute(
        "UPDATE plugin SET immagine_path = ?2, immagine_manuale = 0, immagine_generica = ?3, cattura_motivo = NULL,
            stato = CASE WHEN stato = 'cattura_fallita' THEN 'ok' ELSE stato END WHERE id = ?1",
        params![id, path, generica],
    )?;
    Ok(())
}

pub fn mark_failed(c: &Connection, id: i64, motivo: &str) -> rusqlite::Result<()> {
    c.execute(
        "UPDATE plugin SET stato = CASE WHEN stato = 'mancante' THEN stato ELSE 'cattura_fallita' END,
            cattura_motivo = ?2, cattura_tentativi = cattura_tentativi + 1 WHERE id = ?1",
        params![id, motivo],
    )?;
    Ok(())
}

/// Immagine scelta dall'utente (già in WebP, convertita dal frontend): la cattura non la tocca più.
pub fn set_manual(c: &Connection, data_dir: &Path, id: i64, webp: &[u8]) -> Result<String, String> {
    if webp.len() < 12 || &webp[0..4] != b"RIFF" || &webp[8..12] != b"WEBP" {
        return Err("l'immagine non è un WebP".into());
    }
    let dir = data_dir.join(COVERS_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{id}-m{}.webp", stamp()));
    std::fs::write(&path, webp).map_err(|e| e.to_string())?;
    let p = path.to_string_lossy().to_string();
    remove_old(c, id, &p);
    c.execute("UPDATE plugin SET immagine_path = ?2, immagine_manuale = 1, immagine_generica = 0 WHERE id = ?1", params![id, p])
        .map_err(|e| e.to_string())?;
    Ok(p)
}

/// Toglie l'immagine (manuale o catturata): la carta torna alla lapide e la prossima cattura la rifà.
pub fn clear_image(c: &Connection, id: i64) -> rusqlite::Result<()> {
    if let Some(old) = old_image(c, id) {
        let _ = std::fs::remove_file(old);
    }
    c.execute("UPDATE plugin SET immagine_path = NULL, immagine_manuale = 0, immagine_generica = 0 WHERE id = ?1", [id])?;
    Ok(())
}

fn stamp() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// Progetto dedicato: un file minimo nella cartella dell'app, creato se manca.
pub fn ensure_project(data_dir: &Path) -> std::io::Result<PathBuf> {
    let p = data_dir.join(CAPTURE_PROJECT);
    if !p.exists() {
        std::fs::create_dir_all(data_dir)?;
        std::fs::write(&p, "<REAPER_PROJECT 0.1 \"7.0\" 0\n>\n")?;
    }
    Ok(p)
}

// ---------------------------------------------------------------- lotto

#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct Progress {
    pub attivo: bool,
    pub fatti: usize,
    pub totale: usize,
    pub riusciti: usize,
    pub falliti: usize,
    pub corrente: Option<String>,
    /// Ultimo fallimento: nome e motivo.
    pub ultimo_errore: Option<String>,
    /// Il lotto si è fermato per un motivo che richiede l'utente (progetto aperto, crash…).
    pub errore: Option<String>,
    pub interrotto: bool,
}

#[derive(Clone, Default)]
pub struct Capture {
    pub running: Arc<AtomicBool>,
    pub cancel: Arc<AtomicBool>,
    pub last: Arc<Mutex<Progress>>,
}

/// Esito della cattura di un plugin.
enum Outcome {
    /// File salvato; GUI generica.
    Ok(String, bool),
    Failed(String),
    /// Fallito, e il lotto non può continuare.
    Stop(String, String),
}

impl Capture {
    pub fn progress(&self) -> Progress {
        self.last.lock().unwrap().clone()
    }

    /// Esegue un lotto (bloccante: va chiamata in un thread). `emit` riceve l'avanzamento.
    pub fn run(
        &self,
        db: &Mutex<Connection>,
        q: &Queue,
        data_dir: &Path,
        mode: Mode,
        wait: Duration,
        emit: &dyn Fn(&Progress),
    ) -> Result<Progress, String> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Err("una cattura è già in corso".into());
        }
        self.cancel.store(false, Ordering::SeqCst);
        let res = self.run_inner(db, q, data_dir, mode, wait, emit);
        self.running.store(false, Ordering::SeqCst);
        let mut p = self.progress();
        p.attivo = false;
        if let Err(e) = &res {
            p.errore = Some(e.clone());
        }
        *self.last.lock().unwrap() = p.clone();
        emit(&p);
        res.map(|_| p)
    }

    fn run_inner(
        &self,
        db: &Mutex<Connection>,
        q: &Queue,
        data_dir: &Path,
        mode: Mode,
        wait: Duration,
        emit: &dyn Fn(&Progress),
    ) -> Result<(), String> {
        let project = ensure_project(data_dir).map_err(|e| format!("progetto di cattura non creato: {e}"))?;
        let path = project.to_string_lossy().to_string();
        let covers = data_dir.join(COVERS_DIR);
        std::fs::create_dir_all(&covers).map_err(|e| e.to_string())?;
        let items = pending(&db.lock().unwrap(), mode).map_err(|e| e.to_string())?;
        let mut p = Progress { attivo: true, totale: items.len(), ..Default::default() };
        *self.last.lock().unwrap() = p.clone();
        emit(&p);
        if items.is_empty() {
            return Ok(());
        }
        // verifica che non ci siano progetti dell'utente, poi apre quello dedicato
        let r = q.call("capture_open", json!({ "path": path }), Duration::from_secs(30))?;
        if r.resp["ok"] != true {
            return Err(r.resp["error"].as_str().unwrap_or("progetto di cattura non aperto").to_string());
        }
        for it in items {
            if self.cancel.load(Ordering::SeqCst) {
                p.interrotto = true;
                break;
            }
            p.corrente = Some(it.nome.clone());
            *self.last.lock().unwrap() = p.clone();
            emit(&p);
            let timeout = if mode == Mode::Falliti { RETRY_TIMEOUT } else { ADD_TIMEOUT };
            let out = capture_one(q, &path, &covers, &it, wait, timeout);
            let c = db.lock().unwrap();
            p.fatti += 1;
            match out {
                Outcome::Ok(file, generica) => {
                    mark_ok(&c, it.id, &file, generica).map_err(|e| e.to_string())?;
                    p.riusciti += 1;
                }
                Outcome::Failed(m) => {
                    mark_failed(&c, it.id, &m).map_err(|e| e.to_string())?;
                    p.falliti += 1;
                    p.ultimo_errore = Some(format!("{}: {m}", it.nome));
                }
                Outcome::Stop(m, why) => {
                    mark_failed(&c, it.id, &m).map_err(|e| e.to_string())?;
                    p.falliti += 1;
                    p.ultimo_errore = Some(format!("{}: {m}", it.nome));
                    p.corrente = None;
                    *self.last.lock().unwrap() = p.clone();
                    return Err(why);
                }
            }
            drop(c);
            *self.last.lock().unwrap() = p.clone();
            emit(&p);
        }
        p.corrente = None;
        *self.last.lock().unwrap() = p.clone();
        let _ = q.call("capture_close", json!({ "path": path }), Duration::from_secs(10));
        cleanup_orphans(&bridge::ipc_dir());
        Ok(())
    }
}

/// Risposte arrivate dopo un timeout restano in `out/`: si tolgono quelle vecchie di un minuto.
fn cleanup_orphans(ipc: &Path) {
    let Ok(rd) = std::fs::read_dir(ipc.join("out")) else { return };
    for e in rd.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if old.is_some_and(|d| d > Duration::from_secs(60)) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(not(windows))]
fn capture_one(_: &Queue, _: &str, _: &Path, _: &Item, _: Duration, _: Duration) -> Outcome {
    Outcome::Stop("non supportato".into(), "la cattura funziona solo su Windows".into())
}

#[cfg(windows)]
fn capture_one(q: &Queue, path: &str, covers: &Path, it: &Item, wait: Duration, timeout: Duration) -> Outcome {
    if !win::reaper_running() {
        return Outcome::Stop("REAPER chiuso".into(), "REAPER non è aperto: aprilo e riprendi la cattura".into());
    }
    let before = win::handles(&win::top_windows());
    let r = q.call("capture_add", json!({ "path": path, "fx": it.chiave }), timeout);
    let data = match r {
        Ok(r) if r.resp["ok"] == true => r.resp["data"].clone(),
        Ok(r) => return Outcome::Failed(r.resp["error"].as_str().unwrap_or("errore del ponte").to_string()),
        Err(_) => {
            let slow = format!("non si è caricato entro {} s (lento o bloccato)", timeout.as_secs());
            return recover(q, path, &before, &slow);
        }
    };
    // HWND dal ponte; i plugin a 32 bit hanno la finestra nel processo ponte (`REAPERb32host`)
    let mut hwnd = data["hwnd"].as_i64().map(|h| h as isize).filter(|&h| win::is_window(h));
    let t0 = Instant::now();
    while hwnd.is_none() && t0.elapsed() < Duration::from_secs(3) {
        hwnd = win::top_windows()
            .into_iter()
            .find(|t| !before.contains(&t.hwnd) && !t.main_process && t.class.starts_with("REAPERb"))
            .map(|t| t.hwnd);
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(wait);
    let result = match hwnd {
        None => Outcome::Failed("nessuna finestra del plugin".into()),
        Some(h) => {
            let mut shot = grab(h);
            if matches!(shot, Err(ref m) if m == BLANK) {
                std::thread::sleep(wait); // GUI lenta a disegnarsi: un secondo tentativo
                shot = grab(h);
            }
            match shot {
                Ok((webp, generica)) => {
                    let file = covers.join(format!("{}-{}.webp", it.id, stamp()));
                    match std::fs::write(&file, webp) {
                        Ok(()) => Outcome::Ok(file.to_string_lossy().to_string(), generica),
                        Err(e) => Outcome::Failed(format!("immagine non salvata: {e}")),
                    }
                }
                Err(m) => Outcome::Failed(m),
            }
        }
    };
    // finestre in più aperte dal plugin (avvisi, attivazione): si chiudono
    let extra: Vec<_> = win::top_windows()
        .into_iter()
        .filter(|t| !before.contains(&t.hwnd) && Some(t.hwnd) != hwnd)
        .collect();
    for t in &extra {
        win::close(t.hwnd);
    }
    match q.call("capture_remove", json!({ "path": path }), ADD_TIMEOUT) {
        Ok(r) if r.resp["ok"] == true => result,
        _ => match recover(q, path, &before, "pulizia dopo la cattura senza risposta") {
            // la cattura è riuscita ma REAPER si è fermato: l'immagine vale, il lotto no
            Outcome::Stop(_, why) => match result {
                Outcome::Ok(..) => Outcome::Stop("REAPER fermo dopo la cattura".into(), why),
                Outcome::Failed(m) | Outcome::Stop(m, _) => Outcome::Stop(m, why),
            },
            _ => result,
        },
    }
}

#[cfg(windows)]
const BLANK: &str = "finestra vuota";

#[cfg(windows)]
fn grab(h: isize) -> Result<(Vec<u8>, bool), String> {
    let (win_r, client, kids) = win::layout(h);
    let crop = pick_crop(h, client, &kids);
    let (w, hh, bgra) = win::print_window(h).ok_or("PrintWindow non riuscito")?;
    let (mut cw, mut ch, mut rgba) = crop_rgba(w, hh, &bgra, win_r, crop);
    if cw < 32 || ch < 32 {
        return Err(format!("finestra troppo piccola ({cw}×{ch})"));
    }
    if is_blank(&rgba) {
        // PrintWindow non vede alcune GUI (FabFilter): si copiano i pixel dallo schermo
        if let Some((sw, sh, sbgra)) = win::screen_grab(h, crop) {
            (cw, ch, rgba) = crop_rgba(sw, sh, &sbgra, crop, crop);
        }
        if is_blank(&rgba) {
            return Err(BLANK.into());
        }
    }
    let generica = is_generic(&rgba);
    Ok((encode_webp(cw, ch, rgba)?, generica))
}

/// Il ponte non ha risposto: crash, dialogo modale o REAPER bloccato.
#[cfg(windows)]
fn recover(q: &Queue, path: &str, before: &std::collections::HashSet<isize>, err: &str) -> Outcome {
    if !win::reaper_running() {
        return Outcome::Stop(
            "REAPER si è chiuso (crash) caricando il plugin".into(),
            "REAPER si è chiuso durante la cattura: riaprilo e riprendi, si riparte dal plugin successivo".into(),
        );
    }
    let mut titles = vec![];
    for t in win::top_windows().into_iter().filter(|t| !before.contains(&t.hwnd)) {
        titles.push(if t.title.is_empty() { t.class.clone() } else { t.title.clone() });
        win::close(t.hwnd);
    }
    let what = if titles.is_empty() { err.to_string() } else { format!("dialogo «{}» chiuso", titles.join("», «")) };
    // si aspetta che il ponte riparta (heartbeat), fino a 10 s
    let ipc = bridge::ipc_dir();
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        if !win::reaper_running() {
            return Outcome::Stop(
                format!("{what}; poi REAPER si è chiuso"),
                "REAPER si è chiuso durante la cattura: riaprilo e riprendi".into(),
            );
        }
        if bridge::status(&ipc).connected {
            let _ = q.call("capture_remove", json!({ "path": path }), ADD_TIMEOUT);
            return Outcome::Failed(what);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let left: Vec<String> =
        win::top_windows().into_iter().filter(|t| !before.contains(&t.hwnd)).map(|t| t.title).collect();
    Outcome::Stop(
        format!("{what}; REAPER non risponde"),
        format!(
            "REAPER non risponde{}: chiudi la finestra aperta in REAPER e riprendi la cattura",
            if left.is_empty() { String::new() } else { format!(" («{}»)", left.join("», «")) }
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kid(h: isize, p: isize, class: &str, l: i32, t: i32, w: i32, hh: i32) -> Kid {
        Kid { hwnd: h, parent: p, class: class.into(), rect: Rect { l, t, r: l + w, b: t + hh } }
    }

    /// Struttura reale di ReaEQ (misurata): finestra 525×414, contenitore `#32770` di REAPER
    /// a (8,31) e, dentro, la GUI a (8,58) sotto la barra preset/Param/UI.
    #[test]
    fn ritaglio_finestra_flottante_di_reaper() {
        let client = Rect { l: 32, t: 83, r: 541, b: 458 };
        let kids = vec![
            kid(2, 1, "#32770", 32, 83, 509, 375),
            kid(3, 2, "ComboBox", 34, 85, 286, 21),
            kid(4, 2, "Button", 324, 86, 18, 20),
            kid(5, 2, "#32770", 32, 110, 509, 348),
            kid(6, 5, "ReaEQWindow", 35, 134, 465, 135),
        ];
        assert_eq!(pick_crop(1, client, &kids), Rect { l: 32, t: 110, r: 541, b: 458 });
    }

    /// Plugin a 32 bit: finestra `REAPERb32host` con un solo figlio, la GUI.
    #[test]
    fn ritaglio_plugin_a_32_bit() {
        let client = Rect { l: 190, t: 213, r: 1040, b: 733 };
        let kids = vec![kid(2, 1, "Plugin10000000", 190, 213, 850, 520)];
        assert_eq!(pick_crop(1, client, &kids), client);
    }

    #[test]
    fn senza_figli_resta_il_client() {
        let client = Rect { l: 0, t: 30, r: 400, b: 300 };
        assert_eq!(pick_crop(1, client, &[]), client);
    }

    #[test]
    fn ritaglio_e_conversione_in_rgba() {
        // finestra 4×2 a (10,20): pixel BGRA con il valore della colonna nel blu
        let bgra: Vec<u8> = (0..8).flat_map(|i| [(i % 4) as u8, 0, 0, 255]).collect();
        let win = Rect { l: 10, t: 20, r: 14, b: 22 };
        let (w, h, rgba) = crop_rgba(4, 2, &bgra, win, Rect { l: 11, t: 21, r: 13, b: 22 });
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgba, vec![0, 0, 1, 255, 0, 0, 2, 255]);
    }

    #[test]
    fn finestra_vuota() {
        let grigio: Vec<u8> = (0..10000).flat_map(|_| [240, 240, 240, 255]).collect();
        assert!(is_blank(&grigio));
        let gui: Vec<u8> = (0..10000).flat_map(|i| [(i % 251) as u8, (i % 7 * 30) as u8, 20, 255]).collect();
        assert!(!is_blank(&gui));
    }

    #[test]
    fn gui_generica_di_windows() {
        // ReaComp: pannello grigio di sistema con qualche cursore
        let generica: Vec<u8> =
            (0..10000).flat_map(|i| if i % 5 == 0 { [60, 60, 60, 255] } else { [240, 240, 240, 255] }).collect();
        assert!(is_generic(&generica));
        // GUI scura con grafica propria
        let scura: Vec<u8> = (0..10000).flat_map(|i| [(20 + i % 30) as u8, 22, 30, 255]).collect();
        assert!(!is_generic(&scura));
    }

    #[test]
    fn webp_ridotto() {
        let rgba: Vec<u8> = (0..1600 * 900).flat_map(|i| [(i % 256) as u8, 40, 90, 255]).collect();
        let webp = encode_webp(1600, 900, rgba).unwrap();
        assert_eq!(&webp[0..4], b"RIFF");
        assert_eq!(&webp[8..12], b"WEBP");
    }

    fn db() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        crate::index::db::migrate(&mut c).unwrap();
        for (i, st) in ["ok", "ok", "cattura_fallita", "mancante"].iter().enumerate() {
            c.execute(
                "INSERT INTO plugin (chiave_reaper, nome, formato, stato, aggiunto_il, visto_il) VALUES (?1, ?1, 'VST3', ?2, 0, 0)",
                params![format!("VST3: P{i}"), st],
            )
            .unwrap();
        }
        c
    }

    #[test]
    fn coda_ripresa_dal_db() {
        let c = db();
        let ids = |m| pending(&c, m).unwrap().iter().map(|i| i.id).collect::<Vec<_>>();
        assert_eq!(ids(Mode::Nuovi), [1, 2]);
        assert_eq!(ids(Mode::Falliti), [3]);
        mark_ok(&c, 1, "x.webp", false).unwrap();
        assert_eq!(ids(Mode::Nuovi), [2], "il catturato non si rifà");
        mark_failed(&c, 2, "dialogo «Activate» chiuso").unwrap();
        assert_eq!(ids(Mode::Nuovi), Vec::<i64>::new());
        assert_eq!(ids(Mode::Falliti), [2, 3]);
        mark_ok(&c, 3, "y.webp", true).unwrap();
        let st: String = c.query_row("SELECT stato FROM plugin WHERE id = 3", [], |r| r.get(0)).unwrap();
        assert_eq!(st, "ok", "un nuovo tentativo riuscito toglie il fallimento");
        let (m, n): (String, i64) =
            c.query_row("SELECT cattura_motivo, cattura_tentativi FROM plugin WHERE id = 2", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((m.as_str(), n), ("dialogo «Activate» chiuso", 1));
        assert_eq!(counts(&c).unwrap(), Counts { totale: 3, con_immagine: 2, falliti: 1, da_fare: 0 });
    }

    #[test]
    fn immagine_manuale_non_si_sovrascrive() {
        let c = db();
        let dir = std::env::temp_dir().join(format!("thak-cap-{}", std::process::id()));
        let webp = encode_webp(40, 40, vec![128; 40 * 40 * 4]).unwrap();
        let p = set_manual(&c, &dir, 1, &webp).unwrap();
        assert!(std::path::Path::new(&p).exists());
        assert!(pending(&c, Mode::Tutti).unwrap().iter().all(|i| i.id != 1));
        assert!(set_manual(&c, &dir, 1, b"PNG...").is_err());
        clear_image(&c, 1).unwrap();
        assert!(!std::path::Path::new(&p).exists());
        assert!(pending(&c, Mode::Nuovi).unwrap().iter().any(|i| i.id == 1));
        let _ = std::fs::remove_dir_all(dir);
    }
}
