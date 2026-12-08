//! Ingresso MIDI (descrizione §6.3, iterazione 10): tutte le porte in ingresso, riaperte quando
//! un dispositivo si collega dopo l'avvio. Un messaggio diventa un codice (`nota:1:60`,
//! `cc:1:20`, `pc:1:5`, canali da 1 a 16) che si cerca nelle mappature con sorgente `midi`.
//! Si reagisce solo all'attacco: note-on con velocità > 0, CC con valore > 0, Program Change.

use midir::{MidiInput, MidiInputConnection};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Codice di un messaggio MIDI, o `None` se non è un attacco (note-off, CC a 0, clock…).
pub fn parse(msg: &[u8]) -> Option<String> {
    let (&status, rest) = msg.split_first()?;
    let ch = (status & 0x0F) + 1;
    match (status & 0xF0, rest) {
        (0x90, [n, v, ..]) if *v > 0 => Some(format!("nota:{ch}:{n}")),
        (0xB0, [n, v, ..]) if *v > 0 => Some(format!("cc:{ch}:{n}")),
        (0xC0, [p, ..]) => Some(format!("pc:{ch}:{p}")),
        _ => None,
    }
}

/// Scompone un codice (`nota:1:60`) in tipo, canale e numero; `None` se non valido.
pub fn parse_code(code: &str) -> Option<(&str, u8, u8)> {
    let mut it = code.split(':');
    let kind = it.next().filter(|k| matches!(*k, "nota" | "cc" | "pc"))?;
    let ch: u8 = it.next()?.parse().ok().filter(|c| (1..=16).contains(c))?;
    let n: u8 = it.next()?.parse().ok().filter(|n| *n <= 127)?;
    it.next().is_none().then_some((kind, ch, n))
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PortStatus {
    pub nome: String,
    pub aperta: bool,
    pub errore: Option<String>,
}

type Handler = Arc<dyn Fn(String, String) + Send + Sync>;

#[derive(Default)]
struct Inner {
    conns: HashMap<String, MidiInputConnection<()>>,
    errors: HashMap<String, String>,
    ports: Vec<String>,
}

/// Ingressi MIDI aperti. Il gestore riceve (porta, codice) sul thread di midir.
#[derive(Clone)]
pub struct Midi {
    inner: Arc<Mutex<Inner>>,
}

impl Midi {
    /// Apre tutte le porte e ricontrolla ogni 3 s (dispositivi collegati o scollegati).
    pub fn start(handler: impl Fn(String, String) + Send + Sync + 'static) -> Self {
        let me = Midi { inner: Arc::default() };
        let h: Handler = Arc::new(handler);
        let m2 = me.clone();
        std::thread::spawn(move || loop {
            m2.refresh(&h);
            std::thread::sleep(Duration::from_secs(3));
        });
        me
    }

    fn refresh(&self, h: &Handler) {
        let Ok(probe) = MidiInput::new("thak-library") else { return };
        let ports = probe.ports();
        let names: Vec<String> = ports.iter().map(|p| probe.port_name(p).unwrap_or_default()).collect();
        let mut inner = self.inner.lock().unwrap();
        // porte sparite: si chiude la connessione
        inner.conns.retain(|n, _| names.contains(n));
        inner.errors.retain(|n, _| names.contains(n));
        for (p, name) in ports.iter().zip(&names) {
            if inner.conns.contains_key(name) || inner.errors.contains_key(name) {
                continue;
            }
            let Ok(mi) = MidiInput::new("thak-library") else { continue };
            let (h2, n2) = (h.clone(), name.clone());
            match mi.connect(p, "thak-library-in", move |_, msg, _| {
                if let Some(code) = parse(msg) {
                    h2(n2.clone(), code);
                }
            }, ()) {
                Ok(c) => {
                    inner.conns.insert(name.clone(), c);
                }
                Err(e) => {
                    // di solito la porta è tenuta in esclusiva da un altro programma
                    inner.errors.insert(name.clone(), format!("non apribile: {e} (forse è in uso esclusivo da un altro programma)"));
                }
            }
        }
        inner.ports = names;
    }

    /// Riprova anche le porte che avevano dato errore (pulsante "Ricollega").
    pub fn retry(&self) {
        self.inner.lock().unwrap().errors.clear();
    }

    pub fn status(&self) -> Vec<PortStatus> {
        let inner = self.inner.lock().unwrap();
        inner
            .ports
            .iter()
            .map(|n| PortStatus { nome: n.clone(), aperta: inner.conns.contains_key(n), errore: inner.errors.get(n).cloned() })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codici_dei_messaggi() {
        assert_eq!(parse(&[0x90, 60, 100]).as_deref(), Some("nota:1:60"));
        assert_eq!(parse(&[0x99, 36, 1]).as_deref(), Some("nota:10:36"));
        assert_eq!(parse(&[0x90, 60, 0]), None, "note-on a velocità 0 = note-off");
        assert_eq!(parse(&[0x80, 60, 64]), None, "note-off");
        assert_eq!(parse(&[0xB0, 20, 127]).as_deref(), Some("cc:1:20"));
        assert_eq!(parse(&[0xB0, 20, 0]), None, "rilascio del pulsante");
        assert_eq!(parse(&[0xC2, 5]).as_deref(), Some("pc:3:5"));
        assert_eq!(parse(&[0xF8]), None, "clock");
        assert_eq!(parse(&[]), None);
    }

    #[test]
    fn codici_validi() {
        assert_eq!(parse_code("nota:1:60"), Some(("nota", 1, 60)));
        assert_eq!(parse_code("pc:16:127"), Some(("pc", 16, 127)));
        assert_eq!(parse_code("nota:0:60"), None);
        assert_eq!(parse_code("cc:1:128"), None);
        assert_eq!(parse_code("tasto:1:2"), None);
        assert_eq!(parse_code("nota:1:60:3"), None);
    }
}
