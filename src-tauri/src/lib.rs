pub mod bridge;
pub mod capture;
pub mod casella;
pub mod forms;
pub mod health;
pub mod hotspot;
pub mod midi;
pub mod remote;
pub mod setup;
pub mod show;
pub mod skin;
pub mod index;
mod keymap;
pub mod keys;
mod library;
pub mod live;
mod motore;
pub mod queue;
pub mod tone;
pub mod variants;
pub mod voce;

use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Emitter, Manager, State};

/// Stato condiviso dell'app.
struct AppState {
    db: Arc<Mutex<rusqlite::Connection>>,
    resource_dir: Mutex<Option<PathBuf>>,
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    queue: queue::Queue,
    hotkeys: keys::hotkeys::Hotkeys,
    /// Azioni di REAPER lette dal ponte, salvate su file per i conflitti con REAPER chiuso.
    actions: Mutex<Vec<keys::Action>>,
    data_dir: PathBuf,
    capture: capture::Capture,
    forms: FormsState,
    /// Un controllo di salute in corso (mensile o "Controlla ora").
    health_running: Arc<std::sync::atomic::AtomicBool>,
    /// Telecomando acceso (iterazione 10).
    remote: Mutex<Option<remote::Running>>,
    remote_error: Mutex<Option<String>>,
    midi: midi::Midi,
    /// Note MIDI con un caricamento in corso (anti doppio colpo).
    midi_busy: Mutex<std::collections::HashSet<String>>,
    /// Il prossimo messaggio MIDI va all'apprendimento invece che alle mappature.
    midi_learn: Arc<std::sync::atomic::AtomicBool>,
    /// Ultimo attacco accettato per codice MIDI (doppio colpo entro 300 ms, iterazione 11).
    midi_last: Mutex<std::collections::HashMap<String, std::time::Instant>>,
    /// Modalità live (P4, iterazione 11).
    live: live::Engine,
    /// Thak al posto della casella FX di REAPER.
    casella: casella::Casella,
    /// Console live: il motore dello show (processo a parte, `motore.rs`) e i marker del progetto.
    motore: show::link::Client,
    show_markers: Mutex<(i64, Vec<show::Marker>)>,
}

/// Stato delle forme: finestra da rimettere in primo piano e selezione dell'Anello.
#[derive(Default)]
struct FormsState {
    /// Finestra in primo piano prima di aprire Mini o Anello (di solito REAPER).
    prev_fg: Mutex<isize>,
    ring_open: std::sync::atomic::AtomicBool,
    ring_sel: Mutex<Option<usize>>,
    ring_cancel: std::sync::atomic::AtomicBool,
    ring_picked: std::sync::atomic::AtomicBool,
}

const KEY_RESOURCE_DIR: &str = "cartella_risorse_reaper";

/// Invia un comando al ponte di REAPER (attraverso la coda) e restituisce risposta e andata e ritorno.
#[tauri::command]
async fn bridge_send(state: State<'_, AppState>, cmd: String, args: Option<Value>) -> Result<bridge::Reply, String> {
    let q = state.queue.clone();
    tauri::async_runtime::spawn_blocking(move || {
        q.call(&cmd, args.unwrap_or(Value::Object(Default::default())), Duration::from_secs(10))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Clone, serde::Serialize)]
struct Loaded {
    track_guid: String,
    track_name: String,
    track_created: bool,
    fx_guid: String,
    fx_name: String,
    ms: f64,
    /// `track` o `take` (iterazione 9).
    target: String,
    /// Nome del take, se il caricamento è andato sull'item selezionato.
    take_name: Option<String>,
    /// Preset applicato (variante), come lo riporta REAPER.
    preset: Option<String>,
}

/// Destinazione del ponte: `selected` (traccia selezionata, o una nuova) o `take` (item selezionato).
fn bridge_target(target: Option<&str>) -> Result<&'static str, String> {
    match target {
        None | Some("") | Some("track") | Some("selected") => Ok("selected"),
        Some("take") => Ok("take"),
        Some(t) => Err(format!("destinazione sconosciuta: {t}")),
    }
}

/// Destinazione per il ponte: `track:<GUID>` (telecomando, iterazione 13) diventa
/// `target = "track"` con `track_guid`; le altre passano così come sono.
fn target_args(target: &str) -> (&str, Option<&str>) {
    match target.strip_prefix("track:") {
        Some(g) => ("track", Some(g)),
        None => (target, None),
    }
}

fn loaded_from(d: &Value, fx_name: String, ms: f64) -> Loaded {
    let s = |k: &str| d[k].as_str().unwrap_or_default().to_string();
    Loaded {
        track_guid: s("track_guid"),
        track_name: s("track_name"),
        track_created: d["track_created"].as_bool().unwrap_or(false),
        fx_guid: s("fx_guid"),
        fx_name,
        ms,
        target: if d["target"] == "take" { "take".into() } else { "track".into() },
        take_name: d["take_name"].as_str().map(String::from),
        preset: d["preset"].as_str().map(String::from),
    }
}

/// Carica un plugin in coda alla catena della destinazione (`selected` o `take`), con un preset da
/// applicare (variante). Senza traccia selezionata il ponte ne crea una; per gli strumenti la traccia
/// nuova prende il nome del plugin. In caso di errore restituisce il testo esatto del ponte.
/// Bloccante: fuori dal thread della UI.
fn do_load_with(
    db: &Mutex<rusqlite::Connection>,
    q: &queue::Queue,
    id: i64,
    variant: Option<&variants::Variant>,
    target: &str,
) -> Result<Loaded, String> {
    let info = library::load_info(&db.lock().unwrap(), id)
        .map_err(|e| e.to_string())?
        .ok_or("plugin non trovato nell'indice")?;
    if info.stato == "mancante" {
        return Err(format!("{} è mancante: il file non è più installato", info.nome));
    }
    let label = match variant {
        Some(v) => format!("{} ({})", info.nome, v.nome),
        None => info.nome.clone(),
    };
    let (target, track_guid) = target_args(target);
    let args = serde_json::json!({
        "fx": info.chiave,
        "target": target,
        "track_guid": track_guid,
        "label": label,
        "preset": variant.map(|v| v.preset.as_str()),
        "track_name": if info.strumento { Some(&info.nome) } else { None },
    });
    // istanziare un plugin pesante può richiedere secondi (iterazione 0, R2)
    let r = q.call("add_fx", args, Duration::from_secs(30))?;
    if r.resp["ok"] != true {
        return Err(r.resp["error"].as_str().unwrap_or("errore sconosciuto del ponte").to_string());
    }
    let d = &r.resp["data"];
    let fx_name = d["added"][0]["name"].as_str().unwrap_or_default().to_string();
    let l = loaded_from(d, fx_name, r.ms);
    library::record_load(&db.lock().unwrap(), "plugin", id, &l.track_guid, &l.fx_guid, now_ms()).map_err(|e| e.to_string())?;
    Ok(l)
}

/// Carica una variante: il suo plugin con il suo preset.
fn do_load_variant(db: &Mutex<rusqlite::Connection>, q: &queue::Queue, variant_id: i64, target: &str) -> Result<Loaded, String> {
    let v = variants::get(&db.lock().unwrap(), variant_id)
        .map_err(|e| e.to_string())?
        .ok_or("variante non trovata (eliminata?)")?;
    do_load_with(db, q, v.plugin_id, Some(&v), target)
}

