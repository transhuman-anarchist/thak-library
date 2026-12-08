//! API Windows per la cattura delle copertine: finestre dei processi di REAPER, PrintWindow,
//! chiusura dei dialoghi.
//!
//! Regola (incidente dell'iterazione 5): a finestre di altri processi si mandano solo messaggi
//! senza puntatori. Qui: `WM_CLOSE` (nessun argomento). `PrintWindow` è un'API di sistema
//! pensata per questo uso (passa un HDC, cioè un handle GDI, non memoria del processo).

use super::{Kid, Rect};
use std::collections::HashSet;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
};
use windows_sys::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetClientRect, GetParent, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, PostMessageW, WM_CLOSE,
};

/// PW_RENDERFULLCONTENT: fa disegnare anche le GUI in Direct3D/OpenGL (Windows 8.1+).
const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = 2;

/// Processi di REAPER: `reaper.exe` e i processi ponte dei plugin (`reaper_host32.exe`,
/// `reaper_host64.exe`, …). Restituisce (pid, è il processo principale).
pub fn reaper_processes() -> Vec<(u32, bool)> {
    let mut out = vec![];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase();
            if name == "reaper.exe" {
                out.push((e.th32ProcessID, true));
            } else if name.starts_with("reaper_host") {
                out.push((e.th32ProcessID, false));
            }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

pub fn reaper_running() -> bool {
    reaper_processes().iter().any(|p| p.1)
}

fn text(h: HWND) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

fn class(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetClassNameW(h, b.as_mut_ptr(), b.len() as i32) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

fn rect(h: HWND) -> Rect {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetWindowRect(h, &mut r) };
    Rect { l: r.left, t: r.top, r: r.right, b: r.bottom }
}

/// Una finestra di primo livello visibile di un processo di REAPER.
#[derive(Clone, Debug)]
pub struct Top {
    pub hwnd: isize,
    pub title: String,
    pub class: String,
    pub main_process: bool,
}

unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> i32 {
    unsafe { (*(l as *mut Vec<isize>)).push(h as isize) };
    1
}

/// Finestre di primo livello visibili dei processi di REAPER.
pub fn top_windows() -> Vec<Top> {
    let procs = reaper_processes();
    let mut all: Vec<isize> = vec![];
    unsafe { EnumWindows(Some(collect), &mut all as *mut _ as LPARAM) };
    all.into_iter()
        .filter_map(|h| {
            let hw = h as HWND;
            if unsafe { IsWindowVisible(hw) } == 0 {
                return None;
            }
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(hw, &mut pid) };
            let p = procs.iter().find(|p| p.0 == pid)?;
            Some(Top { hwnd: h, title: text(hw), class: class(hw), main_process: p.1 })
        })
        .collect()
}

pub fn handles(tops: &[Top]) -> HashSet<isize> {
    tops.iter().map(|t| t.hwnd).collect()
}

pub fn is_window(h: isize) -> bool {
    unsafe { IsWindow(h as HWND) != 0 }
}

/// Chiude una finestra (dialogo di licenza, avviso): solo `WM_CLOSE`, senza argomenti.
pub fn close(h: isize) {
    unsafe { PostMessageW(h as HWND, WM_CLOSE, 0, 0) };
}

/// Rettangolo della finestra, area client (in coordinate dello schermo) e figli visibili.
pub fn layout(h: isize) -> (Rect, Rect, Vec<Kid>) {
    let hw = h as HWND;
    let win = rect(hw);
    let mut c = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut origin = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    unsafe {
        GetClientRect(hw, &mut c);
        ClientToScreen(hw, &mut origin);
    }
    let client = Rect { l: origin.x, t: origin.y, r: origin.x + c.right, b: origin.y + c.bottom };
    let mut all: Vec<isize> = vec![];
    unsafe { EnumChildWindows(hw, Some(collect), &mut all as *mut _ as LPARAM) };
    let kids = all
        .into_iter()
        .filter(|&k| unsafe { IsWindowVisible(k as HWND) } != 0)
        .map(|k| Kid { hwnd: k, parent: unsafe { GetParent(k as HWND) } as isize, class: class(k as HWND), rect: rect(k as HWND) })
        .collect();
    (win, client, kids)
}

/// Pixel dello schermo nel rettangolo `r`, in BGRA, con la finestra portata in primo piano per un
/// momento (sempre in cima, senza attivarla) e poi rimessa com'era. Serve per le GUI che
/// PrintWindow vede vuote (FabFilter disegna fuori dal circuito di WM_PRINT).
pub fn screen_grab(h: isize, r: Rect) -> Option<(u32, u32, Vec<u8>)> {
    use windows_sys::Win32::Graphics::Gdi::{BitBlt, SRCCOPY};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos,
    };
    let (w, hgt) = (r.r - r.l, r.b - r.t);
    if w <= 0 || hgt <= 0 || w > 8000 || hgt > 8000 {
        return None;
    }
    let hw = h as HWND;
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    unsafe {
        SetWindowPos(hw, HWND_TOPMOST, 0, 0, 0, 0, flags | SWP_SHOWWINDOW);
        std::thread::sleep(std::time::Duration::from_millis(500)); // il tempo di ridisegnarsi sopra gli altri
        let screen = GetDC(std::ptr::null_mut());
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, hgt);
        let old = SelectObject(mem, bmp);
        let ok = BitBlt(mem, 0, 0, w, hgt, screen, r.l, r.t, SRCCOPY) != 0;
        SetWindowPos(hw, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -hgt,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut buf = vec![0u8; (w * hgt * 4) as usize];
        SelectObject(mem, old);
        let lines = GetDIBits(mem, bmp, 0, hgt as u32, buf.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
        (ok && lines == hgt).then_some((w as u32, hgt as u32, buf))
    }
}

/// Immagine dell'intera finestra con PrintWindow, in BGRA dall'alto in basso.
pub fn print_window(h: isize) -> Option<(u32, u32, Vec<u8>)> {
    let hw = h as HWND;
    let r = rect(hw);
    let (w, hgt) = (r.r - r.l, r.b - r.t);
    if w <= 0 || hgt <= 0 || w > 8000 || hgt > 8000 {
        return None;
    }
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, hgt);
        let old = SelectObject(mem, bmp);
        let ok = PrintWindow(hw, mem, PW_RENDERFULLCONTENT) != 0;
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -hgt, // dall'alto in basso
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut buf = vec![0u8; (w * hgt * 4) as usize];
        SelectObject(mem, old);
        let lines = GetDIBits(mem, bmp, 0, hgt as u32, buf.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
        (ok && lines == hgt).then_some((w as u32, hgt as u32, buf))
    }
}
