//! Scorciatoie globali (descrizione §6.3), su un thread dedicato con la sua coda di messaggi.
//!
//! Le combinazioni si registrano con `RegisterHotKey` **solo mentre REAPER è in primo piano**
//! e si tolgono appena passa in primo piano un'altra finestra: così un editor di testo, il
//! browser o la chat ricevono i tasti normalmente. Il cambio di finestra arriva da
//! `SetWinEventHook` (più un controllo ogni 250 ms di riserva).
//!
//! Con Thak Library in primo piano non si registra nulla: i tasti li gestisce la finestra
//! stessa (così i campi di ricerca restano scrivibili). In REAPER, se il fuoco è in un campo di
//! testo (nome della traccia, filtro del browser FX…), restano attive solo le combinazioni con
//! Ctrl o Alt, che non scrivono testo.

use super::Combo;
use super::win::{Foreground, WinLayout, foreground};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW,
    SetTimer, WINEVENT_OUTOFCONTEXT, WM_APP, WM_HOTKEY, WM_TIMER,
};

const WM_RELOAD: u32 = WM_APP + 1;
const REAPER_EXE: &str = "reaper.exe";

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Status {
    /// Le scorciatoie sono registrate (REAPER in primo piano).
    pub active: bool,
    pub foreground: String,
    /// In REAPER il fuoco è in un campo di testo: attive solo le combinazioni con Ctrl o Alt.
    pub typing: bool,
    pub registered: Vec<String>,
    /// Combinazioni che Windows ha rifiutato (già prese da un altro programma o riservate).
    pub failed: Vec<String>,
    /// Ultima pressione ricevuta, per la diagnostica.
    pub last: Option<String>,
}

struct Shared {
    combos: Vec<Combo>,
    status: Status,
}

#[derive(Clone)]
pub struct Hotkeys {
    tid: u32,
    shared: Arc<Mutex<Shared>>,
}

struct Worker {
    shared: Arc<Mutex<Shared>>,
    on_key: Box<dyn Fn(String)>,
    /// id della scorciatoia → (combinazione, virtual-key)
    registered: HashMap<i32, (String, u32)>,
    next_id: i32,
    own_pid: u32,
    last_fg: Foreground,
}

thread_local! {
    static WORKER: RefCell<Option<Worker>> = const { RefCell::new(None) };
}

impl Hotkeys {
    pub fn start(on_key: impl Fn(String) + Send + 'static) -> Self {
        let shared = Arc::new(Mutex::new(Shared { combos: vec![], status: Status::default() }));
        let (tx, rx) = mpsc::channel();
        let sh = shared.clone();
        std::thread::Builder::new()
            .name("thak-hotkeys".into())
            .spawn(move || unsafe {
                let mut msg: MSG = std::mem::zeroed();
                PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE); // crea la coda
                let _ = tx.send(GetCurrentThreadId());
                WORKER.with(|w| {
                    *w.borrow_mut() = Some(Worker {
                        shared: sh,
                        on_key: Box::new(on_key),
                        registered: HashMap::new(),
                        next_id: 1,
                        own_pid: std::process::id(),
                        last_fg: Foreground::default(),
                    })
                });
                SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, std::ptr::null_mut(), Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
                SetWinEventHook(EVENT_OBJECT_FOCUS, EVENT_OBJECT_FOCUS, std::ptr::null_mut(), Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
                SetTimer(std::ptr::null_mut(), 0, 250, None);
                reevaluate(true);
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    match msg.message {
                        WM_HOTKEY => fire(msg.wParam as i32),
                        WM_RELOAD => reevaluate(true),
                        WM_TIMER => reevaluate(false),
                        _ => {}
                    }
                }
            })
            .expect("thread delle scorciatoie non avviato");
        Hotkeys { tid: rx.recv().unwrap_or(0), shared }
    }

    /// Sostituisce le combinazioni mappate (forma canonica, vedi `Combo`).
    pub fn set(&self, combos: &[String]) {
        self.shared.lock().unwrap().combos = combos.iter().filter_map(|c| Combo::parse(c)).collect();
        unsafe { PostThreadMessageW(self.tid, WM_RELOAD, 0, 0) };
    }

    pub fn status(&self) -> Status {
        self.shared.lock().unwrap().status.clone()
    }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    reevaluate(false);
}

fn fire(id: i32) {
    WORKER.with(|w| {
        if let Some(w) = w.borrow().as_ref() {
            if let Some((combo, _)) = w.registered.get(&id) {
                w.shared.lock().unwrap().status.last = Some(combo.clone());
                (w.on_key)(combo.clone());
            }
        }
    });
}

/// Allinea le scorciatoie registrate alla finestra in primo piano. `force`: anche se la finestra
/// non è cambiata (mappature nuove).
fn reevaluate(force: bool) {
    WORKER.with(|w| {
        let mut b = w.borrow_mut();
        let Some(w) = b.as_mut() else { return };
        let fg = foreground();
        if !force && fg == w.last_fg {
            return;
        }
        let reaper = fg.exe == REAPER_EXE && fg.pid != w.own_pid;
        let typing = reaper && fg.typing();
        let layout = WinLayout::of_thread(fg.tid);
        let combos = w.shared.lock().unwrap().combos.clone();

        // combinazione → (modificatori, virtual-key) che devono essere registrate adesso
        let mut want: HashMap<String, (u32, u32)> = HashMap::new();
        let mut failed = vec![];
        if reaper {
            for c in combos.iter().filter(|c| !typing || c.is_command()) {
                let Some(vk) = layout.code_to_vk(&c.code) else {
                    failed.push(c.to_string());
                    continue;
                };
                let mods = MOD_NOREPEAT
                    | if c.ctrl { MOD_CONTROL } else { 0 }
                    | if c.alt { MOD_ALT } else { 0 }
                    | if c.shift { MOD_SHIFT } else { 0 };
                want.insert(c.to_string(), (mods, vk));
            }
        }
        // togli quelle non più volute (o con un virtual-key diverso: layout cambiato)
        let stale: Vec<i32> = w
            .registered
            .iter()
            .filter(|(_, (c, vk))| want.get(c).is_none_or(|(_, v)| v != vk))
            .map(|(id, _)| *id)
            .collect();
        for id in stale {
            unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
            w.registered.remove(&id);
        }
        for (c, (mods, vk)) in want {
            if w.registered.values().any(|(r, _)| *r == c) {
                continue;
            }
            let id = w.next_id;
            w.next_id += 1;
            if unsafe { RegisterHotKey(std::ptr::null_mut(), id, mods, vk) } != 0 {
                w.registered.insert(id, (c, vk));
            } else {
                failed.push(c);
            }
        }
        let mut registered: Vec<String> = w.registered.values().map(|(c, _)| c.clone()).collect();
        registered.sort();
        failed.sort();
        let mut sh = w.shared.lock().unwrap();
        sh.status = Status {
            active: reaper,
            foreground: fg.exe.clone(),
            typing,
            registered,
            failed,
            last: sh.status.last.take(),
        };
        w.last_fg = fg;
    });
}