#[tauri::command]
async fn load_plugin(state: State<'_, AppState>, id: i64, target: Option<String>) -> Result<Loaded, String> {
    let (db, q) = (state.db.clone(), state.queue.clone());
    let t = bridge_target(target.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || do_load_with(&db, &q, id, None, t)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn load_variant(state: State<'_, AppState>, id: i64, target: Option<String>) -> Result<Loaded, String> {
    let (db, q) = (state.db.clone(), state.queue.clone());
    let t = bridge_target(target.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || do_load_variant(&db, &q, id, t)).await.map_err(|e| e.to_string())?
}

/// Preset trovati per un plugin (per creare varianti).
#[tauri::command]
fn plugin_presets(state: State<AppState>, id: i64) -> Result<Vec<variants::Found>, String> {
    let dir = state.resource_dir.lock().unwrap().clone().ok_or("cartella risorse di REAPER non trovata")?;
    let (formato, file, nome, marca): (String, Option<String>, String, Option<String>) = db(&state, |c| {
        c.query_row("SELECT formato, percorso_file, nome, marca FROM plugin WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
    })?;
    let t = variants::Target { formato: &formato, file: file.as_deref().unwrap_or(""), nome: &nome, marca: marca.as_deref() };
    Ok(variants::discover(&dir, &variants::vstpreset_roots(), &t))
}

#[tauri::command]
fn variant_add(state: State<AppState>, plugin: i64, nome: String, preset: String, fonte: String) -> Result<i64, String> {
    variants::add(&state.db.lock().unwrap(), plugin, &nome, &preset, &fonte)
}

#[tauri::command]
fn variant_plugin_rename(state: State<AppState>, id: i64, nome: String) -> Result<(), String> {
    variants::rename(&state.db.lock().unwrap(), id, &nome)
}

#[tauri::command]
fn variant_plugin_delete(app: tauri::AppHandle, state: State<AppState>, id: i64) -> Result<(), String> {
    db(&state, |c| variants::delete(c, id))?;
    sync_hotkeys(&state);
    let _ = app.emit("index-updated", ());
    Ok(())
}

#[tauri::command]
fn variant_plugin_reorder(state: State<AppState>, ids: Vec<i64>) -> Result<(), String> {
    db(&state, |c| variants::reorder(c, &ids))
}

// ------------------------------------------------------------------ preset di tono (iterazione 5)

fn fxchains(state: &AppState) -> Result<PathBuf, String> {
    state
        .resource_dir
        .lock()
        .unwrap()
        .as_ref()
        .map(|d| d.join("FXChains"))
        .ok_or_else(|| "cartella risorse di REAPER non impostata".to_string())
}

/// Carica un preset (la sua prima variante) o una variante precisa, in coda o al posto della catena.
fn do_load_chain(
    db: &Mutex<rusqlite::Connection>,
    q: &queue::Queue,
    fxchains: &std::path::Path,
    preset: Option<i64>,
    variante: Option<i64>,
    mode: &str,
    target: &str,
) -> Result<Loaded, String> {
    let (preset_id, label, path) = tone::load_target(&db.lock().unwrap(), preset, variante)?;
    if !tone::abs_path(fxchains, &path).exists() {
        return Err(format!("{label}: il file FXChains/{path} non esiste più"));
    }
    let (target, track_guid) = target_args(target);
    let args = serde_json::json!({ "path": path, "mode": mode, "target": target, "track_guid": track_guid, "label": label, "track_name": label });
    let r = q.call("add_chain", args, Duration::from_secs(60))?;
    if r.resp["ok"] != true {
        return Err(r.resp["error"].as_str().unwrap_or("errore sconosciuto del ponte").to_string());
    }
    let d = &r.resp["data"];
    let l = loaded_from(d, format!("{} FX", d["added"].as_array().map(|a| a.len()).unwrap_or(0)), r.ms);
    library::record_load(&db.lock().unwrap(), "preset", preset_id, &l.track_guid, &l.fx_guid, now_ms()).map_err(|e| e.to_string())?;
    Ok(l)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_millis() as i64).unwrap_or(0)
}

/// Legge dal ponte la catena della traccia selezionata e la scrive in FXChains\Thak Library\.
/// Restituisce il percorso relativo e il numero di FX.
fn save_selected_chain(
    q: &queue::Queue,
    fxchains: &std::path::Path,
    nome: &str,
    variante: Option<&str>,
) -> Result<(String, usize), String> {
    let r = q.call("get_chain", serde_json::json!({}), Duration::from_secs(30))?;
    if r.resp["ok"] != true {
        return Err(r.resp["error"].as_str().unwrap_or("errore sconosciuto del ponte").to_string());
    }
    let text = r.resp["data"]["text"].as_str().unwrap_or_default();
    let n = tone::parse_chain(text).len();
    if n == 0 {
        return Err("la catena letta da REAPER non contiene effetti".into());
    }
    let path = tone::new_chain_path(fxchains, nome, variante);
    tone::write_chain(fxchains, &path, text)?;
    Ok((path, n))
}

fn check_strumento(s: &str) -> Result<(), String> {
    if tone::STRUMENTI.contains(&s) { Ok(()) } else { Err(format!("strumento sconosciuto: {s}")) }
}

/// "Salva tono": la catena della traccia selezionata diventa un preset con la sua prima variante.
#[tauri::command]
async fn tone_save(
    state: State<'_, AppState>,
    nome: String,
    strumento: String,
    note: String,
    tags: Vec<i64>,
    variante: String,
) -> Result<i64, String> {
    let nome = nome.trim().to_string();
    if nome.is_empty() {
        return Err("il nome del tono è vuoto".into());
    }
    check_strumento(&strumento)?;
    let dir = fxchains(&state)?;
    let variante = if variante.trim().is_empty() { "principale".to_string() } else { variante.trim().to_string() };
    let (q, d, n2) = (state.queue.clone(), dir.clone(), nome.clone());
    let (path, _) = tauri::async_runtime::spawn_blocking(move || save_selected_chain(&q, &d, &n2, None))
        .await
        .map_err(|e| e.to_string())??;
    let np = tone::NewPreset {
        nome: &nome,
        strumento: &strumento,
        note: &note,
        tag: &tags,
        variante: &variante,
        path: &path,
        copertina_plugin_id: None,
    };
    db(&state, |c| tone::create(c, &np, now_ms()))
}

/// Nuova variante del preset dalla catena della traccia selezionata.
#[tauri::command]
async fn tone_add_variant(state: State<'_, AppState>, preset: i64, nome: String) -> Result<i64, String> {
    let nome = nome.trim().to_string();
    if nome.is_empty() {
        return Err("il nome della variante è vuoto".into());
    }
    let dir = fxchains(&state)?;
    let pnome: String = db(&state, |c| c.query_row("SELECT nome FROM preset_tono WHERE id = ?1", [preset], |r| r.get(0)))?;
    let (q, d, v) = (state.queue.clone(), dir.clone(), nome.clone());
    let (path, _) = tauri::async_runtime::spawn_blocking(move || save_selected_chain(&q, &d, &pnome, Some(&v)))
        .await
        .map_err(|e| e.to_string())??;
    db(&state, |c| tone::variant_add(c, preset, &nome, &path))
}

#[tauri::command]
async fn tone_load(
    state: State<'_, AppState>,
    preset: Option<i64>,
    variante: Option<i64>,
    mode: String,
    target: Option<String>,
) -> Result<Loaded, String> {
    if mode != "append" && mode != "replace" {
        return Err(format!("modalità non supportata: {mode}"));
    }
    let t = bridge_target(target.as_deref())?;
    let dir = fxchains(&state)?;
    let (db, q) = (state.db.clone(), state.queue.clone());
    tauri::async_runtime::spawn_blocking(move || do_load_chain(&db, &q, &dir, preset, variante, &mode, t))
        .await
        .map_err(|e| e.to_string())?
}

/// Modalità dei toni (impostazioni): "replace" (predefinito) o "append".
#[tauri::command]
fn tone_mode_get(state: State<AppState>) -> String {
    tone::load_mode(&state.db.lock().unwrap()).to_string()
}

#[tauri::command]
fn tone_mode_set(state: State<AppState>, mode: String) -> Result<(), String> {
    if mode != "append" && mode != "replace" {
        return Err(format!("modalità non supportata: {mode}"));
    }
    db(&state, |c| tone::set_load_mode(c, &mode))
}

#[tauri::command]
fn tone_update(state: State<AppState>, id: i64, nome: String, strumento: String, note: String) -> Result<(), String> {
    check_strumento(&strumento)?;
    if nome.trim().is_empty() {
        return Err("il nome del tono è vuoto".into());
    }
    db(&state, |c| tone::update(c, id, nome.trim(), &strumento, &note))
}
#[tauri::command]
fn tone_set_tags(state: State<AppState>, id: i64, tags: Vec<i64>) -> Result<(), String> {
    db(&state, |c| tone::set_tags(c, id, &tags))
}
#[tauri::command]
fn tone_set_favorite(state: State<AppState>, id: i64, on: bool) -> Result<(), String> {
    db(&state, |c| tone::set_favorite(c, id, on))
}
#[tauri::command]
fn tone_set_cover(state: State<AppState>, id: i64, plugin: Option<i64>) -> Result<(), String> {
    db(&state, |c| tone::set_cover(c, id, plugin))
}

/// Elimina il preset; cancella solo i file scritti dall'app (in FXChains\Thak Library\), mai le
/// catene importate da altre cartelle.
#[tauri::command]
fn tone_delete(state: State<AppState>, id: i64) -> Result<(), String> {
    let dir = fxchains(&state)?;
    let paths = db(&state, |c| tone::delete(c, id))?;
    for p in paths.iter().filter(|p| tone::is_own(p)) {
        let _ = std::fs::remove_file(tone::abs_path(&dir, p));
    }
    sync_hotkeys(&state);
    Ok(())
}
#[tauri::command]
fn variant_rename(state: State<AppState>, id: i64, nome: String) -> Result<(), String> {
    if nome.trim().is_empty() {
        return Err("il nome della variante è vuoto".into());
    }
    db(&state, |c| tone::variant_rename(c, id, nome.trim()))
}
#[tauri::command]
fn variant_reorder(state: State<AppState>, preset: i64, ids: Vec<i64>) -> Result<(), String> {
    db(&state, |c| tone::variant_reorder(c, preset, &ids))
}
#[tauri::command]
fn variant_delete(state: State<AppState>, id: i64) -> Result<(), String> {
    let dir = fxchains(&state)?;
    let path = tone::variant_delete(&state.db.lock().unwrap(), id)?;
    if tone::is_own(&path) {
        let _ = std::fs::remove_file(tone::abs_path(&dir, &path));
    }
    sync_hotkeys(&state);
    Ok(())
}

/// Le `.RfxChain` della cartella FXChains non ancora usate da nessun preset.
#[tauri::command]
fn tone_import_scan(state: State<AppState>) -> Result<Vec<String>, String> {
    let dir = fxchains(&state)?;
    let known = db(&state, |c| tone::known_paths(c))?;
    Ok(tone::scan_fxchains(&dir).into_iter().filter(|p| !known.contains(&p.to_lowercase())).collect())
}

/// Importa le catene indicate: un preset per file (strumento "altro"); il file resta dov'è.
#[tauri::command]
fn tone_import(state: State<AppState>, paths: Vec<String>) -> Result<usize, String> {
    let dir = fxchains(&state)?;
    let known = db(&state, |c| tone::known_paths(c))?;
    let mut n = 0;
    for p in paths {
        if known.contains(&p.to_lowercase()) || p.contains("..") || !tone::abs_path(&dir, &p).is_file() {
            continue;
        }
        let nome = tone::name_from_path(&p);
        let np = tone::NewPreset {
            nome: &nome,
            strumento: "altro",
            note: "",
            tag: &[],
            variante: "principale",
            path: &p,
            copertina_plugin_id: None,
        };
        db(&state, |c| tone::create(c, &np, now_ms()))?;
        n += 1;
    }
    Ok(n)
}

// ------------------------------------------------------------------ tasti (iterazione 4)

/// Esito di un tasto mappato, inviato al frontend come evento `key-fired`.
#[derive(Clone, serde::Serialize)]
struct KeyFired {
    codice: String,
    /// `inapp` = premuto con Thak Library in primo piano, `globale` = con REAPER in primo piano.
    origine: &'static str,
    mapping: Option<keymap::Mapping>,
    ok: bool,
    error: Option<String>,
    loaded: Option<Loaded>,
    ms: f64,
    /// Solo per l'Anello: fasi dalla pressione del tasto (iterazione 7, accettazione).
    #[serde(skip_serializing_if = "Option::is_none")]
    anello: Option<RingTiming>,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
struct RingTiming {
    /// pressione → Anello visibile
    apertura_ms: f64,
    /// pressione → rilascio (o clic)
    tenuta_ms: f64,
    /// rilascio → plugin caricato (andata e ritorno con REAPER)
    caricamento_ms: f64,
}

/// Esegue la mappatura di una combinazione: carica il plugin o lancia l'azione di REAPER.
fn fire_key(app: &tauri::AppHandle, codice: &str, origine: &'static str) {
    fire_mapping(app, "tasto", codice, origine)
}

/// Esegue la mappatura di un tasto o di un messaggio MIDI. Un messaggio MIDI senza mappatura si
/// ignora in silenzio (si suonano anche note qualunque); un tasto senza mappatura è un errore.
fn fire_mapping(app: &tauri::AppHandle, sorgente: &str, codice: &str, origine: &'static str) {
    let state = app.state::<AppState>();
    let t0 = std::time::Instant::now();
    let mapping = keymap::get_in(&state.db.lock().unwrap(), sorgente, codice).ok().flatten();
    if mapping.is_none() && sorgente == "midi" {
        return;
    }
    // una nota ripremuta mentre il suo caricamento è ancora in corso si ignora: i preset con
    // plugin pesanti impiegano secondi e le pressioni ripetute si accoderebbero tutte
    let busy_key = format!("{sorgente}:{codice}");
    if sorgente == "midi" && !state.midi_busy.lock().unwrap().insert(busy_key.clone()) {
        return;
    }
    struct Unbusy<'a>(&'a Mutex<std::collections::HashSet<String>>, String);
    impl Drop for Unbusy<'_> {
        fn drop(&mut self) {
            self.0.lock().unwrap().remove(&self.1);
        }
    }
    let _unbusy = (sorgente == "midi").then(|| Unbusy(&state.midi_busy, busy_key));
    if let Some(m) = mapping.as_ref().filter(|m| m.tipo != "azione" && m.tipo != "forma") {
        let _ = app.emit("load-started", serde_json::json!({ "codice": codice, "origine": origine, "mapping": m }));
    }
    let mut loaded = None;
    let res = match &mapping {
        None => Err(format!("{codice}: nessuna mappatura")),
        Some(m) if m.tipo == "plugin" || m.tipo == "variante_plugin" => match (m.ref_.parse::<i64>(), bridge_target(m.contesto.as_deref())) {
            (Ok(id), Ok(t)) => if m.tipo == "plugin" {
                do_load_with(&state.db, &state.queue, id, None, t)
            } else {
                do_load_variant(&state.db, &state.queue, id, t)
            }
            .map(|l| loaded = Some(l)),
            (_, Err(e)) => Err(e),
            (Err(_), _) => Err(format!("mappatura di {codice} non valida: {}", m.ref_)),
        },
        Some(m) if m.tipo == "preset" || m.tipo == "variante" => match (m.ref_.parse::<i64>(), bridge_target(m.contesto.as_deref())) {
            (Ok(id), Ok(t)) => {
                let (p, v) = if m.tipo == "preset" { (Some(id), None) } else { (None, Some(id)) };
                fxchains(&state)
                    .and_then(|d| {
                        let modo = tone::load_mode(&state.db.lock().unwrap());
                        do_load_chain(&state.db, &state.queue, &d, p, v, modo, t)
                    })
                    .map(|l| loaded = Some(l))
            }
            (_, Err(e)) => Err(e),
            (Err(_), _) => Err(format!("mappatura di {codice} non valida: {}", m.ref_)),
        },
        Some(m) if m.tipo == "azione" => {
            let id = m.ref_.parse::<i64>().map(Value::from).unwrap_or_else(|_| Value::from(m.ref_.clone()));
            state
                .queue
                .call("run_action", serde_json::json!({ "command_id": id }), Duration::from_secs(10))
                .and_then(|r| {
                    if r.resp["ok"] == true {
                        Ok(())
                    } else {
                        Err(r.resp["error"].as_str().unwrap_or("errore del ponte").to_string())
                    }
                })
        }
        Some(m) if m.tipo == "forma" => match forms::Form::parse(&m.ref_) {
            Some(form) => match open_form(app, form, Some(codice)) {
                // l'Anello carica al rilascio: l'evento racconta il caricamento come per un tasto
                Ok(Some((voce, l, timing))) => {
                    emit_form_load(app, codice, origine, &voce.tipo, voce.id, l, t0, timing);
                    return;
                }
                Ok(None) => Ok(()),
                Err(e) => Err(e),
            },
            None => Err(format!("forma sconosciuta: {}", m.ref_)),
        },
        Some(m) => Err(format!("tipo di mappatura non ancora supportato: {}", m.tipo)),
    };
    let ev = KeyFired {
        codice: codice.into(),
        origine,
        mapping,
        ok: res.is_ok(),
        error: res.err(),
        loaded,
        ms: t0.elapsed().as_secs_f64() * 1000.0,
        anello: None,
    };
    let _ = app.emit("key-fired", ev);
}

fn sync_hotkeys(state: &AppState) {
    let codes: Vec<String> =
        keymap::list(&state.db.lock().unwrap()).unwrap_or_default().into_iter().map(|m| m.codice).collect();
    state.hotkeys.set(&codes);
}

#[tauri::command]
fn keymap_list(state: State<AppState>) -> Result<Vec<keymap::Mapping>, String> {
    db(&state, |c| keymap::list(c))
}

#[tauri::command]
fn keymap_set(state: State<AppState>, mapping: keymap::Mapping) -> Result<(), String> {
    let combo = keys::Combo::parse(&mapping.codice).ok_or(format!("combinazione non assegnabile: {}", mapping.codice))?;
    if !matches!(mapping.tipo.as_str(), "plugin" | "azione" | "preset" | "variante" | "forma" | "variante_plugin") {
        return Err(format!("tipo non supportato: {}", mapping.tipo));
    }
    if mapping.contesto.is_some() {
        bridge_target(mapping.contesto.as_deref())?;
    }
    if mapping.tipo == "forma" && forms::Form::parse(&mapping.ref_).is_none() {
        return Err(format!("forma sconosciuta: {}", mapping.ref_));
    }
    let m = keymap::Mapping { codice: combo.to_string(), ..mapping };
    db(&state, |c| keymap::set(c, &m))?;
    sync_hotkeys(&state);
    Ok(())
}

#[tauri::command]
fn keymap_delete(state: State<AppState>, codice: String) -> Result<(), String> {
    db(&state, |c| keymap::delete(c, &codice))?;
    sync_hotkeys(&state);
    Ok(())
}

/// Tasto premuto dentro Thak Library: stessa esecuzione delle scorciatoie globali.
#[tauri::command]
async fn keymap_trigger(app: tauri::AppHandle, codice: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || fire_key(&app, &codice, "inapp")).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn hotkeys_status(state: State<AppState>) -> keys::hotkeys::Status {
    state.hotkeys.status()
}

const ACTIONS_FILE: &str = "reaper-actions.json";

/// Azioni della sezione Main di REAPER. Con `refresh` le rilegge dal ponte (se collegato) e le
/// salva; altrimenti, o se REAPER non risponde, restituisce l'ultima copia salvata.
#[tauri::command]
async fn reaper_actions(state: State<'_, AppState>, refresh: bool) -> Result<Vec<keys::Action>, String> {
    if refresh {
        let q = state.queue.clone();
        let r = tauri::async_runtime::spawn_blocking(move || {
            q.call("list_actions", serde_json::json!({}), Duration::from_secs(20))
        })
        .await
        .map_err(|e| e.to_string())?;
        if let Ok(r) = r {
            if r.resp["ok"] == true {
                let list: Vec<keys::Action> =
                    serde_json::from_value(r.resp["data"]["actions"].clone()).map_err(|e| e.to_string())?;
                let _ = std::fs::write(state.data_dir.join(ACTIONS_FILE), serde_json::to_vec(&list).unwrap_or_default());
                *state.actions.lock().unwrap() = list;
            }
        }
    }
    Ok(state.actions.lock().unwrap().clone())
}

/// Scorciatoie di REAPER per combinazione (conflitti): azioni lette dal ponte più `reaper-kb.ini`.
#[tauri::command]
fn reaper_shortcuts(state: State<AppState>) -> std::collections::BTreeMap<String, Vec<keys::ActionRef>> {
    let kb = state
        .resource_dir
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|d| std::fs::read_to_string(d.join("reaper-kb.ini")).ok());
    keys::reaper_shortcuts(kb.as_deref(), &state.actions.lock().unwrap(), &keys::win::WinLayout::current())
}

#[tauri::command]
fn recent_loads(state: State<AppState>) -> Result<Vec<library::Recent>, String> {
    db(&state, |c| library::recent_loads(c, 9))
}

/// Stato del collegamento a REAPER (heartbeat).
/// Thak al posto della casella FX di REAPER: accesa o spenta (ricordato nel DB).
#[tauri::command]
fn casella_set(state: State<AppState>, on: bool) -> Result<bool, String> {
    index::db::set_setting(&state.db.lock().unwrap(), casella::KEY_ON, if on { "1" } else { "0" }).map_err(|e| e.to_string())?;
    state.casella.on.store(on, std::sync::atomic::Ordering::SeqCst);
    Ok(on)
}

#[tauri::command]
fn casella_status(state: State<AppState>) -> bool {
    state.casella.on.load(std::sync::atomic::Ordering::SeqCst)
}

