//! Modo motore: `thak-motore.exe --motore <versione>` (fase 1 della versione professionale).
//!
//! Un processo a parte, senza le finestre dell'app: riceve da REAPER, manda DMX e OSC, tiene lo stato
//! di sicurezza e, se l'utente lo sceglie, il Palco. Se l'app si blocca o si chiude, le luci restano;
//! se l'app cade senza salutare, il motore la riapre (impostazione `riapri_app`).
//!
//! L'eseguibile è una copia di quello dell'app nella cartella dati (`motore/thak-motore.exe`): così
//! l'installer e la compilazione possono sostituire l'app mentre il motore gira, e nel Task Manager
//! il motore si riconosce dal nome. Parla con l'app via [`crate::show::link`].

use crate::show::{self, link};
use serde_json::{Value, json};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

pub const ARG: &str = "--motore";
/// L'app riaperta dal motore dopo un crash.
pub const ARG_RIAVVIO: &str = "--riavvio";
const LABEL_PALCO: &str = "palco";
/// Senza app e senza REAPER per tanto, il motore si ferma da solo.
const OZIO: Duration = Duration::from_secs(10 * 60);

pub fn dir(data: &Path) -> PathBuf {
    data.join("motore")
}

pub fn exe_path(data: &Path) -> PathBuf {
    dir(data).join("thak-motore.exe")
}

/// Versione dell'eseguibile dell'app: se il motore in esecuzione ne ha un'altra, va rimpiazzato.
pub fn versione_di(exe: &Path) -> String {
    let m = std::fs::metadata(exe).ok();
    let len = m.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = m.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    format!("{}-{len}-{mtime}", env!("CARGO_PKG_VERSION"))
}

/// Copia l'app in `motore/thak-motore.exe` (se serve) e avvia il motore. Lato app.
pub fn avvia(data: &Path) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let v = versione_di(&me);
    let exe = exe_path(data);
    let vfile = dir(data).join("versione.txt");
    std::fs::create_dir_all(dir(data)).map_err(|e| e.to_string())?;
    if !exe.exists() || std::fs::read_to_string(&vfile).ok().as_deref() != Some(v.as_str()) {
        // fallisce se il vecchio motore sta ancora uscendo: si riprova al giro dopo
        std::fs::copy(&me, &exe).map_err(|e| format!("copia del motore: {e}"))?;
        std::fs::write(&vfile, &v).map_err(|e| e.to_string())?;
    }
    let mut cmd = std::process::Command::new(&exe);
    cmd.arg(ARG).arg(&v).current_dir(dir(data));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: niente console nelle build di sviluppo
    }
    cmd.spawn().map(|_| ()).map_err(|e| format!("avvio del motore: {e}"))
}

// ------------------------------------------------------------------ il processo motore

struct Motore {
    show: show::Show,
    server: OnceLock<link::Server>,
    data: PathBuf,
    versione: String,
    scene: Mutex<String>,
    avviato: Instant,
    app_sessioni: AtomicUsize,
    app_exe: Mutex<Option<String>>,
    ultima_app: Mutex<Instant>,
    riavvii: Mutex<Vec<Instant>>,
    palco_app_aperto: AtomicBool,
    palco_cfg: Option<tauri::utils::config::WindowConfig>,
    handle: OnceLock<tauri::AppHandle>,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Cache {
    config: show::Config,
    scene: String,
}

fn cache_path(data: &Path) -> PathBuf {
    dir(data).join("stato.json")
}

impl Motore {
    fn salva(&self) {
        let c = Cache { config: self.show.config(), scene: self.scene.lock().unwrap().clone() };
        if let Ok(t) = serde_json::to_string(&c) {
            let _ = std::fs::write(cache_path(&self.data), t);
        }
    }

    fn palco_visibile(&self) -> bool {
        self.handle.get().and_then(|h| h.get_webview_window(LABEL_PALCO)).and_then(|w| w.is_visible().ok()).unwrap_or(false)
    }

