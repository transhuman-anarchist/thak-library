//! Riconoscimento vocale sul PC (19/11/2026). Il telefono manda al telecomando l'audio del
//! microfono (PCM a 16 bit, 16 kHz, mono) su un WebSocket; qui lo si divide in frasi con il
//! rilevatore di voce Silero e lo si trascrive con Whisper large-v3-turbo (whisper.cpp, MIT), sulla
//! scheda video via Vulkan. Il telefono riceve il testo (`parziale` mentre parli, `finale` a frase
//! chiusa) e lo interpreta come prima: «Thak», «vai», «reset», nomi della libreria.
//!
//! Tutto in locale: i modelli stanno in `resources/voce/` (`tools/modello-whisper.mjs`), niente rete.

use serde_json::{Value, json};
use std::path::Path;
use std::sync::Mutex;
use std::sync::mpsc::Receiver;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState, WhisperVadContext, WhisperVadContextParams};

pub const SR: usize = 16_000;
/// Ogni quanto si guarda se stai parlando (256 ms).
const PASSO: usize = 4096;
/// Audio dato al rilevatore di voce a ogni passo (gli serve un po' di contesto).
const FINESTRA: usize = SR;
/// Audio tenuto da prima che la voce venga rilevata, per non tagliare la prima sillaba.
const PRIMA: usize = SR / 2;
/// Silenzio che chiude la frase.
const SILENZIO_FINE: usize = SR * 7 / 10;
/// Frase più lunga di così: si chiude comunque.
const MAX_FRASE: usize = SR * 15;
/// Meno voce di così (colpi, rumori brevi): non si trascrive.
const MIN_VOCE: usize = SR * 3 / 10;
/// Ogni quanto si manda il testo provvisorio mentre parli.
const OGNI_PARZIALE: usize = SR * 8 / 10;
/// Probabilità di voce del rilevatore oltre la quale si considera parlato.
const SOGLIA_VOCE: f32 = 0.5;

// ---------------------------------------------------------------- motore

pub struct Motore {
    _ctx: WhisperContext,
    stato: Mutex<WhisperState>,
    vad: Mutex<WhisperVadContext>,
}

/// La libreria di Vulkan c'è (la installa ogni driver video recente)? Senza, caricare Whisper
/// farebbe cadere l'app: vulkan-1.dll è caricata solo al primo uso (`build.rs`).
pub fn vulkan_presente() -> bool {
    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    Path::new(&sys).join("System32").join("vulkan-1.dll").is_file()
}

impl Motore {
    pub fn carica(whisper: &Path, vad: &Path) -> Result<Self, String> {
        if !vulkan_presente() {
            return Err("Vulkan assente su questo PC (aggiorna il driver video): uso la voce del telefono".into());
        }
        whisper_rs::install_logging_hooks(); // whisper.cpp scrive molto su stderr: lo si zittisce
        let ctx = WhisperContext::new_with_params(whisper, WhisperContextParameters::default()).map_err(|e| format!("modello Whisper: {e}"))?;
        let stato = ctx.create_state().map_err(|e| format!("stato Whisper: {e}"))?;
        let mut vp = WhisperVadContextParams::new();
        vp.set_n_threads(2);
        vp.set_use_gpu(false); // Silero è minuscolo: la CPU basta e la scheda resta a Whisper
        let vad = WhisperVadContext::new(&vad.to_string_lossy(), vp).map_err(|e| format!("modello VAD: {e}"))?;
        let m = Self { _ctx: ctx, stato: Mutex::new(stato), vad: Mutex::new(vad) };
        // la prima trascrizione sulla scheda video compila gli shader (~2,5 s): meglio adesso che sul primo comando
        let _ = m.trascrivi(&vec![0.0; SR], "");
        Ok(m)
    }

    /// C'è voce negli ultimi `PASSO` campioni di `finestra`?
    pub fn parla(&self, finestra: &[f32]) -> bool {
        let mut v = self.vad.lock().unwrap();
        if v.detect_speech(finestra).is_err() {
            return false;
        }
        let p = v.probabilities();
        let ultimi = (PASSO / 512).max(1); // Silero lavora su blocchi di 512 campioni
        p.iter().rev().take(ultimi).any(|&x| x >= SOGLIA_VOCE)
    }