/// Apri con REAPER: il ponte apre l'app all'avvio di REAPER (ricordato nel DB).
#[tauri::command]
fn open_with_reaper_set(state: State<AppState>, on: bool) -> Result<bool, String> {
    index::db::set_setting(&state.db.lock().unwrap(), setup::KEY_OPEN_WITH_REAPER, if on { "1" } else { "0" }).map_err(|e| e.to_string())?;
    setup::sync_app_path(&bridge::ipc_dir(), on).map_err(|e| e.to_string())?;
    Ok(on)
}

#[tauri::command]
fn open_with_reaper_status(state: State<AppState>) -> bool {
    index::db::get_setting(&state.db.lock().unwrap(), setup::KEY_OPEN_WITH_REAPER).as_deref() != Some("0")
}

/// Chiude la finestra della casella (Esc, dopo un caricamento) e torna a REAPER.
#[tauri::command]
fn casella_hide(app: tauri::AppHandle) {
    casella::hide(&app);
}

#[tauri::command]
fn bridge_status() -> bridge::Status {
    bridge::status(&bridge::ipc_dir())
}

#[derive(serde::Serialize)]
struct IndexInfo {
    resource_dir: Option<String>,
    valid: bool,
}

#[tauri::command]
fn index_info(state: State<AppState>) -> IndexInfo {
    let dir = state.resource_dir.lock().unwrap().clone();
    IndexInfo {
        valid: dir.as_deref().is_some_and(index::is_resource_dir),
        resource_dir: dir.map(|d| d.display().to_string()),
    }
}

#[tauri::command]
fn index_list(state: State<AppState>) -> Result<Vec<index::db::PluginRow>, String> {
    index::db::list(&state.db.lock().unwrap()).map_err(|e| e.to_string())
}

#[tauri::command]
fn index_rescan(state: State<AppState>) -> Result<index::RescanResult, String> {
    let dir = state.resource_dir.lock().unwrap().clone().ok_or("cartella risorse di REAPER non impostata")?;
    index::rescan(&mut state.db.lock().unwrap(), &dir)
}

fn db<T>(state: &State<AppState>, f: impl FnOnce(&mut rusqlite::Connection) -> rusqlite::Result<T>) -> Result<T, String> {
    f(&mut state.db.lock().unwrap()).map_err(|e| e.to_string())
}

#[tauri::command]
fn library_load(state: State<AppState>) -> Result<FullLibrary, String> {
    let lib = db(&state, |c| library::load(c))?;
    let preset = match fxchains(&state) {
        Ok(d) => db(&state, |c| tone::list(c, &d))?,
        Err(_) => vec![],
    };
    let varianti = db(&state, |c| variants::list(c))?;
    Ok(FullLibrary { lib, preset, varianti })
}

#[derive(serde::Serialize)]
struct FullLibrary {
    #[serde(flatten)]
    lib: library::Library,
    preset: Vec<tone::Preset>,
    /// Varianti dei plugin singoli (iterazione 9).
    varianti: Vec<variants::Variant>,
}
#[tauri::command]
fn plugin_set_favorite(state: State<AppState>, id: i64, on: bool) -> Result<(), String> {
    db(&state, |c| library::set_favorite(c, id, on))
}
#[tauri::command]
fn tag_create(state: State<AppState>, nome: String) -> Result<i64, String> {
    db(&state, |c| library::tag_create(c, &nome))
}
#[tauri::command]
fn tag_delete(state: State<AppState>, id: i64) -> Result<(), String> {
    db(&state, |c| library::tag_delete(c, id))
}
#[tauri::command]
fn tag_assign(state: State<AppState>, plugin: i64, tag: i64, on: bool) -> Result<(), String> {
    db(&state, |c| library::tag_assign(c, plugin, tag, on))
}
#[tauri::command]
fn deck_create(state: State<AppState>, nome: String) -> Result<i64, String> {
    db(&state, |c| library::deck_create(c, &nome))
}
#[tauri::command]
fn deck_rename(state: State<AppState>, id: i64, nome: String) -> Result<(), String> {
    db(&state, |c| library::deck_rename(c, id, &nome))
}
#[tauri::command]
fn deck_set_pinned(state: State<AppState>, id: i64, on: bool) -> Result<(), String> {
    db(&state, |c| library::deck_set_pinned(c, id, on))
}
#[tauri::command]
fn deck_delete(state: State<AppState>, id: i64) -> Result<(), String> {
    db(&state, |c| library::deck_delete(c, id))
}
#[tauri::command]
fn deck_reorder(state: State<AppState>, ids: Vec<i64>) -> Result<(), String> {
    db(&state, |c| library::deck_reorder(c, &ids))
}
#[tauri::command]
fn deck_add(state: State<AppState>, deck: i64, plugin: i64) -> Result<(), String> {
    db(&state, |c| library::deck_add(c, deck, plugin))
}
#[tauri::command]
fn deck_remove(state: State<AppState>, deck: i64, plugin: i64) -> Result<(), String> {
    db(&state, |c| library::deck_remove(c, deck, plugin))
}

/// Imposta a mano la cartella risorse (installazioni portable), poi riscansiona e riavvia il watcher.
#[tauri::command]
fn index_set_resource_dir(app: tauri::AppHandle, state: State<AppState>, path: String) -> Result<index::RescanResult, String> {
    let dir = PathBuf::from(path.trim());
    if !index::is_resource_dir(&dir) {
        return Err(format!("{} non è una cartella risorse di REAPER (manca reaper.ini)", dir.display()));
    }
    index::db::set_setting(&state.db.lock().unwrap(), KEY_RESOURCE_DIR, &dir.display().to_string())
        .map_err(|e| e.to_string())?;
    let res = index::rescan(&mut state.db.lock().unwrap(), &dir)?;
    start_watcher(&app, &state, &dir);
    *state.resource_dir.lock().unwrap() = Some(dir);
    Ok(res)
}

/// A ogni modifica dei file `.ini`: riscansione e evento `index-updated` per il frontend.
fn start_watcher(app: &tauri::AppHandle, state: &AppState, dir: &std::path::Path) {
    let (db, app2, d) = (state.db.clone(), app.clone(), dir.to_path_buf());
    let w = index::watch::start(dir, move || {
        let res = index::rescan(&mut db.lock().unwrap(), &d);
        let _ = app2.emit("index-updated", res.as_ref().map_err(|e| e.clone()).ok());
    });
    match w {
        Ok(w) => *state.watcher.lock().unwrap() = Some(w),
        Err(e) => eprintln!("watcher non avviato su {}: {e}", dir.display()),
    }
}

// ---------------------------------------------------------------- copertine (iterazione 6)

#[derive(serde::Serialize)]
struct CaptureInfo {
    counts: capture::Counts,
    attesa_ms: u64,
    progress: capture::Progress,
}

#[tauri::command]
fn capture_info(state: State<AppState>) -> Result<CaptureInfo, String> {
    let c = state.db.lock().unwrap();
    let attesa_ms = index::db::get_setting(&c, capture::KEY_WAIT_MS)
        .and_then(|v| v.parse().ok())
        .unwrap_or(capture::DEFAULT_WAIT_MS);
    Ok(CaptureInfo { counts: capture::counts(&c).map_err(|e| e.to_string())?, attesa_ms, progress: state.capture.progress() })
}

/// Avvia un lotto in un thread: l'avanzamento arriva con l'evento `capture-progress`, e alla fine
/// `library-changed` fa ricaricare la libreria al frontend.
#[tauri::command]
fn capture_start(app: tauri::AppHandle, state: State<AppState>, mode: capture::Mode, attesa_ms: u64) -> Result<(), String> {
    if state.capture.running.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("una cattura è già in corso".into());
    }
    let attesa_ms = attesa_ms.clamp(200, 20_000);
    index::db::set_setting(&state.db.lock().unwrap(), capture::KEY_WAIT_MS, &attesa_ms.to_string())
        .map_err(|e| e.to_string())?;
    let (cap, db, q, dir) = (state.capture.clone(), state.db.clone(), state.queue.clone(), state.data_dir.clone());
    std::thread::spawn(move || {
        let emit = |p: &capture::Progress| {
            let _ = app.emit("capture-progress", p);
        };
        let _ = cap.run(&db, &q, &dir, mode, Duration::from_millis(attesa_ms), &emit);
        let _ = app.emit("library-changed", ());
    });
    Ok(())
}