    fn info(&self) -> Value {
        json!({
            "versione": self.versione,
            "avviato_s": self.avviato.elapsed().as_secs(),
            "app": self.app_sessioni.load(Ordering::SeqCst) > 0,
            "riavvii_app": self.riavvii.lock().unwrap().len(),
            "palco": self.palco_visibile(),
            "pid": std::process::id(),
        })
    }

    fn stato(&self) -> Value {
        let mut v = self.show.status();
        v["motore"] = self.info();
        v
    }

    fn comando(&self, cmd: &str, a: Value, ses: &mut link::Sessione) -> Result<Value, String> {
        let s = &self.show;
        Ok(match cmd {
            "ciao" => {
                ses.ruolo = a["ruolo"].as_str().unwrap_or_default().to_string();
                if ses.ruolo == "app" {
                    self.app_sessioni.fetch_add(1, Ordering::SeqCst);
                    if let Some(exe) = a["exe"].as_str() {
                        *self.app_exe.lock().unwrap() = Some(exe.to_string());
                    }
                }
                let mut i = self.info();
                i["palco_app"] = json!(self.palco_app_aperto.load(Ordering::SeqCst));
                i
            }
            "stato" => self.stato(),
            "config" => {
                let c: show::Config = serde_json::from_value(a["config"].clone()).map_err(|e| format!("configurazione: {e}"))?;
                s.configure(c);
                self.salva();
                Value::Null
            }
            "scene" => {
                let j = a["json"].as_str().ok_or("manca il documento delle scene")?.to_string();
                s.set_scenes_json(&j);
                *self.scene.lock().unwrap() = j.clone();
                self.salva();
                // al Palco del motore (l'app lo manda alle sue finestre da sé)
                if let Some(h) = self.handle.get() {
                    let _ = h.emit("show-scene-doc", &j);
                }
                Value::Null
            }
            "marker" => {
                let lista: Vec<show::Marker> = serde_json::from_value(a["lista"].clone()).unwrap_or_default();
                s.set_markers(a["rev"].as_i64().unwrap_or(0), lista);
                Value::Null
            }
            "scena_scegli" => json!(s.select_scene(a["id"].as_str().unwrap_or_default(), true)),
            "scena_passo" => json!(s.step_scene(a["delta"].as_i64().unwrap_or(0) as i32)),
            "colpo" => {
                s.hit(a["src"].as_u64().unwrap_or(0) as usize, a["forza"].as_u64().unwrap_or(110).clamp(1, 127) as u8);
                Value::Null
            }
            "dmx_foto" => json!(s.dmx.snapshot()),
            "buio" => {
                s.command(show::osc::Comando::Buio(a["on"].as_bool().unwrap_or(false)));
                Value::Null
            }
            "prova" => {
                s.command(show::osc::Comando::Prova(a["valore"].as_u64().map(|v| v.min(255) as u8)));
                Value::Null
            }
            "palco_app" => {
                self.palco_app_aperto.store(a["aperto"].as_bool().unwrap_or(false), Ordering::SeqCst);
                Value::Null
            }
            "palco_apri" => {
                self.palco_apri(a["monitor"].as_u64().map(|m| m as usize))?;
                Value::Null
            }
            "palco_chiudi" => {
                self.palco_chiudi();
                Value::Null
            }
            "addio" => {
                ses.addio = true;
                Value::Null
            }
            "esci" => {
                if let Some(h) = self.handle.get() {
                    let h = h.clone();
                    // dopo la risposta
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(100));
                        h.exit(0);
                    });
                }
                Value::Null
            }
            _ => return Err(format!("comando del motore sconosciuto: {cmd}")),
        })
    }

    fn palco_apri(&self, monitor: Option<usize>) -> Result<(), String> {
        let h = self.handle.get().ok_or("motore non pronto")?;
        let w = match h.get_webview_window(LABEL_PALCO) {
            Some(w) => w,
            None => {
                let cfg = self.palco_cfg.as_ref().ok_or("finestra Palco non configurata")?;
                tauri::WebviewWindowBuilder::from_config(h, cfg)
                    .map_err(|e| e.to_string())?
                    // dati del WebView separati da quelli dell'app (due processi, stessa cartella)
                    .data_directory(dir(&self.data).join("webview"))
                    .build()
                    .map_err(|e| e.to_string())?
            }
        };
        palco_a_schermo(h, &w, monitor.or(self.show.config().palco_monitor))
    }

    fn palco_chiudi(&self) {
        if let Some(w) = self.handle.get().and_then(|h| h.get_webview_window(LABEL_PALCO)) {
            let _ = w.set_always_on_top(false);
            let _ = w.set_fullscreen(false);
            let _ = w.hide();
        }
    }

    /// Una sessione si è chiusa: se era l'app e non ha salutato, è caduta.
    fn chiusa(&self, ses: &link::Sessione) {
        if ses.ruolo != "app" {
            return;
        }
        self.app_sessioni.fetch_sub(1, Ordering::SeqCst);
        *self.ultima_app.lock().unwrap() = Instant::now();
        if ses.addio || !self.show.config().riapri_app {
            return;
        }
        // al massimo 3 riaperture al minuto: un'app che cade all'avvio non deve girare in tondo
        let mut r = self.riavvii.lock().unwrap();
        r.retain(|t| t.elapsed() < Duration::from_secs(60));
        if r.len() >= 3 {
            eprintln!("motore: l'app cade di continuo, non la riapro");
            return;
        }
        r.push(Instant::now());
        drop(r);
        let exe = self.app_exe.lock().unwrap().clone();
        if let Some(exe) = exe {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(800));
                if let Err(e) = std::process::Command::new(&exe).arg(ARG_RIAVVIO).spawn() {
                    eprintln!("motore: app non riaperta: {e}");
                }
            });
        }
    }

    fn apri_app(&self) {
        if self.app_sessioni.load(Ordering::SeqCst) > 0 {
            if let Some(s) = self.server.get() {
                s.broadcast("show-mostra", &Value::Null);
            }
        } else if let Some(exe) = self.app_exe.lock().unwrap().clone() {
            let _ = std::process::Command::new(exe).spawn();
        }
    }
}

