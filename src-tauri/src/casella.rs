//! Al posto della casella FX di REAPER. Quando REAPER mostra il suo browser FX (un dialogo che
//! cambia solo titolo: "Browse FX", "Add FX to Master Track", "Add FX to Track 3 …"), l'app:
//! 1. chiede al ponte la traccia di destinazione (`fx_target`, che la rende la selezionata);
//! 2. chiude la casella di REAPER (WM_CLOSE, come Annulla);
//! 3. mostra la finestra "casella" di Thak nello stesso punto, sopra REAPER.
//! Con Maiusc premuto, o per la catena FX di un take, resta la casella di REAPER.
//!
//! L'avviso arriva da Windows (SetWinEventHook fuori contesto: nessun codice dentro REAPER).
//! Regola dell'iterazione 5: verso le finestre di REAPER solo messaggi senza puntatori (WM_CLOSE),
//! GetWindowRect, GetWindowText, GetClassName.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};

pub const LABEL: &str = "casella";
/// Impostazione nel DB: "0" = spenta. Accesa se manca.
pub const KEY_ON: &str = "casella_fx";
/// Ultima dimensione dell'interno della finestra (fisica), "l,a". Si salva e si reimposta la stessa
/// misura interna: con quella esterna la finestra cresceva del bordo a ogni apertura.
pub const KEY_SIZE: &str = "casella_dimensione_v4";
/// Dimensione interna (logica) di partenza: quella scelta dall'utente il 02/12/2026 (970×447 a 100%).
const DEFAULT_SIZE: (f64, f64) = (970.0, 447.0);

#[derive(Default, Clone)]
pub struct Casella {
    pub on: Arc<AtomicBool>,
    /// Finestra in primo piano prima dell'apertura (REAPER), da riattivare alla chiusura.
    pub prev_fg: Arc<std::sync::Mutex<isize>>,
}

/// Titolo del browser FX di REAPER? In inglese, o nella lingua del language pack in uso: le due
/// frasi tradotte le scrive il ponte in `fx-titoli` (riga 1 "Browse FX", riga 2 "Add FX to: ").
pub fn is_fx_browser_title(t: &str) -> bool {
    is_title_in(t, "Browse FX", "Add FX to: ")
        || std::fs::read_to_string(crate::bridge::ipc_dir().join("fx-titoli"))
            .is_ok_and(|s| {
                let mut l = s.lines();
                matches!((l.next(), l.next()), (Some(b), Some(a)) if is_title_in(t, b, a))
            })
}

/// "Add FX to: " diventa il prefisso "Add FX to" (il titolo vero è "Add FX to Track 3 …").
fn is_title_in(t: &str, browse: &str, add_to: &str) -> bool {
    let add = add_to.trim_end_matches([':', ' ']);
    t == browse || (!add.is_empty() && t.starts_with(add))
}

#[derive(serde::Serialize, Clone)]
pub struct Open {
    pub track_name: Option<String>,
}

fn window(app: &tauri::AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Some(w);
    }
    tauri::WebviewWindowBuilder::new(app, LABEL, tauri::WebviewUrl::App("index.html".into()))
        .title("Thak Library")
        .visible(false)
        .skip_taskbar(true)
        .resizable(true)
        // ridotta a icona non si rivedeva più (show la riapre ridotta): niente riduci né ingrandisci
        .minimizable(false)
        .maximizable(false)
        .inner_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1)
        .min_inner_size(620.0, 400.0)
        .disable_drag_drop_handler()
        .build()
        .map_err(|e| eprintln!("Thak Library: finestra della casella non creata: {e}"))
        .ok()
}

/// Crea la finestra in anticipo (nascosta), così alla prima casella compare subito.
pub fn prepare(app: &tauri::AppHandle) {
    let _ = window(app);
}