/// INTERROMPI: il lotto si ferma dopo il plugin in corso (togliere un FX a metà caricamento non è sicuro).
#[tauri::command]
fn capture_stop(state: State<AppState>) {
    state.capture.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Immagine scelta dall'utente, già convertita in WebP dal frontend.
#[tauri::command]
fn image_set(state: State<AppState>, plugin: i64, data: Vec<u8>) -> Result<String, String> {
    capture::set_manual(&state.db.lock().unwrap(), &state.data_dir, plugin, &data)
}

#[tauri::command]
fn image_clear(state: State<AppState>, plugin: i64) -> Result<(), String> {
    capture::clear_image(&state.db.lock().unwrap(), plugin).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- forme (iterazione 7)

/// Carica una voce di Anello o Mini: plugin (sulla traccia selezionata) o preset (prima variante, con la modalità dei toni).
fn load_voce(state: &AppState, tipo: &str, id: i64) -> Result<Loaded, String> {
    load_voce_on(state, tipo, id, None)
}

/// Come `load_voce`, su una traccia precisa (per GUID) invece della selezionata.
fn load_voce_on(state: &AppState, tipo: &str, id: i64, track: Option<&str>) -> Result<Loaded, String> {
    let target = track.map_or_else(|| "selected".to_string(), |g| format!("track:{g}"));
    match tipo {
        "plugin" => do_load_with(&state.db, &state.queue, id, None, &target),
        "preset" => fxchains(state).and_then(|d| {
            let modo = tone::load_mode(&state.db.lock().unwrap());
            do_load_chain(&state.db, &state.queue, &d, Some(id), None, modo, &target)
        }),
        _ => Err(format!("tipo sconosciuto: {tipo}")),
    }
}

/// Evento `key-fired` per un caricamento fatto da una forma, con una mappatura costruita sulla voce
/// caricata: la finestra piena mostra l'avviso e il lampo come per un tasto.
fn emit_form_load(
    app: &tauri::AppHandle,
    codice: &str,
    origine: &'static str,
    tipo: &str,
    id: i64,
    res: Result<Loaded, String>,
    t0: std::time::Instant,
    anello: Option<RingTiming>,
) {
    let ok = res.is_ok();
    let (loaded, error) = match res {
        Ok(l) => (Some(l), None),
        Err(e) => (None, Some(e)),
    };
    let _ = app.emit(
        "key-fired",
        KeyFired {
            codice: codice.into(),
            origine,
            mapping: Some(keymap::Mapping { codice: codice.into(), tipo: tipo.into(), ref_: id.to_string(), nome: None, contesto: None }),
            ok,
            error,
            loaded,
            ms: t0.elapsed().as_secs_f64() * 1000.0,
            anello,
        },
    );
}

fn form_hwnd(w: &tauri::WebviewWindow) -> isize {
    w.hwnd().map(|h| h.0 as isize).unwrap_or(0)
}

/// Area di lavoro (fisica) del monitor sotto il punto, e fattore di scala.
fn work_area_at(app: &tauri::AppHandle, x: i32, y: i32) -> Option<(i32, i32, i32, i32, f64)> {
    let m = app.monitor_from_point(x as f64, y as f64).ok().flatten().or_else(|| app.primary_monitor().ok().flatten())?;
    let wa = m.work_area();
    Some((wa.position.x, wa.position.y, wa.size.width as i32, wa.size.height as i32, m.scale_factor()))
}

/// Voce caricata da una forma: esito del caricamento e, per l'Anello, le fasi.
type FormLoad = (forms::Voce, Result<Loaded, String>, Option<RingTiming>);

/// Apre una forma. L'Anello blocca finché il tasto resta premuto e restituisce la voce caricata.
#[cfg(windows)]
fn open_form(app: &tauri::AppHandle, form: forms::Form, codice: Option<&str>) -> Result<Option<FormLoad>, String> {
    use forms::win;
    use std::sync::atomic::Ordering;
    let state = app.state::<AppState>();
    let w = app.get_webview_window(form.label()).ok_or("finestra della forma non trovata")?;
    let h = form_hwnd(&w);
    let (cx, cy) = win::cursor();
    let (ax, ay, aw, ah, scale) = work_area_at(app, cx, cy).ok_or("nessun monitor")?;
    let px = |v: f64| (v * scale).round() as i32;
    let clamp = |x: i32, y: i32, ww: i32, hh: i32| (x.clamp(ax, ax + aw - ww), y.clamp(ay, ay + ah - hh));
    match form {
        forms::Form::Sidecar => {
            if w.is_visible().unwrap_or(false) {
                win::hide(h);
                return Ok(None);
            }
            let ww = px(320.0);
            let _ = w.set_size(tauri::PhysicalSize::new(ww as u32, ah as u32));
            let _ = w.set_position(tauri::PhysicalPosition::new(ax + aw - ww, ay));
            win::show_no_activate(h); // REAPER resta la finestra attiva
            let _ = w.emit_to(form.label(), "form-open", ());
            Ok(None)
        }
        forms::Form::Mini => {
            let (ww, hh) = (px(560.0), px(430.0));
            let (x, y) = clamp(cx - ww / 2, cy + px(12.0), ww, hh);
            *state.forms.prev_fg.lock().unwrap() = win::foreground();
            let _ = w.set_size(tauri::PhysicalSize::new(ww as u32, hh as u32));
            let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
            let _ = w.emit_to(form.label(), "form-open", ());
            let _ = w.show();
            let _ = w.set_focus();
            Ok(None)
        }
        forms::Form::Finestra => {
            let front = w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) && win::foreground() == h;
            if front {
                // già davanti: si torna alla finestra di prima (di solito REAPER)
                let prev = *state.forms.prev_fg.lock().unwrap();
                if prev != 0 && prev != h {
                    win::restore(prev);
                } else {
                    let _ = w.minimize();
                }
            } else {
                *state.forms.prev_fg.lock().unwrap() = win::foreground();
                show_main(app);
            }
            Ok(None)
        }
        forms::Form::Anello => {
            if state.forms.ring_open.swap(true, Ordering::SeqCst) {
                // scorciatoia ripremuta con l'Anello aperto: carica la voce scelta (o chiude, se nessuna)
                state.forms.ring_picked.store(true, Ordering::SeqCst);
                return Ok(None);
            }
            let t0 = std::time::Instant::now();
            let res = run_ring(app, &state, &w, h, codice, (cx, cy), px(360.0), px(420.0), scale, &clamp);
            // chiuso prima di caricare: una nuova pressione durante un caricamento lento riapre l'Anello
            state.forms.ring_open.store(false, Ordering::SeqCst);
            let Some((voce, shown, released)) = res? else { return Ok(None) };
            let t1 = std::time::Instant::now();
            let l = load_voce(&state, &voce.tipo, voce.id);
            let timing = RingTiming {
                apertura_ms: shown.duration_since(t0).as_secs_f64() * 1000.0,
                tenuta_ms: released.duration_since(t0).as_secs_f64() * 1000.0,
                caricamento_ms: t1.elapsed().as_secs_f64() * 1000.0,
            };
            Ok(Some((voce, l, Some(timing))))
        }
    }
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn run_ring(
    app: &tauri::AppHandle,
    state: &AppState,
    w: &tauri::WebviewWindow,
    h: isize,
    codice: Option<&str>,
    (cx, cy): (i32, i32),
    ww: i32,
    hh: i32,
    scale: f64,
    clamp: &dyn Fn(i32, i32, i32, i32) -> (i32, i32),
) -> Result<Option<(forms::Voce, std::time::Instant, std::time::Instant)>, String> {
    use forms::win;
    use std::sync::atomic::Ordering;
    // Anello "normale" (richiesta dell'utente, iterazione 12): niente tasto da tenere premuto. Resta
    // aperto finché si sceglie (clic, Invio, 1–8, la scorciatoia ripremuta) o si chiude (Esc, clic fuori).
    let _ = codice;
    let items = forms::ring(&state.db.lock().unwrap()).map_err(|e| e.to_string())?;
    *state.forms.ring_sel.lock().unwrap() = None;
    state.forms.ring_cancel.store(false, Ordering::SeqCst);
    state.forms.ring_picked.store(false, Ordering::SeqCst);
    *state.forms.prev_fg.lock().unwrap() = win::foreground();
    // il centro del disco sta a 180 px logici dall'alto della finestra
    let (x, y) = clamp(cx - ww / 2, cy - (180.0 * scale) as i32, ww, hh);
    let (ox, oy) = (x + ww / 2, y + (180.0 * scale) as i32); // centro effettivo, se spostato dai bordi
    let _ = h;
    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    let _ = w.set_size(tauri::PhysicalSize::new(ww as u32, hh as u32));
    let _ = w.emit_to("anello", "ring-open", &items);
    let _ = w.show();
    let _ = w.set_focus(); // frecce ed Esc all'Anello, non a REAPER
    let shown = std::time::Instant::now();
    let t0 = shown;
    let mut last_cursor = (cx, cy);
    let mut emitted: Option<Option<usize>> = None;
    let dead = 30.0 * scale;
    loop {
        std::thread::sleep(Duration::from_millis(8));
        if state.forms.ring_cancel.load(Ordering::SeqCst) || t0.elapsed() > Duration::from_secs(60) {
            *state.forms.ring_sel.lock().unwrap() = None;
            break;
        }
        // scelta fatta: clic su un settore, Invio, un numero o la scorciatoia ripremuta
        if state.forms.ring_picked.swap(false, Ordering::SeqCst) {
            break;
        }
        let (mx, my) = win::cursor();
        if (mx - last_cursor.0).abs() + (my - last_cursor.1).abs() > 2 {
            last_cursor = (mx, my);
            *state.forms.ring_sel.lock().unwrap() = forms::sector((mx - ox) as f64, (my - oy) as f64, dead);
        }
        let sel = *state.forms.ring_sel.lock().unwrap();
        if emitted != Some(sel) {
            emitted = Some(sel);
            let _ = w.emit_to("anello", "ring-select", sel);
        }
    }
    let released = std::time::Instant::now();
    // nascosta con Tauri (come è stata mostrata), altrimenti il suo stato interno resta "visibile"
    // e la show() successiva non fa nulla
    let _ = w.hide();
    win::restore(*state.forms.prev_fg.lock().unwrap());
    let sel = *state.forms.ring_sel.lock().unwrap();
    let Some(voce) = sel.and_then(|i| items.get(i).cloned().flatten()) else { return Ok(None) };
    let _ = app.emit("ring-closed", ());
    Ok(Some((voce, shown, released)))
}

#[cfg(not(windows))]
fn open_form(_: &tauri::AppHandle, _: forms::Form, _: Option<&str>) -> Result<Option<FormLoad>, String> {
    Err("le forme funzionano solo su Windows".into())
}

/// Apre una forma da un pulsante dell'app (senza tasto: l'Anello si chiude con un clic o Esc).
#[tauri::command]
async fn form_open(app: tauri::AppHandle, form: String) -> Result<(), String> {
    let f = forms::Form::parse(&form).ok_or(format!("forma sconosciuta: {form}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        let t0 = std::time::Instant::now();
        match open_form(&app, f, None) {
            Ok(Some((v, l, timing))) => emit_form_load(&app, "", "inapp", &v.tipo, v.id, l, t0, timing),
            Ok(None) => {}
            Err(e) => return Err(e),
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Chiude una forma; per Mini e Anello il fuoco torna alla finestra di prima.
#[tauri::command]
fn form_hide(app: tauri::AppHandle, state: State<AppState>, form: String) -> Result<(), String> {
    let f = forms::Form::parse(&form).ok_or(format!("forma sconosciuta: {form}"))?;
    let w = app.get_webview_window(f.label()).ok_or("finestra della forma non trovata")?;
    #[cfg(windows)]
    {
        // la Sidecar si mostra senza attivarla (API di Windows), Mini e Anello con Tauri: si
        // nascondono allo stesso modo in cui si sono mostrate
        if f == forms::Form::Sidecar {
            forms::win::hide(form_hwnd(&w));
        } else {
            let _ = w.hide();
        }
        if f == forms::Form::Mini && w.is_focused().unwrap_or(true) {
            forms::win::restore(*state.forms.prev_fg.lock().unwrap());
        }
        if f == forms::Form::Anello {
            state.forms.ring_cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let _ = (&state, &w);
    Ok(())
}

/// Mini: chiude, rimette il fuoco su REAPER e carica la voce scelta.
#[tauri::command]
async fn form_mini_pick(app: tauri::AppHandle, tipo: String, id: i64) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.hide();
        #[cfg(windows)]
        forms::win::restore(*app.state::<AppState>().forms.prev_fg.lock().unwrap());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let res = load_voce(&state, &tipo, id);
        let out = res.as_ref().map(|_| ()).map_err(|e| e.clone());
        emit_form_load(&app, "", "inapp", &tipo, id, res, t0, None);
        out
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Anello: frecce (`next`, `prev`, `up`, `down`), `cancel` (Esc) o `pick` con un settore (clic).
#[tauri::command]
fn ring_input(app: tauri::AppHandle, state: State<AppState>, cmd: String, sector: Option<usize>) {
    use std::sync::atomic::Ordering;
    let mut sel = state.forms.ring_sel.lock().unwrap();
    let cur = sel.unwrap_or(0);
    *sel = match cmd.as_str() {
        "next" => Some(sel.map_or(0, |s| (s + 1) % forms::SLOTS)),
        "prev" => Some(sel.map_or(forms::SLOTS - 1, |s| (s + forms::SLOTS - 1) % forms::SLOTS)),
        "up" => Some(0),
        "down" => Some(4),
        "pick" => sector.filter(|s| *s < forms::SLOTS),
        "cancel" => {
            state.forms.ring_cancel.store(true, Ordering::SeqCst);
            None
        }
        _ => Some(cur),
    };
    if cmd == "pick" {
        state.forms.ring_picked.store(true, Ordering::SeqCst);
    }
    let _ = app.emit_to("anello", "ring-select", *sel);
}

#[tauri::command]
fn ring_list(state: State<AppState>) -> Result<Vec<Option<forms::Voce>>, String> {
    db(&state, |c| forms::ring(c))
}

#[tauri::command]
fn ring_set(state: State<AppState>, posizione: usize, tipo: String, id: i64) -> Result<(), String> {
    db(&state, |c| forms::ring_set(c, posizione, &tipo, id))
}

#[tauri::command]
fn ring_clear(state: State<AppState>, posizione: usize) -> Result<(), String> {
    db(&state, |c| forms::ring_clear(c, posizione))
}

#[tauri::command]
fn ring_reset(state: State<AppState>) -> Result<(), String> {
    db(&state, |c| forms::ring_reset(c))
}

/// Ultimi 9 caricamenti distinti (Mini), già risolti in voci con nome e immagine.
#[tauri::command]
fn form_recent(state: State<AppState>) -> Result<Vec<forms::Voce>, String> {
    db(&state, |c| forms::recent(c, 9))
}

// ---------------------------------------------------------------- salute della libreria (iterazione 8)

#[derive(serde::Serialize)]
struct HealthInfo {
    report: Option<health::Report>,
    cartelle: Vec<String>,
    ultimo: Option<i64>,
    in_corso: bool,
}

#[derive(Clone, serde::Serialize)]
struct HealthEvent {
    origine: &'static str,
    errore: Option<String>,
}

/// Esegue il controllo, se non ce n'è già uno in corso. Avvisa il frontend con `health-updated`
/// (e `index-updated`, perché la riscansione può aver marcato plugin non caricabili).
fn run_health(
    app: &tauri::AppHandle,
    db: &Mutex<rusqlite::Connection>,
    flag: &std::sync::atomic::AtomicBool,
    dir: &std::path::Path,
    origine: &'static str,
) -> Result<health::Report, String> {
    use std::sync::atomic::Ordering;
    if flag.swap(true, Ordering::SeqCst) {
        return Err("un controllo è già in corso".into());
    }
    let _ = app.emit("health-updated", HealthEvent { origine, errore: None });
    let res = health::check(db, dir, now_ms());
    flag.store(false, Ordering::SeqCst);
    let _ = app.emit("health-updated", HealthEvent { origine, errore: res.as_ref().err().cloned() });
    let _ = app.emit("index-updated", ());
    res
}

#[tauri::command]
fn health_get(state: State<AppState>) -> HealthInfo {
    let c = state.db.lock().unwrap();
    HealthInfo {
        report: health::saved(&c),
        cartelle: health::get_list(&c, health::KEY_FOLDERS),
        ultimo: index::db::get_setting(&c, health::KEY_LAST).and_then(|v| v.parse().ok()),
        in_corso: state.health_running.load(std::sync::atomic::Ordering::SeqCst),
    }
}

/// "Controlla ora": indice, file su disco e progetti. Fuori dal thread della UI.
#[tauri::command]
async fn health_check(app: tauri::AppHandle) -> Result<health::Report, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let dir = state.resource_dir.lock().unwrap().clone().ok_or("cartella risorse di REAPER non trovata")?;
        run_health(&app, &state.db, &state.health_running, &dir, "manuale")
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Cartelle in cui cercare i progetti. Si accettano solo cartelle esistenti.
#[tauri::command]
fn health_set_folders(state: State<AppState>, cartelle: Vec<String>) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for c in cartelle {
        let c = c.trim().trim_matches('"').to_string();
        if c.is_empty() || out.iter().any(|x| x.eq_ignore_ascii_case(&c)) {
            continue;
        }
        if !std::path::Path::new(&c).is_dir() {
            return Err(format!("{c} non è una cartella"));
        }
        out.push(c);
    }
    db(&state, |c| health::set_list(c, health::KEY_FOLDERS, &out))?;
    Ok(out)
}

/// Nasconde (o rimostra) una voce dei non caricabili: un percorso o `plugin:<id>`.
#[tauri::command]
fn health_ignore(app: tauri::AppHandle, state: State<AppState>, chiave: String, on: bool) -> Result<(), String> {
    let res = db(&state, |c| {
        let mut v = health::get_list(c, health::KEY_IGNORED);
        v.retain(|x| x != &chiave);
        if on {
            v.push(chiave.clone());
        }
        health::set_list(c, health::KEY_IGNORED, &v)?;
        // il rapporto salvato segue subito, senza rifare il controllo
        if let Some(mut r) = health::saved(c) {
            for u in &mut r.non_caricabili {
                let k = match (u.fonte.as_str(), u.plugin_id) {
                    ("cattura", Some(id)) => format!("plugin:{id}"),
                    _ => u.percorso.clone().unwrap_or_default(),
                };
                if k == chiave {
                    u.ignorato = on;
                }
            }
            index::db::set_setting(c, health::KEY_REPORT, &serde_json::to_string(&r).unwrap_or_default())?;
        }
        Ok(())
    });
    // il numero sul pulsante SALUTE segue
    let _ = app.emit("health-updated", HealthEvent { origine: "ignora", errore: None });
    res
}

/// "Controlla progetto": il testo di un `.RPP` trascinato nella finestra.
#[tauri::command]
fn project_check(state: State<AppState>, testo: String) -> Result<health::ProjectCheck, String> {
    db(&state, |c| health::check_project(c, &testo))
}

/// "Controlla progetto" per un `.RPP` della lista (dal percorso).
#[tauri::command]
fn project_check_path(state: State<AppState>, path: String) -> Result<health::ProjectCheck, String> {
    let testo = std::fs::read(&path).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| format!("{path}: {e}"))?;
    db(&state, |c| health::check_project(c, &testo))
}

/// Mostra un file in Esplora risorse (selezionato). L'app non cancella mai file di plugin.
#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        return Err(format!("{path} non esiste più"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", p.display()))
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Pagina «Sostieni» del sito: indirizzo fisso, aperto nel browser predefinito. Unico link
/// esterno dell'app, e solo quando lo chiede l'utente.
const SUPPORT_URL: &str = "https://thaklibrary.netlify.app/#sostieni";

#[tauri::command]
fn open_support() -> Result<(), String> {
    #[cfg(windows)]
    std::process::Command::new("explorer.exe")
        .arg(SUPPORT_URL)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------- telecomando e MIDI (iterazione 10)

/// Libreria per la pagina del telecomando: solo ciò che serve, senza percorsi del disco.
fn remote_library(st: &AppState) -> Result<Value, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let dir = fxchains(st).ok();
    let c = st.db.lock().unwrap();
    let lib = library::load(&c).map_err(e)?;
    let presets = match &dir {
        Some(d) => tone::list(&c, d).map_err(e)?,
        None => vec![],
    };
    let has_img: std::collections::HashMap<i64, bool> = lib.plugin.iter().map(|p| (p.id, p.immagine.is_some())).collect();
    let mut plugin: Vec<&library::Plugin> = lib.plugin.iter().filter(|p| p.stato != "mancante").collect();
    plugin.sort_by_key(|p| p.nome.to_lowercase());
    Ok(serde_json::json!({
        "plugin": plugin.iter().map(|p| serde_json::json!({
            "id": p.id, "nome": p.nome, "marca": p.marca, "formato": p.formato,
            "preferito": p.preferito, "immagine": p.immagine.is_some(), "categoria": p.categoria,
        })).collect::<Vec<_>>(),
        "deck": lib.deck.iter().map(|d| serde_json::json!({ "id": d.id, "nome": d.nome, "plugin": d.plugin })).collect::<Vec<_>>(),
        "preset": presets.iter().map(|t| {
            let cover = t.copertina_plugin_id.or_else(|| t.varianti.first().and_then(|v| v.fx.iter().find_map(|f| f.plugin_id)));
            serde_json::json!({
                "id": t.id, "nome": t.nome, "strumento": t.strumento, "preferito": t.preferito,
                "varianti": t.varianti.len(), "fx": t.varianti.first().map_or(0, |v| v.fx.len()),
                "copertina": cover, "copertina_img": cover.and_then(|c| has_img.get(&c).copied()).unwrap_or(false),
            })
        }).collect::<Vec<_>>(),
    }))
}

/// Comando al ponte per il telecomando: risposta `data` o il testo d'errore. Un ponte più vecchio
/// della 0.9.0 non conosce i comandi del controller: lo si dice con la soluzione.
fn remote_bridge(q: &queue::Queue, cmd: &str, args: Value) -> Result<Value, String> {
    let r = q.call(cmd, args, Duration::from_secs(5))?;
    if r.resp["ok"] == true {
        return Ok(r.resp["data"].clone());
    }
    let e = r.resp["error"].as_str().unwrap_or("errore sconosciuto del ponte");
    Err(if e.starts_with("comando sconosciuto") {
        "il ponte in REAPER è vecchio: nella finestra di Thak Library apri la procedura guidata (indicatore REAPER in basso a sinistra) e premi Aggiorna".to_string()
    } else {
        e.to_string()
    })
}

fn remote_api(app: &tauri::AppHandle) -> remote::Api {
    let (a1, a2, a3, a4, a5, a6) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    let q = app.state::<AppState>().queue.clone();
    let (q1, q2, q3, q4, q5) = (q.clone(), q.clone(), q.clone(), q.clone(), q);
    remote::Api {
        library: Box::new(move || remote_library(&a1.state::<AppState>())),
        status: Box::new(|| serde_json::json!({ "reaper": bridge::status(&bridge::ipc_dir()).connected })),
        image: Box::new(move |id| {
            let st = a2.state::<AppState>();
            let c = st.db.lock().unwrap();
            c.query_row("SELECT immagine_path FROM plugin WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0))
                .ok()
                .flatten()
                .map(PathBuf::from)
        }),
        load: Box::new(move |tipo, id, track| {
            let st = a3.state::<AppState>();
            let t0 = std::time::Instant::now();
            let res = load_voce_on(&st, tipo, id, track);
            // la finestra piena mostra lampo e avviso come per un tasto
            emit_form_load(&a3, "", "telecomando", tipo, id, res.clone(), t0, None);
            res.map(|l| serde_json::to_value(l).unwrap_or_default())
        }),
        project: Box::new(move |rev| remote_bridge(&q1, "get_project", serde_json::json!({ "rev": rev }))),
        select: Box::new(move |g| remote_bridge(&q2, "select_track", serde_json::json!({ "track_guid": g }))),
        fx: Box::new(move |t, f, a| remote_bridge(&q3, "fx_action", serde_json::json!({ "track_guid": t, "fx_guid": f, "action": a }))),
        chain: Box::new(move |t, close| remote_bridge(&q4, "show_chain", serde_json::json!({ "track_guid": t, "close": close }))),
        track: Box::new(move |t, a| remote_bridge(&q5, "track_action", serde_json::json!({ "track_guid": t, "action": a }))),
        live: Box::new(move || {
            let st = a5.state::<AppState>();
            let voci = db(&st, |c| live::list(c))?;
            Ok(serde_json::json!({ "voci": voci, "stato": st.live.stato() }))
        }),
        live_go: Box::new(move |pos, passo| {
            let st = a6.state::<AppState>();
            let voci = db(&st, |c| Ok(live_positions(c)))?;
            let req = match pos {
                Some(p) => live::Richiesta::Pos(p),
                None => live::Richiesta::Passo(passo),
            };
            let esito = st.live.request(req, &voci, std::time::Instant::now());
            let accettato = matches!(esito, live::Esito::Accettato(_));
            Ok(serde_json::json!({ "esito": live_esito(esito), "accettato": accettato }))
        }),
        // file vocali: risorse dell'installer; in sviluppo, i file nella cartella del progetto
        voice_file: Box::new(move |nome| {
            let rel = format!("resources/voce/{nome}");
            a4.path()
                .resolve(&rel, tauri::path::BaseDirectory::Resource)
                .ok()
                .filter(|p| p.is_file())
                .or_else(|| Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(&rel)).filter(|p| p.is_file()))
        }),
    }
}

fn remote_start(app: &tauri::AppHandle, st: &AppState, porta: Option<u16>) -> Result<(), String> {
    let port = porta
        .or_else(|| index::db::get_setting(&st.db.lock().unwrap(), remote::KEY_PORT).and_then(|v| v.parse().ok()))
        .unwrap_or(remote::DEFAULT_PORT);
    if let Some(r) = st.remote.lock().unwrap().take() {
        r.stop();
    }
    let run = remote::start(port, st.db.clone(), remote_api(app))?;
    *st.remote.lock().unwrap() = Some(run);
    *st.remote_error.lock().unwrap() = None;
    index::db::set_setting(&st.db.lock().unwrap(), remote::KEY_PORT, &port.to_string()).map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
struct RemoteInfo {
    attivo: bool,
    porta: u16,
    url: Option<String>,
    /// URL con il codice: il QR abbina senza scrivere niente.
    url_abbina: Option<String>,
    codice: Option<String>,
    qr: Option<String>,
    dispositivi: Vec<remote::Device>,
    errore: Option<String>,
    /// Hotspot del PC: rete senza router; con l'hotspot acceso il telefono usa `url_hotspot`.
    hotspot: hotspot::Stato,
    /// "Accendi l'hotspot all'avvio" (e riaccendilo se Windows lo spegne).
    hotspot_auto: bool,
    /// QR per entrare nella rete dell'hotspot (nome e password di Windows).
    qr_wifi: Option<String>,
    /// Indirizzo del telecomando sulla rete dell'hotspot, con il codice, e il suo QR.
    url_hotspot: Option<String>,
    qr_hotspot: Option<String>,
}

fn remote_info_of(st: &AppState) -> Result<RemoteInfo, String> {
    let devs = remote::devices(&st.db.lock().unwrap()).map_err(|e| e.to_string())?;
    let porta = index::db::get_setting(&st.db.lock().unwrap(), remote::KEY_PORT).and_then(|v| v.parse().ok()).unwrap_or(remote::DEFAULT_PORT);
    let guard = st.remote.lock().unwrap();
    let r = guard.as_ref();
    let url_abbina = r.map(|r| format!("{}#code={}", r.url, r.code()));
    let hs = hotspot::stato();
    let qr_wifi = match (&hs.ssid, &hs.password) {
        (Some(n), Some(p)) if hs.attivo => Some(remote::qr_svg(&hotspot::qr_wifi(n, p))),
        _ => None,
    };
    let url_hotspot = r.filter(|_| hs.attivo).map(|r| format!("https://{}:{}/#code={}", hotspot::IP, r.https_port, r.code()));
    Ok(RemoteInfo {
        attivo: r.is_some(),
        porta: r.map_or(porta, |r| r.port),
        url: r.map(|r| r.url.clone()),
        qr: url_abbina.as_deref().map(remote::qr_svg),
        url_abbina,
        codice: r.map(|r| r.code()),
        dispositivi: devs,
        errore: st.remote_error.lock().unwrap().clone(),
        qr_hotspot: url_hotspot.as_deref().map(remote::qr_svg),
        url_hotspot,
        qr_wifi,
        hotspot: hs,
        hotspot_auto: index::db::get_setting(&st.db.lock().unwrap(), hotspot::KEY_AUTO).as_deref() == Some("1"),
    })
}

/// Accende o spegne l'hotspot mobile di Windows (qualche secondo: fuori dal thread principale).
#[tauri::command]
async fn hotspot_set(on: bool) -> Result<hotspot::Stato, String> {
    hotspot::spento_a_mano(!on);
    tauri::async_runtime::spawn_blocking(move || if on { hotspot::accendi() } else { hotspot::spegni() }).await.map_err(|e| e.to_string())?
}

/// "Accendi l'hotspot all'avvio": resta nelle impostazioni; attivata, lo accende subito.
#[tauri::command]
async fn hotspot_auto_set(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    index::db::set_setting(&state.db.lock().unwrap(), hotspot::KEY_AUTO, if on { "1" } else { "0" }).map_err(|e| e.to_string())?;
    if on {
        hotspot::spento_a_mano(false);
        tauri::async_runtime::spawn_blocking(hotspot::accendi).await.map_err(|e| e.to_string())??;
    }
    Ok(())
}

#[tauri::command]
fn remote_info(state: State<AppState>) -> Result<RemoteInfo, String> {
    remote_info_of(&state)
}

/// Accende o spegne il telecomando; la scelta resta per i prossimi avvii.
#[tauri::command]
fn remote_set(app: tauri::AppHandle, state: State<AppState>, on: bool, porta: Option<u16>) -> Result<RemoteInfo, String> {
    if on {
        if let Err(e) = remote_start(&app, &state, porta) {
            *state.remote_error.lock().unwrap() = Some(e.clone());
            return Err(e);
        }
    } else if let Some(r) = state.remote.lock().unwrap().take() {
        r.stop();
    }
    index::db::set_setting(&state.db.lock().unwrap(), remote::KEY_ON, if on { "1" } else { "0" }).map_err(|e| e.to_string())?;
    remote_info_of(&state)
}

#[tauri::command]
fn remote_revoke(state: State<AppState>, id: i64) -> Result<(), String> {
    db(&state, |c| remote::revoke(c, id))
}

#[derive(serde::Serialize)]
struct MidiInfo {
    porte: Vec<midi::PortStatus>,
    mappature: Vec<keymap::Mapping>,
    impara: bool,
}

#[tauri::command]
fn midi_info(state: State<AppState>) -> Result<MidiInfo, String> {
    Ok(MidiInfo {
        porte: state.midi.status(),
        mappature: db(&state, |c| keymap::list_in(c, "midi"))?,
        impara: state.midi_learn.load(std::sync::atomic::Ordering::SeqCst),
    })
}

/// Apprendimento: il prossimo attacco MIDI arriva come evento `midi-learned`.
#[tauri::command]
fn midi_learn(state: State<AppState>, on: bool) {
    state.midi_learn.store(on, std::sync::atomic::Ordering::SeqCst);
}

#[tauri::command]
fn midi_retry(state: State<AppState>) {
    state.midi.retry();
}

#[tauri::command]
fn midi_map_set(state: State<AppState>, mapping: keymap::Mapping) -> Result<(), String> {
    if midi::parse_code(&mapping.codice).is_none() {
        return Err(format!("codice MIDI non valido: {}", mapping.codice));
    }
    if !matches!(mapping.tipo.as_str(), "plugin" | "variante_plugin" | "preset" | "variante" | "azione") {
        return Err(format!("tipo non supportato per il MIDI: {}", mapping.tipo));
    }
    if mapping.contesto.is_some() {
        bridge_target(mapping.contesto.as_deref())?;
    }
    db(&state, |c| {
        live::release_code(c, &mapping.codice)?;
        keymap::set_in(c, "midi", &mapping)
    })
}

#[tauri::command]
fn midi_map_delete(state: State<AppState>, codice: String) -> Result<(), String> {
    db(&state, |c| keymap::delete_in(c, "midi", &codice))
}

/// Un attacco MIDI: all'apprendimento, al banco live o alle mappature normali, in quest'ordine.
fn midi_in(h: &tauri::AppHandle, porta: String, codice: String) {
    let ev = serde_json::json!({ "porta": porta, "codice": codice });
    let _ = h.emit("midi-in", &ev);
    // durante l'avvio lo stato può non essere ancora registrato
    let Some(st) = h.try_state::<AppState>() else { return };
    if st.midi_learn.swap(false, std::sync::atomic::Ordering::SeqCst) {
        let _ = h.emit("midi-learned", &ev);
        return;
    }
    let live_req = {
        let c = st.db.lock().unwrap();
        live::resolve(&c, &codice).map(|r| (r, live_positions(&c)))
    };
    if let Some((r, voci)) = live_req {
        let esito = st.live.request(r, &voci, std::time::Instant::now());
        let _ = h.emit("live-hit", serde_json::json!({ "codice": codice, "esito": format!("{esito:?}") }));
        return;
    }
    // doppio colpo anche sulle mappature normali: lo stesso codice entro 300 ms si ignora
    {
        let now = std::time::Instant::now();
        let mut last = st.midi_last.lock().unwrap();
        if last.get(&codice).is_some_and(|t| now.saturating_duration_since(*t) < live::DOPPIO_COLPO) {
            return;
        }
        last.insert(codice.clone(), now);
    }
    let h2 = h.clone();
    std::thread::spawn(move || fire_mapping(&h2, "midi", &codice, "midi"));
}

fn live_positions(c: &rusqlite::Connection) -> Vec<i64> {
    live::list(c).unwrap_or_default().iter().map(|v| v.pos).collect()
}

/// Carica la posizione del banco sulla traccia selezionata, con la modalità scelta (default: sostituisce).
fn live_load(h: &tauri::AppHandle, pos: i64) -> Result<(String, f64), String> {
    let st = h.try_state::<AppState>().ok_or("app non pronta")?;
    let (voce, cfg) = {
        let c = st.db.lock().unwrap();
        (live::list(&c).map_err(|e| e.to_string())?.into_iter().find(|v| v.pos == pos), live::config(&c))
    };
    let v = voce.ok_or(format!("posizione {pos} vuota"))?;
    let dir = fxchains(&st)?;
    let (p, var) = match v.variante_id {
        Some(id) => (None, Some(id)),
        None => (Some(v.preset_id), None),
    };
    let l = do_load_chain(&st.db, &st.queue, &dir, p, var, &cfg.modo, "selected")?;
    let nome = match &v.variante {
        Some(vn) => format!("{} ({vn})", v.nome),
        None => v.nome.clone(),
    };
    Ok((format!("{nome} → {}", l.track_name), l.ms))
}

/// Solo in sviluppo: un attacco MIDI finto, sullo stesso percorso di quelli veri (prove senza controller).
#[tauri::command]
fn midi_simulate(app: tauri::AppHandle, codice: String) -> Result<(), String> {
    if !cfg!(debug_assertions) {
        return Err("disponibile solo in sviluppo".into());
    }
    midi::parse_code(&codice).ok_or(format!("codice MIDI non valido: {codice}"))?;
    midi_in(&app, "simulato".into(), codice);
    Ok(())
}

#[derive(serde::Serialize)]
struct LiveInfo {
    voci: Vec<live::Voce>,
    config: live::Config,
    stato: live::Stato,
}

fn live_changed(app: &tauri::AppHandle) {
    let _ = app.emit("live-bank", ());
}

#[tauri::command]
fn live_info(state: State<AppState>) -> Result<LiveInfo, String> {
    let (voci, config) = db(&state, |c| Ok((live::list(c)?, live::config(c))))?;
    Ok(LiveInfo { voci, config, stato: state.live.stato() })
}

fn check_live_pos(pos: i64) -> Result<(), String> {
    if (1..=live::POSIZIONI).contains(&pos) { Ok(()) } else { Err(format!("posizione fuori dal banco (1–16): {pos}")) }
}

#[tauri::command]
fn live_set(app: tauri::AppHandle, state: State<AppState>, pos: i64, preset: i64, variante: Option<i64>) -> Result<(), String> {
    check_live_pos(pos)?;
    db(&state, |c| live::set(c, pos, preset, variante))?;
    live_changed(&app);
    Ok(())
}

/// Aggiunge il preset nella prima posizione libera; restituisce la posizione.
#[tauri::command]
fn live_add(app: tauri::AppHandle, state: State<AppState>, preset: i64, variante: Option<i64>) -> Result<i64, String> {
    let pos = db(&state, |c| live::first_free(c))?.ok_or("il banco live è pieno (16 posizioni)")?;
    db(&state, |c| live::set(c, pos, preset, variante))?;
    live_changed(&app);
    Ok(pos)
}

#[tauri::command]
fn live_clear(app: tauri::AppHandle, state: State<AppState>, pos: i64) -> Result<(), String> {
    db(&state, |c| live::clear(c, pos))?;
    live_changed(&app);
    Ok(())
}

#[tauri::command]
fn live_swap(app: tauri::AppHandle, state: State<AppState>, a: i64, b: i64) -> Result<(), String> {
    check_live_pos(a)?;
    check_live_pos(b)?;
    db(&state, |c| live::swap(c, a, b))?;
    live_changed(&app);
    Ok(())
}

#[tauri::command]
fn live_set_midi(app: tauri::AppHandle, state: State<AppState>, pos: i64, codice: Option<String>) -> Result<(), String> {
    if let Some(c) = &codice {
        midi::parse_code(c).ok_or(format!("codice MIDI non valido: {c}"))?;
    }
    db(&state, |c| live::set_midi(c, pos, codice.as_deref()))?;
    live_changed(&app);
    Ok(())
}

/// Note consecutive alle posizioni occupate, dalla nota data in su.
#[tauri::command]
fn live_sequence(app: tauri::AppHandle, state: State<AppState>, codice: String) -> Result<usize, String> {
    match midi::parse_code(&codice) {
        Some(("nota", _, _)) => {}
        _ => return Err(format!("per le note in sequenza serve una nota, non {codice}")),
    }
    let n = db(&state, |c| live::set_sequence(c, &codice))?;
    live_changed(&app);
    Ok(n)
}

#[tauri::command]
fn live_config_set(app: tauri::AppHandle, state: State<AppState>, config: live::Config) -> Result<(), String> {
    for c in [&config.succ, &config.prec].into_iter().flatten() {
        midi::parse_code(c).ok_or(format!("codice MIDI non valido: {c}"))?;
    }
    if config.pc.is_some_and(|n| n > 16) {
        return Err("canale del Program Change fuori dall'intervallo".into());
    }
    db(&state, |c| live::set_config(c, &config))?;
    live_changed(&app);
    Ok(())
}

fn live_esito(e: live::Esito) -> String {
    match e {
        live::Esito::Accettato(p) => format!("posizione {p}"),
        live::Esito::Ignorato(m) => format!("ignorato: {m}"),
    }
}

/// Richiamo dallo schermo live (clic o tasto): stesse regole del MIDI.
#[tauri::command]
fn live_select(state: State<AppState>, pos: i64) -> Result<String, String> {
    let voci = db(&state, |c| Ok(live_positions(c)))?;
    Ok(live_esito(state.live.request(live::Richiesta::Pos(pos), &voci, std::time::Instant::now())))
}

#[tauri::command]
fn live_step(state: State<AppState>, delta: i64) -> Result<String, String> {
    let voci = db(&state, |c| Ok(live_positions(c)))?;
    Ok(live_esito(state.live.request(live::Richiesta::Passo(delta.signum()), &voci, std::time::Instant::now())))
}

/// Schermo live a schermo intero, sullo stesso monitor della finestra piena.
#[tauri::command]
fn live_open(app: tauri::AppHandle) -> Result<(), String> {
    let w = app.get_webview_window("live").ok_or("finestra live non trovata")?;
    if let Some(m) = app.get_webview_window("main").and_then(|m| m.current_monitor().ok().flatten()) {
        let _ = w.set_position(*m.position());
    }
    w.show().map_err(|e| e.to_string())?;
    w.set_fullscreen(true).map_err(|e| e.to_string())?;
    w.set_focus().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn live_close(app: tauri::AppHandle) -> Result<(), String> {
    let w = app.get_webview_window("live").ok_or("finestra live non trovata")?;
    w.set_fullscreen(false).map_err(|e| e.to_string())?;
    w.hide().map_err(|e| e.to_string())?;
    Ok(())
}

// ------------------------------------------------------------------ console live (iterazione 21, src/show)
//
// Dalla fase 1 della versione professionale lo show gira nel motore, un processo a parte
// (`motore.rs`): l'app ne è l'interfaccia e gli parla via `show::link`. La configurazione e le
// scene restano nel DB dell'app, che a ogni collegamento le rimanda al motore.

fn show_config_load(c: &rusqlite::Connection) -> show::Config {
    index::db::get_setting(c, show::KEY_CONFIG).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn show_media_path(state: &AppState) -> PathBuf {
    state.data_dir.join("show").join("media")
}

/// Stato da mostrare quando il motore non risponde (stessa forma di `Show::status`).
fn show_status_offline(cfg: &show::Config, errore: &str) -> Value {
    serde_json::json!({
        "collegato": false,
        "pacchetti": 0,
        "ultimo_pacchetto_ms": null,
        "pacchetti_al_secondo": 0.0,
        "buco_max_ms": null,
        "ascolto_errore": null,
        "trasporto": { "play": 0, "ms": 0, "bpm": 0.0, "beat": 0.0, "ts_num": 4 },
        "colpi": show::proto::SOURCES.iter().map(|n| serde_json::json!({ "nome": n, "conteggio": 0, "forza": 0, "fa_ms": null })).collect::<Vec<_>>(),
        "marker": [],
        "scena": null,
        "dmx": { "protocollo": cfg.dmx.protocollo, "errore": null, "inviati": 0, "buio": false, "prova": null, "usati": [false, false, false, false], "sicurezza": 0.0, "silenzio_ms": null },
        "osc_errore": null,
        "osc_in_errore": null,
        "motore": { "collegato": false, "errore": errore },
    })
}

/// Richiesta al motore fuori dal thread dell'interfaccia.
async fn motore_call(state: &AppState, cmd: &str, args: Value) -> Result<Value, String> {
    let (c, cmd) = (state.motore.clone(), cmd.to_string());
    tauri::async_runtime::spawn_blocking(move || c.call(&cmd, args, Duration::from_secs(2))).await.map_err(|e| e.to_string())?
}

/// Stato dello show dal motore, con quello che sa solo l'app (Palco nell'app, collegamento).
async fn show_stato(app: &tauri::AppHandle, state: &AppState) -> Value {
    let cfg = show_config_load(&state.db.lock().unwrap());
    let mut v = match motore_call(state, "stato", Value::Null).await {
        Ok(v) => v,
        Err(e) => show_status_offline(&cfg, &e),
    };
    if v["motore"].is_object() && v["motore"].get("collegato").is_none() {
        v["motore"]["collegato"] = Value::Bool(true);
    }
    let palco_app = app.get_webview_window("palco").and_then(|w| w.is_visible().ok()).unwrap_or(false);
    let palco_motore = v["motore"]["palco"].as_bool().unwrap_or(false);
    v["palco"] = Value::Bool(palco_app || palco_motore);
    v
}

#[derive(serde::Serialize)]
struct ShowInfo {
    config: show::Config,
    /// Documento delle scene (JSON, lo interpreta il frontend).
    scene: String,
    stato: Value,
    media_dir: String,
    jsfx: bool,
}

#[tauri::command]
async fn show_info(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<ShowInfo, String> {
    let (config, scene) = {
        let c = state.db.lock().unwrap();
        (show_config_load(&c), index::db::get_setting(&c, show::KEY_SCENE).unwrap_or_else(|| r#"{"scene":[]}"#.into()))
    };
    let jsfx = state.resource_dir.lock().unwrap().as_deref().is_some_and(show::jsfx_installed);
    let stato = show_stato(&app, &state).await;
    Ok(ShowInfo { config, scene, stato, media_dir: show_media_path(&state).display().to_string(), jsfx })
}

#[tauri::command]
async fn show_status(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<Value, String> {
    Ok(show_stato(&app, &state).await)
}

#[tauri::command]
async fn show_config_set(app: tauri::AppHandle, state: State<'_, AppState>, config: show::Config) -> Result<(), String> {
    let text = serde_json::to_string(&config).map_err(|e| e.to_string())?;
    let prima = show_config_load(&state.db.lock().unwrap());
    db(&state, |c| index::db::set_setting(c, show::KEY_CONFIG, &text))?;
    // il Palco cambia casa: si chiude dov'era (lo si riapre dalla console)
    if prima.palco_nel_motore != config.palco_nel_motore {
        if prima.palco_nel_motore {
            let _ = motore_call(&state, "palco_chiudi", Value::Null).await;
        } else if let Some(w) = app.get_webview_window("palco") {
            let _ = w.set_fullscreen(false);
            let _ = w.hide();
            let _ = motore_call(&state, "palco_app", serde_json::json!({ "aperto": false })).await;
        }
    }
    // salvata comunque: il motore la riceve al prossimo collegamento
    motore_call(&state, "config", serde_json::json!({ "config": config })).await.map(|_| ()).or(Ok(()))
}

/// Salva il documento delle scene e lo manda a tutte le finestre (il Palco si aggiorna da solo).
#[tauri::command]
async fn show_scene_save(app: tauri::AppHandle, state: State<'_, AppState>, json: String) -> Result<(), String> {
    serde_json::from_str::<Value>(&json).map_err(|e| format!("scene non valide: {e}"))?;
    db(&state, |c| index::db::set_setting(c, show::KEY_SCENE, &json))?;
    let _ = app.emit("show-scene-doc", &json);
    let _ = motore_call(&state, "scene", serde_json::json!({ "json": json })).await;
    Ok(())
}

/// Libreria dei fari dell'utente (fase 4): elenco JSON, vuoto se non c'è ancora.
#[tauri::command]
fn show_fari_get(state: State<AppState>) -> String {
    let c = state.db.lock().unwrap();
    index::db::get_setting(&c, show::KEY_FARI).unwrap_or_else(|| "[]".into())
}

#[tauri::command]
fn show_fari_save(state: State<AppState>, json: String) -> Result<(), String> {
    match serde_json::from_str::<Value>(&json) {
        Ok(Value::Array(_)) => db(&state, |c| index::db::set_setting(c, show::KEY_FARI, &json)),
        Ok(_) => Err("la libreria dei fari deve essere un elenco".into()),
        Err(e) => Err(format!("libreria dei fari non valida: {e}")),
    }
}

/// Testo di un file JSON scelto dall'utente (scheda di un faro da Open Fixture Library), al massimo 4 MB.
#[tauri::command]
fn show_read_json(path: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    if !p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        return Err("serve un file .json".into());
    }
    let len = std::fs::metadata(&p).map_err(|e| format!("{path}: {e}"))?.len();
    if len > 4 * 1024 * 1024 {
        return Err("file troppo grande per la scheda di un faro".into());
    }
    std::fs::read_to_string(&p).map_err(|e| format!("{path}: {e}"))
}

/// Analisi offline di una base (fase 5): cassa, rullante e charleston nel file audio di un item, dal
/// secondo `da` per `durata` secondi; `sens` in percento per i tre strumenti.
#[tauri::command]
async fn show_analizza(percorso: String, da: f64, durata: f64, sens: Vec<f64>) -> Result<show::analisi::Analisi, String> {
    tauri::async_runtime::spawn_blocking(move || show::analisi::file(&PathBuf::from(percorso), da, durata, &sens))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn show_scene_select(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    Ok(motore_call(&state, "scena_scegli", serde_json::json!({ "id": id })).await?.as_bool().unwrap_or(false))
}

#[tauri::command]
async fn show_scene_step(state: State<'_, AppState>, delta: i32) -> Result<bool, String> {
    Ok(motore_call(&state, "scena_passo", serde_json::json!({ "delta": delta })).await?.as_bool().unwrap_or(false))
}

/// Colpo finto dalla console (prova delle grafiche e dell'OSC senza suonare).
#[tauri::command]
async fn show_test_hit(state: State<'_, AppState>, src: usize, forza: Option<u8>) -> Result<(), String> {
    motore_call(&state, "colpo", serde_json::json!({ "src": src, "forza": forza.unwrap_or(110) })).await.map(|_| ())
}

#[tauri::command]
async fn show_dmx_snapshot(state: State<'_, AppState>) -> Result<Vec<Vec<u8>>, String> {
    serde_json::from_value(motore_call(&state, "dmx_foto", Value::Null).await?).map_err(|e| e.to_string())
}

#[tauri::command]
async fn show_dmx_buio(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    motore_call(&state, "buio", serde_json::json!({ "on": on })).await.map(|_| ())
}

#[tauri::command]
async fn show_dmx_prova(state: State<'_, AppState>, valore: Option<u8>) -> Result<(), String> {
    motore_call(&state, "prova", serde_json::json!({ "valore": valore })).await.map(|_| ())
}

#[tauri::command]
fn show_serial_ports() -> Vec<String> {
    show::dmx::serial_ports()
}

/// Ferma il motore e lo fa ripartire (dalla console: "Riavvia il motore").
#[tauri::command]
async fn show_motore_riavvia(state: State<'_, AppState>) -> Result<(), String> {
    motore_call(&state, "esci", Value::Null).await.map(|_| ())
}

/// Copia immagini e video nella cartella dello show (così lo show resta intero se gli originali si
/// spostano) e ne restituisce i nomi. Un file già presente con lo stesso nome e la stessa
/// dimensione non si ricopia; con dimensione diversa prende un nome nuovo.
#[tauri::command]
fn show_media_import(state: State<AppState>, paths: Vec<String>) -> Result<Vec<String>, String> {
    let dir = show_media_path(&state);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut out = Vec::new();
    for p in paths {
        let src = PathBuf::from(&p);
        let size = std::fs::metadata(&src).map_err(|e| format!("{p}: {e}"))?.len();
        let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("media").to_string();
        let ext = src.extension().and_then(|s| s.to_str()).map(|e| format!(".{}", e.to_lowercase())).unwrap_or_default();
        let mut name = format!("{stem}{ext}");
        let mut n = 1;
        loop {
            let dest = dir.join(&name);
            match std::fs::metadata(&dest) {
                Ok(m) if m.len() == size => break,
                Ok(_) => {
                    n += 1;
                    name = format!("{stem} ({n}){ext}");
                }
                Err(_) => {
                    std::fs::copy(&src, &dest).map_err(|e| format!("{p}: {e}"))?;
                    break;
                }
            }
        }
        out.push(name);
    }
    Ok(out)
}

#[tauri::command]
fn show_media_list(state: State<AppState>) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(show_media_path(&state))
        .map(|rd| rd.filter_map(|e| e.ok()).filter(|e| e.path().is_file()).filter_map(|e| e.file_name().into_string().ok()).collect())
        .unwrap_or_default();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

/// Comandi dello show verso il ponte (`show_*`). Prima di preparare il progetto o di aggiungere
/// tracce, rimette i JSFX in `Effects/Thak/`.
#[tauri::command]
async fn show_reaper(state: State<'_, AppState>, cmd: String, args: Option<Value>) -> Result<Value, String> {
    if !cmd.starts_with("show_") {
        return Err(format!("comando non dello show: {cmd}"));
    }
    if cmd == "show_setup" || cmd.starts_with("show_add_") {
        let res = state.resource_dir.lock().unwrap().clone().ok_or("cartella risorse di REAPER non impostata")?;
        show::install_jsfx(&res)?;
    }
    let q = state.queue.clone();
    let r = tauri::async_runtime::spawn_blocking(move || q.call(&cmd, args.unwrap_or(Value::Object(Default::default())), Duration::from_secs(10)))
        .await
        .map_err(|e| e.to_string())??;
    if r.resp["ok"].as_bool() == Some(true) {
        Ok(r.resp["data"].clone())
    } else {
        let e = r.resp["error"].as_str().unwrap_or("errore del ponte");
        Err(if e.contains("comando sconosciuto") { format!("{e}: il ponte in REAPER è vecchio, riapri la procedura guidata e installa") } else { e.to_string() })
    }
}

#[derive(serde::Serialize)]
struct MonitorInfo {
    indice: usize,
    nome: String,
    larghezza: u32,
    altezza: u32,
    principale: bool,
}

#[tauri::command]
fn show_monitors(app: tauri::AppHandle) -> Vec<MonitorInfo> {
    let primary = app.primary_monitor().ok().flatten().map(|m| *m.position());
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(i, m)| MonitorInfo {
            indice: i,
            nome: m.name().cloned().unwrap_or_else(|| format!("Schermo {}", i + 1)),
            larghezza: m.size().width,
            altezza: m.size().height,
            principale: Some(*m.position()) == primary,
        })
        .collect()
}

/// Finestra Palco a schermo intero sul monitor scelto (di solito il proiettore): nel motore o
/// nell'app, secondo le impostazioni.
#[tauri::command]
async fn show_stage_open(app: tauri::AppHandle, state: State<'_, AppState>, monitor: Option<usize>) -> Result<(), String> {
    let cfg = show_config_load(&state.db.lock().unwrap());
    if cfg.palco_nel_motore {
        // la finestra la apre un processo in background: Windows la terrebbe dietro alle altre.
        // L'app ha il primo piano (l'utente ha appena cliccato) e lo può cedere.
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX);
        }
        return motore_call(&state, "palco_apri", serde_json::json!({ "monitor": monitor })).await.map(|_| ());
    }
    let w = app.get_webview_window("palco").ok_or("finestra Palco non trovata")?;
    motore::palco_a_schermo(&app, &w, monitor.or(cfg.palco_monitor))?;
    // il motore se lo ricorda: se l'app cade, la riapre col Palco aperto
    let _ = motore_call(&state, "palco_app", serde_json::json!({ "aperto": true })).await;
    Ok(())
}

#[tauri::command]
async fn show_stage_close(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("palco") {
        let _ = w.set_always_on_top(false);
        let _ = w.set_fullscreen(false);
        let _ = w.hide();
    }
    let _ = motore_call(&state, "palco_app", serde_json::json!({ "aperto": false })).await;
    let _ = motore_call(&state, "palco_chiudi", Value::Null).await;
    Ok(())
}

/// Marker e regioni del progetto, letti dal ponte ogni 1,5 s (solo se il progetto è cambiato) e
/// mandati al motore. L'app ne tiene una copia per rimandarli se il motore riparte.
fn show_markers_poll(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(1500));
        let st = app.state::<AppState>();
        if !bridge::status(&bridge::ipc_dir()).connected {
            continue;
        }
        let rev = st.show_markers.lock().unwrap().0;
        let Ok(r) = st.queue.call("show_markers", serde_json::json!({ "rev": rev }), Duration::from_secs(3)) else { continue };
        let d = &r.resp["data"];
        if r.resp["ok"].as_bool() != Some(true) || d["same"].as_bool() == Some(true) {
            continue;
        }
        let list: Vec<show::Marker> = serde_json::from_value(d["marker"].clone()).unwrap_or_default();
        let rev = d["rev"].as_i64().unwrap_or(0);
        *st.show_markers.lock().unwrap() = (rev, list.clone());
        let _ = st.motore.call("marker", serde_json::json!({ "rev": rev, "lista": list }), Duration::from_secs(2));
        let _ = app.emit("show-markers", ());
    });
}

/// Collegamento al motore: lo avvia se non c'è, gli rimanda configurazione, scene e marker a ogni
/// collegamento, e lo sostituisce se è di un'altra versione dell'app.
fn show_motore_start(app: &tauri::AppHandle, data: PathBuf, riavvio: bool) -> show::link::Client {
    let (h_ev, h_con) = (app.clone(), app.clone());
    show::link::Client::start(
        show::link::PORTA,
        std::sync::Arc::new(move |ev, data| {
            if ev == "show-mostra" {
                show_main(&h_ev);
            } else {
                let _ = h_ev.emit(ev, data);
            }
        }),
        std::sync::Arc::new(move |c| {
            let me = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
            let mia = std::env::current_exe().map(|p| motore::versione_di(&p)).unwrap_or_default();
            let Ok(ciao) = c.call("ciao", serde_json::json!({ "ruolo": "app", "exe": me }), Duration::from_secs(3)) else { return };
            if ciao["versione"].as_str() != Some(mia.as_str()) {
                // motore di un'altra versione: si ferma, il client lo riavvia aggiornato
                let _ = c.call("esci", Value::Null, Duration::from_secs(2));
                return;
            }
            // col motore già acceso il collegamento arriva prima che `setup` abbia registrato lo stato
            let st = loop {
                match h_con.try_state::<AppState>() {
                    Some(st) => break st,
                    None => std::thread::sleep(Duration::from_millis(50)),
                }
            };
            let (cfg, scene) = {
                let d = st.db.lock().unwrap();
                (show_config_load(&d), index::db::get_setting(&d, show::KEY_SCENE).unwrap_or_else(|| r#"{"scene":[]}"#.into()))
            };
            let _ = c.call("config", serde_json::json!({ "config": cfg }), Duration::from_secs(2));
            let _ = c.call("scene", serde_json::json!({ "json": scene }), Duration::from_secs(2));
            let (rev, list) = st.show_markers.lock().unwrap().clone();
            if !list.is_empty() {
                let _ = c.call("marker", serde_json::json!({ "rev": rev, "lista": list }), Duration::from_secs(2));
            }
            // riaperta dopo un crash col Palco aperto: lo si riapre
            if riavvio && ciao["palco_app"].as_bool() == Some(true) && !cfg.palco_nel_motore {
                let h = h_con.clone();
                let _ = h_con.run_on_main_thread(move || {
                    if let Some(w) = h.get_webview_window("palco") {
                        let _ = motore::palco_a_schermo(&h, &w, cfg.palco_monitor);
                    }
                });
            }
            let _ = h_con.emit("show-motore", serde_json::json!({ "collegato": true }));
        }),
        std::sync::Arc::new(move || {
            if let Err(e) = motore::avvia(&data) {
                eprintln!("motore dello show: {e}");
            }
        }),
    )
}

// ------------------------------------------------------------------ procedura guidata, backup, avvio (iterazione 12)

/// `thak-library.exe --cleanup` (dal disinstallatore): toglie blocco di avvio, ponte installato,
/// cartella IPC e avvio con Windows. La cartella dati la cancella il disinstallatore, se l'utente lo sceglie.
fn cleanup_cli() {
    let db = std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join("app.thak.library").join("thak-library.db"))
        .filter(|p| p.exists())
        .and_then(|p| rusqlite::Connection::open(p).ok());
    let dir = db
        .as_ref()
        .and_then(|c| index::db::get_setting(c, KEY_RESOURCE_DIR))
        .map(PathBuf::from)
        .filter(|d| index::is_resource_dir(d))
        .or_else(index::default_resource_dir);
    if let Some(d) = dir {
        for l in setup::cleanup(&d, true).into_iter().chain(skin::cleanup(&d)).chain(show::cleanup(&d)) {
            println!("{l}");
        }
    }
    let _ = setup::set_autostart(false);
    // motore dello show: si ferma (l'installer deve poter togliere tutto) e si cancella la copia
    if let Ok(mut t) = std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], show::link::PORTA)), Duration::from_millis(500)) {
        use std::io::Write;
        let _ = t.write_all(format!("{}
{{\"id\":1,\"cmd\":\"esci\"}}
", show::link::SALUTO).as_bytes());
        std::thread::sleep(Duration::from_millis(800));
    }
    if let Some(data) = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("app.thak.library")) {
        let d = motore::dir(&data);
        if d.exists() {
            println!("{}", match std::fs::remove_dir_all(&d) {
                Ok(()) => format!("cancellata {}", d.display()),
                Err(e) => format!("ERRORE {}: {e}", d.display()),
            });
        }
    }
}

/// Skin Thak dalle risorse dell'app (vedi skin.rs): file e avvio subito, tasti e pulsante quando
/// REAPER è chiuso (subito, o dal controllo in background). Restituisce una frase per l'utente.
fn install_skin(app: &tauri::AppHandle, res: &std::path::Path) -> String {
    let src = match app.path().resolve("skin", tauri::path::BaseDirectory::Resource) {
        Ok(p) => p,
        Err(e) => return format!("Skin Thak non trovata: {e}"),
    };
    match skin::install(res, &src) {
        Ok(done) => {
            let st = app.state::<AppState>();
            let (_, access) = try_skin_access(&st.db, res);
            format!("Skin Thak: {}{access}", done.join(", "))
        }
        Err(e) => format!("Skin Thak non installata: {e}"),
    }
}

/// Tasti, menu e pulsante della skin, una volta sola e solo a REAPER chiuso.
/// Restituisce (finito, frase per l'utente); non finito = da riprovare più tardi.
fn try_skin_access(db: &Mutex<rusqlite::Connection>, res: &std::path::Path) -> (bool, &'static str) {
    if index::db::get_setting(&db.lock().unwrap(), skin::KEY_ACCESS_DONE).as_deref() == Some("1") {
        return (true, "");
    }
    #[cfg(windows)]
    if capture::reaper_running() {
        return (false, "; tasti e pulsante sulla barra alla prossima chiusura di REAPER");
    }
    match skin::access(res) {
        Ok(true) => {
            let _ = index::db::set_setting(&db.lock().unwrap(), skin::KEY_ACCESS_DONE, "1");
            (true, "; tasti e pulsante sulla barra aggiunti")
        }
        Ok(false) => (false, "; tasti e pulsante dopo la prima apertura di REAPER"),
        Err(e) => {
            eprintln!("Skin Thak, tasti e barra: {e}");
            (true, "; tasti e pulsante non aggiunti (vedi il registro)")
        }
    }
}

/// Finestra piena visibile ma dietro alle altre (REAPER resta davanti). Se è già aperta non la sposta.
fn show_behind(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) {
            return;
        }
        #[cfg(windows)]
        forms::win::show_behind(form_hwnd(&w));
        #[cfg(not(windows))]
        let _ = w.show();
    }
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Icona nella barra di sistema: clic = apri; menu con schermo live ed Esci.
fn build_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let open = MenuItem::with_id(app, "apri", "Apri Thak Library", true, None::<&str>)?;
    let live = MenuItem::with_id(app, "live", "Schermo live", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "esci", "Esci", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &live, &sep, &quit])?;
    let mut b = TrayIconBuilder::with_id("thak")
        .tooltip("Thak Library")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "apri" => show_main(app),
            "live" => {
                let _ = live_open(app.clone());
            }
            "esci" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|t, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(t.app_handle());
            }
        });
    // versione semplificata a 16 px del marchio, senza spine (design §8)
    match tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png")) {
        Ok(i) => b = b.icon(i),
        Err(_) => {
            if let Some(i) = app.default_window_icon() {
                b = b.icon(i.clone());
            }
        }
    }
    b.build(app)?;
    Ok(())
}