/// Palco a schermo intero sul monitor scelto (di solito il proiettore; senza scelta, l'ultimo).
pub fn palco_a_schermo(app: &tauri::AppHandle, w: &tauri::WebviewWindow, monitor: Option<usize>) -> Result<(), String> {
    let mons = app.available_monitors().map_err(|e| e.to_string())?;
    if let Some(m) = monitor.and_then(|i| mons.get(i)).or_else(|| mons.last()) {
        let _ = w.set_fullscreen(false);
        let _ = w.set_position(*m.position());
    }
    w.show().map_err(|e| e.to_string())?;
    w.set_fullscreen(true).map_err(|e| e.to_string())?;
    // sopra tutto solo con più schermi (sul proiettore); con uno solo coprirebbe anche la console
    let _ = w.set_always_on_top(mons.len() > 1);
    let _ = w.set_focus(); // Esc e frecce
    Ok(())
}

// comandi del Palco quando sta nel motore (stessi nomi di quelli dell'app)

#[tauri::command]
fn show_info(m: tauri::State<Arc<Motore>>) -> Value {
    json!({
        "config": m.show.config(),
        "scene": m.scene.lock().unwrap().clone(),
        "stato": m.stato(),
        "media_dir": m.data.join("show").join("media").display().to_string(),
        "jsfx": false,
    })
}

#[tauri::command]
fn show_status(m: tauri::State<Arc<Motore>>) -> Value {
    m.stato()
}

#[tauri::command]
fn show_scene_step(m: tauri::State<Arc<Motore>>, delta: i32) -> bool {
    m.show.step_scene(delta)
}

#[tauri::command]
fn show_stage_close(m: tauri::State<Arc<Motore>>) {
    m.palco_chiudi();
}

fn build_tray(app: &tauri::AppHandle, m: Arc<Motore>) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::TrayIconBuilder;
    let titolo = MenuItem::with_id(app, "titolo", "Motore dello show: luci e OSC restano accesi", false, None::<&str>)?;
    let apri = MenuItem::with_id(app, "apri", "Apri Thak Library", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let ferma = MenuItem::with_id(app, "ferma", "Ferma il motore (le luci si fermano)", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&titolo, &apri, &sep, &ferma])?;
    let mut b = TrayIconBuilder::with_id("thak-motore").tooltip("Thak · motore dello show").menu(&menu).on_menu_event(move |app, e| match e.id.as_ref() {
        "apri" => m.apri_app(),
        "ferma" => app.exit(0),
        _ => {}
    });
    if let Ok(i) = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png")) {
        b = b.icon(i);
    }
    b.build(app)?;
    Ok(())
}

