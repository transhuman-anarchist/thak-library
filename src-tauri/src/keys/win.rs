//! API Windows per i tasti: layout di tastiera, finestra in primo piano, campo di testo attivo.

use super::{Combo, Layout, code_of_fixed_vk, code_of_scancode, fixed_vk, scancode};
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MAPVK_VK_TO_VSC_EX, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW, VkKeyScanExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId};

pub type Hkl = windows_sys::Win32::UI::Input::KeyboardAndMouse::HKL;

/// Layout di tastiera di un thread (0 = quello corrente).
pub struct WinLayout(pub Hkl);

impl WinLayout {
    pub fn current() -> Self {
        WinLayout(unsafe { GetKeyboardLayout(0) })
    }
    pub fn of_thread(tid: u32) -> Self {
        WinLayout(unsafe { GetKeyboardLayout(tid) })
    }

    /// Virtual-key da registrare per un codice fisico su questo layout.
    pub fn code_to_vk(&self, code: &str) -> Option<u32> {
        if let Some(vk) = fixed_vk(code) {
            return Some(vk);
        }
        let (sc, ext) = scancode(code)?;
        let sc = if ext { 0xE000 | sc as u32 } else { sc as u32 };
        let vk = unsafe { MapVirtualKeyExW(sc, MAPVK_VSC_TO_VK_EX, self.0) };
        (vk != 0).then_some(vk)
    }
}

impl Layout for WinLayout {
    fn char_to_combo(&self, ch: char) -> Option<Combo> {
        let mut buf = [0u16; 2];
        let enc = ch.encode_utf16(&mut buf);
        if enc.len() != 1 {
            return None;
        }
        let r = unsafe { VkKeyScanExW(enc[0], self.0) };
        if r == -1 {
            return None;
        }
        let (vk, state) = ((r as u16 & 0xFF) as u32, (r as u16 >> 8) as u8);
        let mut c = Combo::new(&self.vk_to_code(vk)?);
        c.shift = state & 1 != 0;
        c.ctrl = state & 2 != 0;
        c.alt = state & 4 != 0;
        Some(c)
    }

    fn vk_to_code(&self, vk: u32) -> Option<String> {
        if let Some(c) = code_of_fixed_vk(vk) {
            return Some(c.to_string());
        }
        let sc = unsafe { MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC_EX, self.0) };
        if sc == 0 {
            return None;
        }
        let ext = sc & 0xFF00 == 0xE000;
        code_of_scancode((sc & 0xFF) as u16, ext).map(str::to_string)
    }
}

/// Finestra in primo piano: processo, thread e classe del controllo con il fuoco.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Foreground {
    pub pid: u32,
    pub tid: u32,
    /// Nome dell'eseguibile in minuscolo (`reaper.exe`).
    pub exe: String,
    /// Classe della finestra con il fuoco (`Edit` per i campi di testo).
    pub focus_class: String,
}

impl Foreground {
    /// Il fuoco è in un campo di testo: i tasti senza Ctrl o Alt devono scrivere.
    pub fn typing(&self) -> bool {
        let c = self.focus_class.to_ascii_lowercase();
        c == "edit" || c.starts_with("richedit") || c == "combobox"
    }
}

pub fn foreground() -> Foreground {
    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.is_null() {
            return Foreground::default();
        }
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(hwnd, &mut pid);
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        let focus_class = if GetGUIThreadInfo(tid, &mut info) != 0 && !info.hwndFocus.is_null() {
            class_name(info.hwndFocus)
        } else {
            String::new()
        };
        Foreground { pid, tid, exe: exe_name(pid), focus_class }
    }
}

unsafe fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn exe_name(pid: u32) -> String {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().unwrap_or_default().to_ascii_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codici_fisici_e_virtual_key() {
        let l = WinLayout::current();
        // lettere e cifre hanno lo stesso virtual-key su ogni layout QWERTY
        assert_eq!(l.code_to_vk("KeyQ"), Some(0x51));
        assert_eq!(l.code_to_vk("Digit1"), Some(0x31));
        assert_eq!(l.code_to_vk("F5"), Some(0x74));
        assert_eq!(l.code_to_vk("Numpad3"), Some(0x63));
        assert_eq!(l.vk_to_code(0x51).as_deref(), Some("KeyQ"));
        assert_eq!(l.vk_to_code(0x26).as_deref(), Some("ArrowUp"));
        // ogni tasto con testo fa andata e ritorno codice -> VK -> codice sul layout corrente
        for (code, _, _) in super::super::CODES {
            if fixed_vk(code).is_some() {
                continue;
            }
            if let Some(vk) = l.code_to_vk(code) {
                assert_eq!(l.vk_to_code(vk).as_deref(), Some(*code), "andata e ritorno di {code}");
            }
        }
    }

    #[test]
    fn caratteri_sul_layout_corrente() {
        let l = WinLayout::current();
        let a = l.char_to_combo('a').unwrap();
        assert_eq!(a.to_string(), "KeyA");
        assert_eq!(l.char_to_combo('A').unwrap().to_string(), "Shift+KeyA");
        assert_eq!(l.char_to_combo('!').unwrap().to_string(), "Shift+Digit1");
    }
}