#[derive(serde::Serialize)]
struct SetupInfo {
    #[serde(flatten)]
    stato: setup::Status,
    collegato: bool,
    /// Versione del ponte in esecuzione in REAPER.
    ponte_in_esecuzione: Option<String>,
    /// Cartella risorse di default (`%APPDATA%\REAPER`), se esiste.
    proposta: Option<String>,
}

fn setup_info_of(state: &AppState) -> SetupInfo {
    let dir = state.resource_dir.lock().unwrap().clone();
    let valid = dir.as_deref().is_some_and(index::is_resource_dir);
    let (done, last) = {
        let c = state.db.lock().unwrap();
        (
            index::db::get_setting(&c, setup::KEY_DONE).as_deref() == Some("1"),
            index::db::get_setting(&c, setup::KEY_LAST_BACKUP).and_then(|s| s.parse().ok()),
        )
    };
    let b = bridge::status(&bridge::ipc_dir());
    SetupInfo {
        stato: setup::status(dir.as_deref(), valid, done, last),
        collegato: b.connected,
        ponte_in_esecuzione: b.bridge,
        proposta: index::default_resource_dir().map(|d| d.display().to_string()),
    }
}

#[tauri::command]
fn setup_status(state: State<AppState>) -> SetupInfo {
    setup_info_of(&state)
}