fn saved_size(app: &tauri::AppHandle) -> Option<(i32, i32)> {
    let st = app.try_state::<crate::AppState>()?;
    let v = crate::index::db::get_setting(&st.db.lock().unwrap(), KEY_SIZE)?;
    let (a, b) = v.split_once(',')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// Nasconde la finestra, ne ricorda la dimensione e riattiva REAPER.
pub fn hide(app: &tauri::AppHandle) {
    let Some(w) = app.get_webview_window(LABEL) else { return };
    if !w.is_visible().unwrap_or(false) {
        return;
    }
    if let (Ok(s), Some(st)) = (w.inner_size(), app.try_state::<crate::AppState>()) {
        let _ = crate::index::db::set_setting(&st.db.lock().unwrap(), KEY_SIZE, &format!("{},{}", s.width, s.height));
    }
    let _ = w.hide();
    if let Some(c) = app.try_state::<crate::AppState>().map(|s| s.casella.clone()) {
        let h = *c.prev_fg.lock().unwrap();
        crate::forms::win::restore(h);
    }
}

#[cfg(windows)]
pub fn start(app: tauri::AppHandle, c: Casella) {
    let _ = APP.set((app.clone(), c));
    // finestra pronta in anticipo, ma non durante l'avvio (WebView2 rifiuta creazioni contemporanee)
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        prepare(&app);
    });
    std::thread::spawn(|| unsafe {
        use windows_sys::Win32::UI::Accessibility::SetWinEventHook;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW, GetMessageW, MSG, TranslateMessage,
            WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
        };
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        // il titolo può arrivare dopo la comparsa: anche il cambio di nome conta
        SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, std::ptr::null_mut(), Some(win::on_event), 0, 0, flags);
        SetWinEventHook(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, std::ptr::null_mut(), Some(win::on_event), 0, 0, flags);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

#[cfg(not(windows))]
pub fn start(_: tauri::AppHandle, _: Casella) {}

#[cfg(windows)]
static APP: std::sync::OnceLock<(tauri::AppHandle, Casella)> = std::sync::OnceLock::new();