    pub fn trascrivi(&self, pcm: &[f32], prompt: &str) -> Result<String, String> {
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_language(Some("it"));
        p.set_n_threads(4);
        p.set_no_timestamps(true);
        p.set_single_segment(true);
        p.set_no_context(true);
        p.set_suppress_blank(true);
        p.set_suppress_nst(true);
        p.set_temperature(0.0);
        p.set_temperature_inc(0.0); // niente ripetizioni a temperatura più alta: più veloce e meno inventato
        p.set_print_special(false);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_timestamps(false);
        if !prompt.is_empty() {
            p.set_initial_prompt(prompt);
        }
        // whisper.cpp scarta l'audio sotto il secondo: si allunga con silenzio
        let mut buf = pcm.to_vec();
        if buf.len() < SR + SR / 10 {
            buf.resize(SR + SR / 10, 0.0);
        }
        let mut st = self.stato.lock().unwrap();
        st.full(p, &buf).map_err(|e| format!("trascrizione: {e}"))?;
        let mut out = String::new();
        for i in 0..st.full_n_segments() {
            if let Some(s) = st.get_segment(i) {
                if s.no_speech_probability() > 0.6 {
                    continue;
                }
                if let Ok(t) = s.to_str_lossy() {
                    out.push_str(&t);
                }
            }
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------- frasi

#[derive(Debug, PartialEq)]
pub enum Evento {
    /// Frase in corso: audio fin qui, per il testo provvisorio.
    Parziale(Vec<f32>),
    /// Frase chiusa dal silenzio.
    Finale(Vec<f32>),
}

/// Divide il flusso del microfono in frasi. Il rilevatore di voce è passato da fuori (nei test è finto).
#[derive(Default)]
pub struct Segmentatore {
    storia: Vec<f32>,
    pendenti: Vec<f32>,
    frase: Option<Vec<f32>>,
    silenzio: usize,
    voce: usize,
    ultimo_parziale: usize,
}

impl Segmentatore {
    pub fn spingi(&mut self, pcm: &[f32], parla: &mut dyn FnMut(&[f32]) -> bool) -> Vec<Evento> {
        self.pendenti.extend_from_slice(pcm);
        let mut ev = Vec::new();
        while self.pendenti.len() >= PASSO {
            let pezzo: Vec<f32> = self.pendenti.drain(..PASSO).collect();
            self.storia.extend_from_slice(&pezzo);
            let tieni = FINESTRA.max(PRIMA + PASSO);
            if self.storia.len() > tieni {
                self.storia.drain(..self.storia.len() - tieni);
            }
            let s = parla(&self.storia[self.storia.len().saturating_sub(FINESTRA)..]);
            match self.frase.as_mut() {
                None => {
                    if s {
                        let da = self.storia.len().saturating_sub(PRIMA + PASSO);
                        let f = self.storia[da..].to_vec();
                        self.ultimo_parziale = f.len();
                        self.frase = Some(f);
                        self.silenzio = 0;
                        self.voce = PASSO;
                    }
                }
                Some(f) => {
                    f.extend_from_slice(&pezzo);
                    if s {
                        self.silenzio = 0;
                        self.voce += PASSO;
                    } else {
                        self.silenzio += PASSO;
                    }
                    if self.silenzio >= SILENZIO_FINE || f.len() >= MAX_FRASE {
                        let f = self.frase.take().unwrap();
                        if self.voce >= MIN_VOCE {
                            ev.push(Evento::Finale(f));
                        }
                    } else if f.len() - self.ultimo_parziale >= OGNI_PARZIALE {
                        self.ultimo_parziale = f.len();
                        ev.push(Evento::Parziale(f.clone()));
                    }
                }
            }
        }
        ev
    }
}

/// Solo l'ultimo evento utile di un gruppo: le frasi chiuse sempre, il parziale solo se è l'ultimo
/// e nessuna frase si è chiusa (se la trascrizione resta indietro non si accumulano parziali vecchi).
pub fn da_trascrivere(ev: Vec<Evento>) -> Vec<Evento> {
    let finali = ev.iter().any(|e| matches!(e, Evento::Finale(_)));
    let n = ev.len();
    ev.into_iter().enumerate().filter(|(i, e)| matches!(e, Evento::Finale(_)) || (!finali && *i + 1 == n)).map(|(_, e)| e).collect()
}

// ---------------------------------------------------------------- testo

/// Frasi che Whisper inventa sul rumore o sul silenzio (impara dai sottotitoli dei video).
const INVENTATE: &[&str] = &["sottotitoli", "amara.org", "grazie per la visione", "grazie a tutti", "iscriviti", "alla prossima", "musica", "applausi"];

/// Testo pulito, o `None` se è vuoto o è una frase inventata.
pub fn pulisci(t: &str) -> Option<String> {
    let mut s = String::new();
    let mut dentro = 0i32;
    for c in t.chars() {
        match c {
            '[' | '(' | '*' if dentro >= 0 => dentro += 1,
            ']' | ')' => dentro = (dentro - 1).max(0),
            _ if dentro == 0 => s.push(c),
            _ => {}
        }
    }
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if !s.chars().any(|c| c.is_alphanumeric()) {
        return None;
    }
    let l = s.to_lowercase();
    if INVENTATE.iter().any(|x| l.contains(x)) {
        return None;
    }
    Some(s)
}

/// Suggerimento iniziale per Whisper: come si scrivono i comandi e i nomi della libreria (prima i
/// preferiti e i preset di tono). Whisper ne guarda al massimo ~220 token: si resta sotto.
pub fn prompt(lib: &Value) -> String {
    let mut s = String::from("Thak, metti Pro-Q 4. Thak, apri ReaEQ della traccia 2. Thak, mostra la traccia 4. Thak, muta la traccia 3. Thak, solo traccia 5. Vai. Reset. ");
    let vuoto = Vec::new();
    let plugin = lib["plugin"].as_array().unwrap_or(&vuoto);
    let preset = lib["preset"].as_array().unwrap_or(&vuoto);
    let preferiti = plugin.iter().filter(|p| p["preferito"].as_bool() == Some(true));
    let mut nomi: Vec<&str> = Vec::new();
    for v in preset.iter().chain(preferiti).chain(plugin.iter()) {
        if let Some(n) = v["nome"].as_str() {
            let n = n.split(" (").next().unwrap_or(n).trim();
            if !n.is_empty() && !nomi.iter().any(|x| x.eq_ignore_ascii_case(n)) {
                nomi.push(n);
            }
        }
    }
    for n in nomi {
        if s.len() + n.len() + 2 > 600 {
            break;
        }
        s.push_str(n);
        s.push_str(", ");
    }
    s.trim_end_matches([',', ' ']).to_string()
}

// ---------------------------------------------------------------- sessione

/// Ciclo di una connessione: riceve l'audio, manda il testo in JSON. Finisce quando il telefono
/// chiude (il canale d'ingresso si chiude) o quando non si può più rispondere.
pub fn lavora(motore: std::sync::Arc<Motore>, prompt: String, rx: Receiver<Vec<f32>>, tx: tokio::sync::mpsc::UnboundedSender<String>) {
    let mut seg = Segmentatore::default();
    while let Ok(primo) = rx.recv() {
        let mut buf = primo;
        while let Ok(altro) = rx.try_recv() {
            buf.extend(altro);
        }
        let ev = seg.spingi(&buf, &mut |f| motore.parla(f));
        for e in da_trascrivere(ev) {
            let (tipo, pcm) = match &e {
                Evento::Parziale(p) => ("parziale", p),
                Evento::Finale(p) => ("finale", p),
            };
            let t0 = std::time::Instant::now();
            let msg = match motore.trascrivi(pcm, &prompt) {
                Ok(t) => match pulisci(&t) {
                    Some(t) => json!({ "tipo": tipo, "testo": t, "ms": t0.elapsed().as_millis() as u64, "audio_ms": pcm.len() * 1000 / SR }),
                    None if tipo == "finale" => json!({ "tipo": "finale", "testo": "" }),
                    None => continue,
                },
                Err(e) => json!({ "tipo": "errore", "errore": e }),
            };
            if tx.send(msg.to_string()).is_err() {
                return;
            }
        }
    }
}

/// PCM a 16 bit little endian → campioni in [-1, 1].
pub fn da_i16(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audio finto: il "rilevatore" guarda se l'ultimo blocco è diverso da zero.
    fn finto(f: &[f32]) -> bool {
        f[f.len() - PASSO..].iter().any(|&x| x != 0.0)
    }

    #[test]
    fn frase_tra_due_silenzi() {
        let mut s = Segmentatore::default();
        let mut ev = s.spingi(&vec![0.0; SR], &mut finto);
        assert!(ev.is_empty());
        ev = s.spingi(&vec![0.3; 2 * SR], &mut finto); // 2 s di voce
        assert!(ev.iter().all(|e| matches!(e, Evento::Parziale(_))) && !ev.is_empty());
        ev = s.spingi(&vec![0.0; SR], &mut finto);
        let finali: Vec<_> = ev.iter().filter_map(|e| if let Evento::Finale(p) = e { Some(p.len()) } else { None }).collect();
        assert_eq!(finali.len(), 1);
        // contiene la voce, il pezzo di prima e il silenzio di chiusura
        assert!(finali[0] >= 2 * SR + SILENZIO_FINE && finali[0] <= 2 * SR + PRIMA + SR + PASSO, "{}", finali[0]);
    }

    #[test]
    fn colpo_breve_ignorato() {
        let mut s = Segmentatore::default();
        let mut audio = vec![0.0; 4 * PASSO]; // allineato ai passi: il colpo cade in un passo solo
        audio.extend(vec![0.5; PASSO]);
        audio.extend(vec![0.0; 2 * SR]);
        assert!(s.spingi(&audio, &mut finto).is_empty());
    }

    #[test]
    fn frase_lunghissima_spezzata() {
        let mut s = Segmentatore::default();
        let ev = s.spingi(&vec![0.2; MAX_FRASE + SR], &mut finto);
        assert_eq!(ev.iter().filter(|e| matches!(e, Evento::Finale(_))).count(), 1);
    }

    #[test]
    fn solo_l_ultimo_parziale() {
        let ev = vec![Evento::Parziale(vec![1.0]), Evento::Parziale(vec![2.0])];
        assert_eq!(da_trascrivere(ev), vec![Evento::Parziale(vec![2.0])]);
        let ev = vec![Evento::Parziale(vec![1.0]), Evento::Finale(vec![3.0]), Evento::Parziale(vec![2.0])];
        assert_eq!(da_trascrivere(ev), vec![Evento::Finale(vec![3.0])]);
    }

    #[test]
    fn testo_pulito() {
        assert_eq!(pulisci(" Thak, metti Pro-Q 4. ").as_deref(), Some("Thak, metti Pro-Q 4."));
        assert_eq!(pulisci("[Musica]"), None);
        assert_eq!(pulisci("Sottotitoli creati dalla comunità Amara.org"), None);
        assert_eq!(pulisci(" ... "), None);
        assert_eq!(pulisci("(rumore) vai").as_deref(), Some("vai"));
    }

    #[test]
    fn suggerimento_con_preferiti_e_limite() {
        let plugin: Vec<Value> = (0..300).map(|i| json!({ "nome": format!("Plugin numero {i} (Marca)"), "preferito": i == 250 })).collect();
        let lib = json!({ "plugin": plugin, "preset": [{ "nome": "basso pulito" }] });
        let p = prompt(&lib);
        assert!(p.starts_with("Thak, metti"));
        assert!(p.contains("basso pulito, Plugin numero 250, Plugin numero 0"));
        assert!(!p.contains("(Marca)"));
        assert!(p.len() <= 600);
    }

    #[test]
    fn pcm_16_bit() {
        assert_eq!(da_i16(&[0, 0, 0, 0x40, 0, 0x80]), vec![0.0, 0.5, -1.0]);
    }
}