/// Installa il ponte e l'avvio automatico (consenso dato nella procedura guidata). Se REAPER è
/// collegato, il ponte si ricarica subito dalla copia installata: niente riavvio di REAPER.
#[tauri::command]
async fn setup_install(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let dir = state
        .resource_dir
        .lock()
        .unwrap()
        .clone()
        .filter(|d| index::is_resource_dir(d))
        .ok_or("scegli prima la cartella risorse di REAPER")?;
    setup::install(&dir)?;
    show::install_jsfx(&dir)?;
    let skin = install_skin(&app, &dir);
    if !bridge::status(&bridge::ipc_dir()).connected {
        return Ok(format!("installato: il ponte parte alla prossima apertura di REAPER. {skin}"));
    }
    let (q, bd) = (state.queue.clone(), setup::bridge_dir(&dir).display().to_string());
    let r = tauri::async_runtime::spawn_blocking(move || q.call("reload", serde_json::json!({ "dir": bd }), Duration::from_secs(5)))
        .await
        .map_err(|e| e.to_string())?;
    Ok(match r {
        Ok(r) if r.resp["ok"] == true && r.resp["data"]["dir"].is_string() => format!("installato e ricaricato in REAPER. {skin}"),
        // i ponti prima della 0.8.0 ignorano `dir`: la copia installata parte al prossimo avvio di REAPER
        Ok(r) if r.resp["ok"] == true => "installato; il ponte in esecuzione è vecchio: riavvia REAPER una volta".into(),
        Ok(r) => format!("installato; ricarica non riuscita ({}): riavvia REAPER", r.resp["error"].as_str().unwrap_or("?")),
        Err(e) => format!("installato; ricarica non riuscita ({e}): riavvia REAPER"),
    })
}