/// Una casella intercettata: decide, chiude quella di REAPER e mostra Thak. Fuori dal thread
/// dell'avviso (il ponte risponde in decine di ms).
#[cfg(windows)]
fn intercept(app: &tauri::AppHandle, c: &Casella, dialog: isize, title: String) {
    let Some(st) = app.try_state::<crate::AppState>() else { return };
    let r = st.queue.call("fx_target", serde_json::json!({ "title": title }), Duration::from_secs(2));
    let data = match r {
        Ok(r) if r.resp["ok"] == true => r.resp["data"].clone(),
        // ponte assente o vecchio: resta la casella di REAPER
        _ => return,
    };
    if data["kind"] == "take" {
        return;
    }
    let rect = win::rect(dialog);
    let owner = win::owner(dialog);
    win::close(dialog);
    let Some(w) = window(app) else { return };
    let track_name = data["track_name"].as_str().map(String::from);
    let _ = w.set_title(&match &track_name {
        Some(n) => format!("Aggiungi FX a {n} · Thak Library"),
        None => "Thak Library".into(),
    });
    // dimensione interna: l'ultima usata, altrimenti quella di partenza; centrata sulla casella
    let scale = w.scale_factor().unwrap_or(1.0);
    let default = ((DEFAULT_SIZE.0 * scale) as i32, (DEFAULT_SIZE.1 * scale) as i32);
    let (ww, wh) = saved_size(app).unwrap_or(default);
    let (cx, cy) = ((rect.0 + rect.2) / 2, (rect.1 + rect.3) / 2);
    let (x, y) = win::clamp_to_work_area(cx - ww / 2, cy - wh / 2, ww, wh, cx, cy);
    let h = w.hwnd().map(|h| h.0 as isize).unwrap_or(0);
    *c.prev_fg.lock().unwrap() = crate::forms::win::foreground();
    win::set_owner(h, owner); // sopra REAPER e ridotta a icona con lui, senza stare sopra a tutto
    if w.is_minimized().unwrap_or(false) {
        let _ = w.unminimize(); // prima di posizionarla: il ripristino rimette la posizione vecchia
    }
    let _ = w.set_size(tauri::PhysicalSize::new(ww as u32, wh as u32));
    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    let _ = w.emit_to(LABEL, "casella-open", Open { track_name });
    let _ = w.show();
    win::force_foreground(h);
    let _ = w.set_focus();
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::sync::Mutex;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GW_OWNER, GWLP_HWNDPARENT, GetClassNameW, GetForegroundWindow, GetWindow,
        GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, OBJID_WINDOW, PostMessageW,
        SetForegroundWindow, SetWindowLongPtrW, WM_CLOSE,
    };

    fn text(h: HWND) -> String {
        let mut b = [0u16; 256];
        let n = unsafe { GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32) };
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    }

    fn class(h: HWND) -> String {
        let mut b = [0u16; 64];
        let n = unsafe { GetClassNameW(h, b.as_mut_ptr(), b.len() as i32) };
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    }

    /// PID di REAPER, riletti al massimo ogni 3 s.
    static PIDS: Mutex<(Vec<u32>, Option<Instant>)> = Mutex::new((Vec::new(), None));
    /// Ultima casella intercettata: SHOW e NAMECHANGE arrivano a coppie.
    static LAST: Mutex<(isize, Option<Instant>)> = Mutex::new((0, None));
    static BUSY: AtomicBool = AtomicBool::new(false);

    fn is_reaper(pid: u32) -> bool {
        let mut p = PIDS.lock().unwrap();
        let stale = p.1.is_none_or(|t| t.elapsed() > Duration::from_secs(3));
        if stale || (!p.0.contains(&pid) && p.1.is_some_and(|t| t.elapsed() > Duration::from_millis(500))) {
            *p = (crate::capture::reaper_main_pids(), Some(Instant::now()));
        }
        p.0.contains(&pid)
    }

    pub unsafe extern "system" fn on_event(
        _: HWINEVENTHOOK,
        _event: u32,
        hwnd: HWND,
        id_object: i32,
        id_child: i32,
        _: u32,
        _: u32,
    ) {
        if hwnd.is_null() || id_object != OBJID_WINDOW || id_child != 0 {
            return;
        }
        let Some((app, c)) = APP.get() else { return };
        if !c.on.load(Ordering::Relaxed) {
            return;
        }
        if unsafe { IsWindowVisible(hwnd) } == 0 || class(hwnd) != "#32770" {
            return;
        }
        let title = text(hwnd);
        if !is_fx_browser_title(&title) {
            return;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if !is_reaper(pid) {
            return;
        }
        // Maiusc: la casella di REAPER, per i plugin non ancora nell'indice
        if (unsafe { GetAsyncKeyState(VK_SHIFT as i32) } as u16 & 0x8000) != 0 {
            return;
        }
        {
            let mut l = LAST.lock().unwrap();
            if l.0 == hwnd as isize && l.1.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
                return;
            }
            *l = (hwnd as isize, Some(Instant::now()));
        }
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        let (app, c, h) = (app.clone(), c.clone(), hwnd as isize);
        std::thread::spawn(move || {
            intercept(&app, &c, h, title);
            BUSY.store(false, Ordering::SeqCst);
        });
    }

    pub fn rect(h: isize) -> (i32, i32, i32, i32) {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetWindowRect(h as HWND, &mut r) };
        (r.left, r.top, r.right, r.bottom)
    }

    pub fn owner(h: isize) -> isize {
        unsafe { GetWindow(h as HWND, GW_OWNER) as isize }
    }

    pub fn close(h: isize) {
        unsafe { PostMessageW(h as HWND, WM_CLOSE, 0, 0) };
    }

    /// Proprietario della nostra finestra (si cambia la nostra, non quella di REAPER).
    pub fn set_owner(h: isize, owner: isize) {
        if h != 0 && owner != 0 {
            unsafe { SetWindowLongPtrW(h as HWND, GWLP_HWNDPARENT, owner) };
        }
    }

    /// La casella si apre con un clic in REAPER, non con un nostro tasto: Windows non ci darebbe il
    /// primo piano. Agganciando per un momento l'input del thread in primo piano sì.
    pub fn force_foreground(h: isize) {
        if h == 0 {
            return;
        }
        unsafe {
            let fg = GetForegroundWindow();
            let fg_tid = GetWindowThreadProcessId(fg, std::ptr::null_mut());
            let me = GetCurrentThreadId();
            let attached = fg_tid != 0 && fg_tid != me && AttachThreadInput(me, fg_tid, 1) != 0;
            BringWindowToTop(h as HWND);
            SetForegroundWindow(h as HWND);
            if attached {
                AttachThreadInput(me, fg_tid, 0);
            }
        }
    }

    /// Posizione dentro l'area di lavoro del monitor della casella.
    pub fn clamp_to_work_area(x: i32, y: i32, w: i32, h: i32, cx: i32, cy: i32) -> (i32, i32) {
        unsafe {
            let m = MonitorFromPoint(POINT { x: cx, y: cy }, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(m, &mut mi) == 0 {
                return (x, y);
            }
            let a = mi.rcWork;
            (x.min(a.right - w).max(a.left), y.min(a.bottom - h).max(a.top))
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn titoli_della_casella() {
        use super::is_fx_browser_title as t;
        assert!(t("Browse FX"));
        assert!(t("Add FX to Master Track"));
        assert!(t("Add FX to Track 3 \"Basso\""));
        assert!(!t("FX: Track 1"));
        // lingua del language pack: le frasi tradotte arrivano dal ponte
        assert!(super::is_title_in("Sfoglia FX", "Sfoglia FX", "Aggiungi FX a: "));
        assert!(super::is_title_in("Aggiungi FX a Traccia 3", "Sfoglia FX", "Aggiungi FX a: "));
        assert!(!super::is_title_in("Mixer", "Sfoglia FX", ": "));
        assert!(!t("Thak Library"));
    }
}