/// Punto d'ingresso del modo motore (da `run()` con `--motore`).
pub fn run(versione: String, mut ctx: tauri::Context<tauri::Wry>) {
    // la porta fa da lucchetto: se è occupata, un motore c'è già
    let listener = match TcpListener::bind(("127.0.0.1", link::PORTA)) {
        Ok(l) => l,
        Err(_) => return,
    };
    // nessuna delle finestre dell'app; il Palco si crea solo se serve, dalla sua configurazione
    let palco_cfg = ctx.config().app.windows.iter().find(|w| w.label == LABEL_PALCO).cloned();
    ctx.config_mut().app.windows.clear();
    let listener = Mutex::new(Some(listener));
    let app = tauri::Builder::default()
        .setup(move |app| {
            let data = app.path().app_data_dir()?;
            std::fs::create_dir_all(dir(&data))?;
            let cache: Cache = std::fs::read(cache_path(&data)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let srv: Arc<OnceLock<link::Server>> = Arc::new(OnceLock::new());
            let show = {
                let (h, srv) = (app.handle().clone(), srv.clone());
                show::Show::start(cache.config, &cache.scene, move |ev, payload| {
                    if let Some(s) = srv.get() {
                        s.broadcast(ev, &payload);
                    }
                    let _ = h.emit(ev, payload);
                })
            };
            let m = Arc::new(Motore {
                show,
                server: OnceLock::new(),
                data: data.clone(),
                versione: versione.clone(),
                scene: Mutex::new(cache.scene),
                avviato: Instant::now(),
                app_sessioni: AtomicUsize::new(0),
                app_exe: Mutex::new(None),
                ultima_app: Mutex::new(Instant::now()),
                riavvii: Mutex::new(vec![]),
                palco_app_aperto: AtomicBool::new(false),
                palco_cfg: palco_cfg.clone(),
                handle: OnceLock::new(),
            });
            let _ = m.handle.set(app.handle().clone());
            let (m1, m2) = (m.clone(), m.clone());
            let server = link::Server::start(
                listener.lock().unwrap().take().expect("porta del motore"),
                Arc::new(move |cmd, args, ses| m1.comando(cmd, args, ses)),
                Arc::new(move |ses| m2.chiusa(ses)),
            );
            let _ = srv.set(server.clone());
            let _ = m.server.set(server);
            app.manage(m.clone());
            if let Err(e) = build_tray(app.handle(), m.clone()) {
                eprintln!("motore: icona non creata: {e}");
            }
            // si ferma da solo dopo un lungo ozio: niente app, niente REAPER, niente Palco
            {
                let (m, h) = (m.clone(), app.handle().clone());
                std::thread::spawn(move || loop {
                    std::thread::sleep(Duration::from_secs(30));
                    let senza_app = m.app_sessioni.load(Ordering::SeqCst) == 0 && m.ultima_app.lock().unwrap().elapsed() > OZIO;
                    let reaper = m.show.status()["ultimo_pacchetto_ms"].as_u64().is_some_and(|ms| ms < OZIO.as_millis() as u64);
                    if senza_app && !reaper && !m.palco_visibile() {
                        h.exit(0);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![show_info, show_status, show_scene_step, show_stage_close])
        .on_window_event(|w, e| {
            // la X del Palco lo nasconde soltanto
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.set_fullscreen(false);
                let _ = w.hide();
            }
        })
        .build(ctx)
        .expect("errore all'avvio del motore dello show");
    app.run(|_, e| {
        // il motore vive senza finestre: chiudere il Palco non lo ferma
        if let tauri::RunEvent::ExitRequested { code: None, api, .. } = e {
            api.prevent_exit();
        }
    });
}