#[tauri::command]
fn setup_finish(state: State<AppState>, done: bool) -> Result<(), String> {
    db(&state, |c| index::db::set_setting(c, setup::KEY_DONE, if done { "1" } else { "0" }))
}

/// Toglie l'avvio automatico e il ponte installato (la cartella IPC resta: il ponte in esecuzione la usa).
#[tauri::command]
fn setup_remove(state: State<AppState>) -> Result<Vec<String>, String> {
    let dir = state.resource_dir.lock().unwrap().clone().ok_or("cartella risorse di REAPER non impostata")?;
    let mut done = setup::cleanup(&dir, false);
    done.extend(skin::cleanup(&dir));
    Ok(done)
}

/// Esporta il DB in un file scelto dall'utente.
#[tauri::command]
fn db_backup(state: State<AppState>, path: String) -> Result<(), String> {
    setup::backup_to(&state.db.lock().unwrap(), std::path::Path::new(&path))
}

/// Backup subito nella cartella dei backup automatici; restituisce il percorso.
#[tauri::command]
fn db_backup_now(state: State<AppState>) -> Result<String, String> {
    let c = state.db.lock().unwrap();
    index::db::set_setting(&c, setup::KEY_LAST_BACKUP, "0").map_err(|e| e.to_string())?;
    let p = setup::auto_backup(&c, &state.data_dir, now_ms())?.ok_or("backup non eseguito")?;
    Ok(p.display().to_string())
}

#[tauri::command]
fn autostart_set(on: bool) -> Result<bool, String> {
    setup::set_autostart(on)?;
    Ok(setup::autostart_enabled())
}

#[tauri::command]
fn app_data_dir(state: State<AppState>) -> String {
    state.data_dir.display().to_string()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    // dal disinstallatore: pulizia del lato REAPER, nessuna finestra
    if args.iter().any(|a| a == setup::ARG_CLEANUP) {
        cleanup_cli();
        return;
    }
    let ctx = tauri::generate_context!();
    // motore dello show: processo a parte, senza le finestre dell'app
    if let Some(i) = args.iter().position(|a| a == motore::ARG) {
        motore::run(args.get(i + 1).cloned().unwrap_or_default(), ctx);
        return;
    }
    let autostarted = args.iter().any(|a| a == setup::ARG_AUTOSTART);
    let from_reaper = args.iter().any(|a| a == setup::ARG_REAPER);
    // riaperta dal motore dopo un crash: si mostra, e col Palco se era aperto
    let riavvio = args.iter().any(|a| a == motore::ARG_RIAVVIO);
    let app = tauri::Builder::default()
        // istanza unica: un secondo avvio (da REAPER, dal menu Start) mostra la finestra di questa
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == setup::ARG_REAPER) {
                show_behind(app);
            } else if !args.iter().any(|a| a == setup::ARG_AUTOSTART) {
                show_main(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data)?;
            let conn = index::db::open(&data.join("thak-library.db"))?;

            // cartella risorse: quella scelta dall'utente, altrimenti il default
            let dir = index::db::get_setting(&conn, KEY_RESOURCE_DIR)
                .map(PathBuf::from)
                .filter(|d| index::is_resource_dir(d))
                .or_else(index::default_resource_dir);
            // ingresso MIDI: ogni attacco va all'apprendimento o alle mappature con sorgente `midi`
            let midi_learn: Arc<std::sync::atomic::AtomicBool> = Default::default();
            let midi = {
                let h = app.handle().clone();
                midi::Midi::start(move |porta, codice| midi_in(&h, porta, codice))
            };
            let live = {
                let (h, h2) = (app.handle().clone(), app.handle().clone());
                live::Engine::start(move |pos| live_load(&h, pos), move |s| {
                    let _ = h2.emit("live-state", s);
                })
            };
            // console live: il motore dello show, avviato se non c'è già (gli eventi vanno a tutte le finestre)
            let motore = show_motore_start(app.handle(), data.clone(), riavvio);
            let handle = app.handle().clone();
            let hotkeys = keys::hotkeys::Hotkeys::start(move |codice| {
                let h = handle.clone();
                // fuori dal thread delle scorciatoie: il caricamento può durare secondi
                std::thread::spawn(move || fire_key(&h, &codice, "globale"));
            });
            let actions = std::fs::read(data.join(ACTIONS_FILE))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            let state = AppState {
                db: Arc::new(Mutex::new(conn)),
                resource_dir: Mutex::new(dir.clone()),
                watcher: Mutex::new(None),
                queue: queue::Queue::start(bridge::ipc_dir()),
                hotkeys,
                actions: Mutex::new(actions),
                data_dir: data.clone(),
                capture: capture::Capture::default(),
                forms: FormsState::default(),
                health_running: Default::default(),
                remote: Mutex::new(None),
                remote_error: Mutex::new(None),
                midi,
                midi_busy: Default::default(),
                midi_learn,
                midi_last: Default::default(),
                live,
                casella: casella::Casella::default(),
                motore,
                show_markers: Mutex::new((0, vec![])),
            };
            {
                let on = index::db::get_setting(&state.db.lock().unwrap(), casella::KEY_ON).as_deref() != Some("0");
                state.casella.on.store(on, std::sync::atomic::Ordering::SeqCst);
                let with_reaper = index::db::get_setting(&state.db.lock().unwrap(), setup::KEY_OPEN_WITH_REAPER).as_deref() != Some("0");
                if let Err(e) = setup::sync_app_path(&bridge::ipc_dir(), with_reaper) {
                    eprintln!("percorso dell'app per REAPER non scritto: {e}");
                }
            }
            if let Some(d) = &dir {
                start_watcher(app.handle(), &state, d);
            }
            sync_hotkeys(&state);
            // controllo mensile della salute: 20 s dopo l'avvio, se l'ultimo ha più di 30 giorni
            {
                let (db, flag, h) = (state.db.clone(), state.health_running.clone(), app.handle().clone());
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(20));
                    if health::due(&db.lock().unwrap(), now_ms()) {
                        let dir = h.state::<AppState>().resource_dir.lock().unwrap().clone();
                        if let Some(dir) = dir {
                            let _ = run_health(&h, &db, &flag, &dir, "mensile");
                        }
                    }
                });
            }
            casella::start(app.handle().clone(), state.casella.clone());
            app.manage(state);
            show_markers_poll(app.handle().clone());
            // finestra piena: nascosta nella configurazione, si mostra subito tranne all'avvio con Windows;
            // aperta da REAPER resta dietro, senza rubargli il fuoco
            if from_reaper {
                show_behind(app.handle());
            } else if !autostarted || riavvio {
                show_main(app.handle());
            }
            if let Err(e) = build_tray(app.handle()) {
                eprintln!("icona nella barra di sistema non creata: {e}");
            }
            // skin Thak: a ogni avvio rimette i file della versione dell'app (aggiornamenti), poi
            // aspetta REAPER chiuso per tasti e pulsante (una volta sola)
            {
                let h = app.handle().clone();
                std::thread::spawn(move || {
                    let st = h.state::<AppState>();
                    let done = index::db::get_setting(&st.db.lock().unwrap(), setup::KEY_DONE).as_deref() == Some("1");
                    let Some(res) = st.resource_dir.lock().unwrap().clone().filter(|d| index::is_resource_dir(d)) else { return };
                    if !done {
                        return; // prima installazione: la fa la procedura guidata, col consenso
                    }
                    eprintln!("{}", install_skin(&h, &res));
                    if let Err(e) = show::install_jsfx(&res) {
                        eprintln!("JSFX dello show non installati: {e}");
                    }
                    while !try_skin_access(&st.db, &res).0 {
                        std::thread::sleep(Duration::from_secs(15));
                    }
                });
            }
            // backup settimanale del DB, 30 s dopo l'avvio
            {
                let (db, data, h) = (app.state::<AppState>().db.clone(), data.clone(), app.handle().clone());
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(30));
                    match setup::auto_backup(&db.lock().unwrap(), &data, now_ms()) {
                        Ok(Some(p)) => {
                            let _ = h.emit("backup-done", p.display().to_string());
                        }
                        Ok(None) => {}
                        Err(e) => eprintln!("backup automatico fallito: {e}"),
                    }
                });
            }
            // hotspot del PC: il custode lo accende e lo tiene acceso se l'opzione è attiva (default no)
            {
                let db = app.state::<AppState>().db.clone();
                hotspot::custode(move || index::db::get_setting(&db.lock().unwrap(), hotspot::KEY_AUTO).as_deref() == Some("1"));
            }
            // telecomando: si riaccende solo se l'utente l'aveva lasciato acceso (default spento)
            {
                let st = app.state::<AppState>();
                let on = index::db::get_setting(&st.db.lock().unwrap(), remote::KEY_ON).as_deref() == Some("1");
                if on {
                    if let Err(e) = remote_start(app.handle(), &st, None) {
                        *st.remote_error.lock().unwrap() = Some(e);
                    }
                }
            }
            // scansione iniziale dopo `manage`: la finestra può già chiamare i comandi mentre dura
            // (prima dava "state not managed" a un avvio lento); alla fine la libreria si ricarica
            if let Some(d) = &dir {
                let st = app.state::<AppState>();
                if let Err(e) = index::rescan(&mut st.db.lock().unwrap(), d) {
                    eprintln!("scansione iniziale fallita: {e}");
                }
                let _ = app.emit("index-updated", ());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bridge_send,
            bridge_status,
            load_plugin,
            load_variant,
            plugin_presets,
            variant_add,
            variant_plugin_rename,
            variant_plugin_delete,
            variant_plugin_reorder,
            recent_loads,
            tone_save,
            tone_add_variant,
            tone_load,
            tone_mode_get,
            tone_mode_set,
            tone_update,
            tone_set_tags,
            tone_set_favorite,
            tone_set_cover,
            tone_delete,
            variant_rename,
            variant_reorder,
            variant_delete,
            tone_import_scan,
            tone_import,
            keymap_list,
            keymap_set,
            keymap_delete,
            keymap_trigger,
            hotkeys_status,
            reaper_actions,
            reaper_shortcuts,
            index_info,
            index_list,
            index_rescan,
            index_set_resource_dir,
            library_load,
            plugin_set_favorite,
            tag_create,
            tag_delete,
            tag_assign,
            deck_create,
            deck_rename,
            deck_set_pinned,
            deck_delete,
            deck_reorder,
            deck_add,
            deck_remove,
            capture_info,
            capture_start,
            capture_stop,
            image_set,
            image_clear,
            form_open,
            form_hide,
            form_mini_pick,
            ring_input,
            ring_list,
            ring_set,
            ring_clear,
            ring_reset,
            form_recent,
            health_get,
            health_check,
            health_set_folders,
            health_ignore,
            project_check,
            project_check_path,
            reveal_path,
            open_support,
            remote_info,
            hotspot_set,
            hotspot_auto_set,
            remote_set,
            remote_revoke,
            midi_info,
            midi_learn,
            midi_retry,
            midi_map_set,
            midi_map_delete,
            midi_simulate,
            live_info,
            live_set,
            live_add,
            live_clear,
            live_swap,
            live_set_midi,
            live_sequence,
            live_config_set,
            live_select,
            live_step,
            live_open,
            live_close,
            show_info,
            show_status,
            show_config_set,
            show_scene_save,
            show_fari_get,
            show_fari_save,
            show_read_json,
            show_analizza,
            show_scene_select,
            show_scene_step,
            show_test_hit,
            show_dmx_snapshot,
            show_dmx_buio,
            show_dmx_prova,
            show_serial_ports,
            show_media_import,
            show_media_list,
            show_reaper,
            show_monitors,
            show_stage_open,
            show_stage_close,
            show_motore_riavvia,
            setup_status,
            setup_install,
            setup_finish,
            setup_remove,
            db_backup,
            db_backup_now,
            autostart_set,
            app_data_dir,
            casella_set,
            casella_status,
            casella_hide,
            open_with_reaper_set,
            open_with_reaper_status
        ])
        // con le forme nascoste, chiudere la finestra piena deve chiudere l'app
        .on_window_event(|w, e| {
            // la X della casella la nasconde: la finestra resta pronta per la prossima volta
            if w.label() == casella::LABEL {
                if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                    api.prevent_close();
                    casella::hide(w.app_handle());
                }
            }
            if w.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { .. } = e {
                    w.app_handle().exit(0);
                }
            }
        })
        .build(ctx)
        .expect("errore all'avvio di Thak Library");
    app.run(|app, e| {
        // uscita voluta: il motore resta (le luci non si spengono) ma non riapre l'app
        if let tauri::RunEvent::Exit = e {
            if let Some(st) = app.try_state::<AppState>() {
                let _ = st.motore.call("addio", Value::Null, Duration::from_millis(500));
            }
        }
    });
}
