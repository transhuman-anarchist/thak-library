//! Analisi offline delle basi (fase 5 della versione professionale): trova cassa, rullante e
//! charleston nel file audio di un item di REAPER, senza suonarlo. Le note che ne escono vanno in
//! una traccia con Thak Note e si correggono a mano in REAPER come qualunque nota MIDI.
//!
//! Metodo (flusso spettrale a bande, classico e senza modelli addestrati):
//! - 13 bande da 50 Hz a 12,5 kHz (tre passa banda RBJ in cascata, 18 dB/ottava sui fianchi: il corpo
//!   del rullante non deve entrare nella banda della cassa);
//! - energia per banda ogni 5 ms, compressa come 10·log10(1 + E/Emax·10^3,5): in dB per i suoni
//!   forti, quasi zero per quelli 35 dB sotto il massimo della banda (il fruscio e le code non fanno
//!   colpi, e il rumore del rullante non fa salire le bande della cassa);
//! - per ogni strumento la salita media (dB in più rispetto a 10 ms prima) nelle sue bande, meno
//!   quella di bande che lo confondono:
//!   - cassa 50-80 Hz, meno 200-315 Hz (il corpo del rullante e le note del basso salgono anche lì,
//!     la cassa poco); tenuta solo se nei primi 30 ms l'energia a 50-80 Hz non è più di 8 dB sotto
//!     quella a 200-315 Hz (il rullante sta 20 dB sotto);
//!   - rullante: gli attacchi nelle cordiere a 1,2-5 kHz, tenuti solo se hanno la forma del rullante:
//!     energia nelle cordiere non più di 9 dB sotto quella a 8-12,5 kHz nei primi 25 ms (il
//!     charleston chiuso è quasi tutto lassù) e una coda a 30-60 ms non più di 7 dB sotto l'attacco
//!     (charleston chiuso e clic della cassa si spengono prima); soglie a sensibilità media. Il corpo
//!     a 200 Hz non si usa: in un mix lo coprono chitarre e tastiere;
//!   - charleston 8-12,5 kHz;
//! - un colpo è un massimo locale sopra la media dei dintorni più una soglia che scende con la
//!   sensibilità, con una salita minima assoluta, a una distanza minima dal colpo prima, e non troppo
//!   più debole dei colpi forti dello stesso strumento (scarta i rientri: il rullante nella cassa);
//! - la forza (1..127) è l'altezza del picco rispetto ai picchi forti dello stesso strumento.
//!
//! Limiti noti: chitarre plettrate e consonanti della voce forti danno colpi in più al rullante; il
//! rullante insieme al charleston si legge come rullante (il charleston lì si perde solo se è
//! debole); i piatti si leggono come charleston; tom e percussioni non si cercano.

use serde::Serialize;
use std::path::Path;

/// Strumenti cercati, con l'indice di Thak Colpo (`proto::SOURCES`) e la nota General MIDI.
pub const STRUMENTI: [(&str, u8, u8); 3] = [("cassa", 1, 36), ("rullante", 0, 38), ("charleston", 2, 42)];

const CENTRI: [f64; 13] = [50.0, 80.0, 125.0, 200.0, 315.0, 500.0, 800.0, 1250.0, 2000.0, 3150.0, 5000.0, 8000.0, 12500.0];
/// Bande di ogni strumento (indici in `CENTRI`), nell'ordine di `STRUMENTI`.
const BANDE: [&[usize]; 3] = [&[0, 1], &[7, 8, 9, 10], &[11, 12]];
/// Bande delle cordiere del rullante e del charleston, per la forma del colpo.
const CORDIERE: &[usize] = &[7, 8, 9, 10];
const ACUTE: &[usize] = &[11, 12];
/// Bande che tolgono (con il loro peso) alla funzione di uno strumento.
const TOGLIE: [&[(&[usize], f64)]; 3] = [&[(&[3, 4], 0.8)], &[], &[]];
/// Salita minima (dB) a sensibilità 0 per strumento; scende di 2/3 al massimo della sensibilità. Il
/// rullante, che prende la salita più bassa tra due gruppi, ha un fondo più basso e una soglia più bassa.
const MINIMO_DB: [f64; 3] = [6.0, 4.5, 6.0];
/// Distanza minima tra due colpi dello stesso strumento (s).
const DISTANZA: [f64; 3] = [0.09, 0.09, 0.06];
const PASSO: f64 = 0.005;
const PAVIMENTO_DB: f64 = 35.0;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Colpo {
    /// Secondi dall'inizio del file.
    pub t: f64,
    /// Indice in `STRUMENTI`.
    pub k: u8,
    /// Forza 1..127 (la velocity della nota).
    pub v: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct Analisi {
    pub durata: f64,
    pub frequenza: u32,
    pub colpi: Vec<Colpo>,
}

/// Biquad passa banda RBJ con guadagno 0 dB al centro.
#[derive(Clone, Copy)]
struct Bp {
    b0: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Bp {
    fn new(f: f64, q: f64, sr: f64) -> Bp {
        let w = 2.0 * std::f64::consts::PI * f / sr;
        let (s, c) = w.sin_cos();
        let a = s / (2.0 * q);
        let a0 = 1.0 + a;
        Bp { b0: a / a0, b2: -a / a0, a1: -2.0 * c / a0, a2: (1.0 - a) / a0, x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0 }
    }
    #[inline]
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Energia per banda ogni `PASSO` secondi, `[banda][fotogramma]`: compressa (per le salite) e
/// lineare (per la forma del colpo).
fn energie(x: &[f32], sr: u32) -> (Vec<Vec<f64>>, Vec<Vec<f64>>, usize) {
    let srf = sr as f64;
    let hop = ((srf * PASSO).round() as usize).max(1);
    let n = x.len() / hop;
    let mut out = vec![vec![0.0; n]; CENTRI.len()];
    let mut lineari = out.clone();
    for (b, &f) in CENTRI.iter().enumerate() {
        if f > srf * 0.45 {
            continue; // banda sopra Nyquist: resta muta
        }
        let mut f1 = Bp::new(f, 1.2, srf);
        let (mut f2, mut f3) = (f1, f1);
        let mut massimo = 0.0f64;
        for (i, e) in out[b].iter_mut().enumerate() {
            let mut s = 0.0;
            for &v in &x[i * hop..(i + 1) * hop] {
                let y = f3.run(f2.run(f1.run(v as f64)));
                s += y * y;
            }
            *e = s / hop as f64;
            massimo = massimo.max(*e);
        }
        lineari[b] = out[b].clone();
        if f < 500.0 {
            // bande basse: media su 3 fotogrammi (15 ms), più lunga dei battimenti tra due note vicine
            // e dei periodi della cassa, che a 5 ms farebbero salite finte
            let grezze = out[b].clone();
            for i in 0..grezze.len() {
                let a = i.saturating_sub(2);
                out[b][i] = grezze[a..=i].iter().sum::<f64>() / (i + 1 - a) as f64;
            }
        }
        let g = 10f64.powf(PAVIMENTO_DB / 10.0) / massimo.max(1e-20);
        for e in out[b].iter_mut() {
            *e = 10.0 * (1.0 + *e * g).log10();
        }
    }
    (out, lineari, hop)
}

/// Energia a 50-80 Hz rispetto a 200-315 Hz nei 30 ms dal fotogramma `i`, in dB.
fn basso_su_corpo(lin: &[Vec<f64>], i: usize) -> f64 {
    let n = lin[0].len();
    let somma = |bande: &[usize]| bande.iter().map(|&k| lin[k][i.min(n)..(i + 6).min(n)].iter().sum::<f64>()).sum::<f64>() + 1e-20;
    10.0 * (somma(&[0, 1]) / somma(&[3, 4])).log10()
}

/// Forma di un colpo nelle cordiere al fotogramma `i`: (cordiere rispetto alla banda del charleston
/// nei primi 25 ms, in dB; coda delle cordiere a 30-60 ms rispetto ai primi 25 ms, in dB).
fn forma(lin: &[Vec<f64>], i: usize) -> (f64, f64) {
    let n = lin[0].len();
    let somma = |bande: &[usize], a: usize, b: usize| {
        let (a, b) = (a.min(n), b.min(n));
        if a >= b {
            return 1e-20;
        }
        bande.iter().map(|&k| lin[k][a..b].iter().sum::<f64>()).sum::<f64>() / (b - a) as f64 + 1e-20
    };
    let a = i.saturating_sub(1);
    let attacco = somma(CORDIERE, a, i + 4);
    let rapporto = 10.0 * (attacco / somma(ACUTE, a, i + 4)).log10();
    let coda = 10.0 * (somma(CORDIERE, i + 6, i + 12) / attacco).log10();
    (rapporto, coda)
}

/// Funzione dei colpi di uno strumento: somma delle salite in dB nelle sue bande.
fn salite(e: &[Vec<f64>], bande: &[usize], toglie: &[(&[usize], f64)]) -> Vec<f64> {
    let n = e.first().map_or(0, |v| v.len());
    let media = |bb: &[usize], i: usize| {
        // le bande basse sono già medie su 15 ms: si guarda 15 ms indietro invece di 10
        let su = |b: usize| (e[b][i] - e[b][i.saturating_sub(if CENTRI[b] < 500.0 { 3 } else { 2 })]).max(0.0);
        bb.iter().map(|&b| su(b)).sum::<f64>() / bb.len().max(1) as f64
    };
    // le bande basse salgono più lente: se tolgono a uno strumento acuto si guardano fino a 10 ms
    // dopo (il tempo del colpo resta quello delle bande dello strumento)
    let acuto = bande.iter().any(|&b| CENTRI[b] >= 500.0);
    (0..n)
        .map(|i| {
            if i < 3 {
                return 0.0;
            }
            let giu: f64 = toglie
                .iter()
                .map(|(bb, w)| {
                    let fino = if acuto && bb.iter().all(|&b| CENTRI[b] < 500.0) { (i + 2).min(n - 1) } else { i };
                    w * (i..=fino).map(|j| media(bb, j)).fold(0.0, f64::max)
                })
                .sum();
            (media(bande, i) - giu).max(0.0)
        })
        .collect()
}

fn percentile(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    s[((s.len() - 1) as f64 * p).round() as usize]
}

/// Picchi della funzione `o`: massimo locale (±2 fotogrammi), sopra la media dei dintorni
/// (100 ms prima, 25 ms dopo) più una soglia che scende con la sensibilità (0..1).
fn picchi(o: &[f64], sens: f64, minimo_db: f64, distanza: usize) -> Vec<(usize, f64)> {
    let n = o.len();
    if n == 0 {
        return vec![];
    }
    let media = o.iter().sum::<f64>() / n as f64;
    let dev = (o.iter().map(|v| (v - media).powi(2)).sum::<f64>() / n as f64).sqrt();
    let sens = sens.clamp(0.0, 1.0);
    // salita minima in dB (media sulle bande)
    let delta = ((2.2 - 1.9 * sens) * dev).max(minimo_db * (1.0 - 2.0 / 3.0 * sens));
    // somme prefisse per la media mobile
    let mut pre = vec![0.0; n + 1];
    for i in 0..n {
        pre[i + 1] = pre[i] + o[i];
    }
    let mut out: Vec<(usize, f64)> = vec![];
    for i in 2..n.saturating_sub(2) {
        let v = o[i];
        if v <= 0.0 || v < o[i - 1] || v < o[i - 2] || v <= o[i + 1] || v <= o[i + 2] {
            continue;
        }
        let (a, b) = (i.saturating_sub(20), (i + 6).min(n));
        let locale = (pre[b] - pre[a]) / (b - a) as f64;
        if v < locale + delta {
            continue;
        }
        match out.last_mut() {
            Some(last) if i - last.0 < distanza => {
                // troppo vicino: resta il più forte
                if v > last.1 {
                    *last = (i, v);
                }
            }
            _ => out.push((i, v)),
        }
    }
    out
}

/// Colpi in un segnale mono. `sens`: sensibilità 0..1 per cassa, rullante, charleston.
pub fn analizza(x: &[f32], sr: u32, sens: [f64; 3]) -> Vec<Colpo> {
    let (e, lin, hop) = energie(x, sr);
    let dt = hop as f64 / sr as f64;
    let mut colpi = vec![];
    for (k, bande) in BANDE.iter().enumerate() {
        let o = salite(&e, bande, TOGLIE[k]);
        let mut p = picchi(&o, sens[k], MINIMO_DB[k], (DISTANZA[k] / dt).round() as usize);
        if k == 0 {
            // cassa: nei primi 30 ms più energia a 50-80 Hz che a 200-315 Hz (il rullante ne ha 20 dB
            // in meno; un accordo forte nel corpo abbassa la cassa verso 0 dB, non sotto)
            let s = sens[k].clamp(0.0, 1.0);
            p.retain(|&(i, _)| basso_su_corpo(&lin, i) >= -6.0 - 4.0 * s);
        }
        if k == 1 {
            // rullante: abbastanza cordiere rispetto alle acute e una coda lunga (il charleston chiuso è
            // quasi tutto sopra gli 8 kHz, il clic della cassa e il charleston si spengono presto)
            let s = sens[k].clamp(0.0, 1.0);
            p.retain(|&(i, _)| {
                let (rapporto, coda) = forma(&lin, i);
                rapporto >= -8.0 - 2.0 * s && coda >= -6.0 - 2.0 * s
            });
        }
        let forti = percentile(&p.iter().map(|q| q.1).collect::<Vec<_>>(), 0.9).max(1e-9);
        // sotto questa parte dei colpi forti è un rientro: 30% a sensibilità media, 10% al massimo
        let minimo = forti * (0.5 - 0.4 * sens[k].clamp(0.0, 1.0));
        for (i, v) in p.into_iter().filter(|q| q.1 >= minimo) {
            // la salita guarda 10 ms indietro: l'attacco sta all'inizio del fotogramma prima
            let t = (i.saturating_sub(1)) as f64 * dt;
            let forza = (20.0 + 107.0 * (v / forti).min(1.0)).round().clamp(1.0, 127.0) as u8;
            colpi.push(Colpo { t, k: k as u8, v: forza });
        }
    }
    colpi.sort_by(|a, b| a.t.total_cmp(&b.t).then(a.k.cmp(&b.k)));
    colpi
}

/// Legge un file audio in mono da `da` secondi per `durata` secondi (0 = fino in fondo).
pub fn leggi(path: &Path, da: f64, durata: f64) -> Result<(Vec<f32>, u32), String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
    use symphonia::core::errors::Error as E;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let nome = path.display();
    let file = std::fs::File::open(path).map_err(|e| format!("{nome}: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|_| format!("{nome}: formato non letto (si leggono WAV, AIFF, FLAC, MP3, OGG, M4A/AAC). In REAPER: Item › Applica FX all'item come nuova take, poi riprova"))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| format!("{nome}: nessuna traccia audio"))?;
    let id = track.id;
    let sr = track.codec_params.sample_rate.ok_or_else(|| format!("{nome}: frequenza di campionamento sconosciuta"))?;
    let mut dec = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("{nome}: {e}"))?;
    let inizio = (da.max(0.0) * sr as f64) as u64;
    let fine = if durata > 0.0 { inizio + (durata * sr as f64) as u64 } else { u64::MAX };
    let mut out = Vec::new();
    let mut pos: u64 = 0;
    let mut buf: Option<SampleBuffer<f32>> = None;
    while pos < fine {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(E::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(E::ResetRequired) => break,
            Err(e) => return Err(format!("{nome}: {e}")),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = match dec.decode(&packet) {
            Ok(a) => a,
            Err(E::DecodeError(_)) => continue, // pacchetto rovinato: si salta
            Err(e) => return Err(format!("{nome}: {e}")),
        };
        let spec = *audio.spec();
        let ch = spec.channels.count().max(1);
        let sb = match &mut buf {
            Some(b) if b.capacity() >= audio.capacity() * ch => b,
            _ => buf.insert(SampleBuffer::<f32>::new(audio.capacity() as u64, spec)),
        };
        sb.copy_interleaved_ref(audio);
        for frame in sb.samples().chunks(ch) {
            if pos >= inizio && pos < fine {
                out.push(frame.iter().sum::<f32>() / ch as f32);
            }
            pos += 1;
        }
    }
    if out.is_empty() {
        return Err(format!("{nome}: nessun campione nel tratto chiesto"));
    }
    Ok((out, sr))
}

/// Legge e analizza. `sens` in percento (0..100) per cassa, rullante, charleston; i tempi dei
/// colpi sono dall'inizio del file.
pub fn file(path: &Path, da: f64, durata: f64, sens: &[f64]) -> Result<Analisi, String> {
    let (x, sr) = leggi(path, da, durata)?;
    let s = |i: usize| sens.get(i).copied().unwrap_or(50.0) / 100.0;
    let mut colpi = analizza(&x, sr, [s(0), s(1), s(2)]);
    for c in &mut colpi {
        c.t += da.max(0.0);
    }
    Ok(Analisi { durata: x.len() as f64 / sr as f64, frequenza: sr, colpi })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn rumore(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        }
    }

    const SR: u32 = 44100;

    /// Fine morbida dei suoni finti (un taglio netto farebbe un clic, cioè un colpo vero).
    fn coda(j: usize, len: usize) -> f64 {
        let r = 1.0 - j as f64 / len as f64;
        (r * 4.0).min(1.0)
    }

    /// Batteria finta a 120 BPM: cassa sui battiti 1 e 3, rullante su 2 e 4, charleston sugli ottavi,
    /// sopra un accordo che cambia ogni misura (come una chitarra, proprio nel corpo del rullante).
    /// Ritorna anche i tempi veri, per strumento.
    fn base(battute: usize) -> (Vec<f32>, [Vec<f64>; 3]) {
        base_con(battute, 0x9E3779B97F4A7C15, 0.06)
    }
    fn base_con(battute: usize, seme: u64, accordo: f64) -> (Vec<f32>, [Vec<f64>; 3]) {
        let sr = SR as f64;
        let n = (battute as f64 * 2.0 * sr) as usize + SR as usize;
        let mut x = vec![0.0f64; n];
        let mut rng = Rng(seme);
        let mut veri: [Vec<f64>; 3] = [vec![], vec![], vec![]];
        let off = 0.25;
        for ottavo in 0..battute * 8 {
            let t0 = off + ottavo as f64 * 0.25;
            let i0 = (t0 * sr) as usize;
            let battito = ottavo / 2;
            if ottavo % 2 == 0 && battito % 2 == 0 {
                veri[0].push(t0);
                // cassa: sinusoide che scende da 110 a 50 Hz e si spegne in ~150 ms, col clic
                let mut fase = 0.0;
                let len = (0.5 * sr) as usize;
                for j in 0..len {
                    let t = j as f64 / sr;
                    let coda = coda(j, len);
                    let f = 50.0 + 60.0 * (-t / 0.03).exp();
                    fase += 2.0 * std::f64::consts::PI * f / sr;
                    x[i0 + j] += coda * 0.8 * fase.sin() * (-t / 0.15).exp() + if j < 30 { 0.15 * rng.rumore() } else { 0.0 };
                }
            }
            if ottavo % 2 == 0 && battito % 2 == 1 {
                veri[1].push(t0);
                // rullante: corpo a 190 Hz e rumore delle cordiere
                let (mut prima, mut lp) = (0.0, 0.0);
                let len = (0.3 * sr) as usize;
                for j in 0..len {
                    let t = j as f64 / sr;
                    // cordiere: rumore passa banda grezzo (passa basso a un polo verso 5 kHz, poi
                    // differenza), il grosso tra 1 e 6 kHz
                    lp += 0.5 * (rng.rumore() - lp);
                    x[i0 + j] += coda(j, len) * 0.5 * (2.0 * std::f64::consts::PI * 190.0 * t).sin() * (-t / 0.06).exp()
                        + coda(j, len) * 0.6 * (lp - prima) * (-t / 0.1).exp();
                    prima = lp;
                }
            }
            veri[2].push(t0);
            // charleston: rumore acuto e corto (passa alto grezzo: due differenze, il grosso sopra 6 kHz)
            let (mut prima, mut d1) = (0.0, 0.0);
            let forza = if ottavo % 2 == 0 { 0.5 } else { 0.3 };
            let len = (0.1 * sr) as usize;
            for j in 0..len {
                let t = j as f64 / sr;
                let r = rng.rumore();
                let d = r - prima;
                x[i0 + j] += coda(j, len) * forza * (d - d1) * 0.3 * (-t / 0.025).exp();
                prima = r;
                d1 = d;
            }
        }
        // accordo tenuto e uno che cambia ogni misura (attacco morbido di 30 ms)
        let accordi = [[220.0, 277.2, 329.6], [196.0, 246.9, 293.7]];
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f64 / sr;
            let misura = (t / 2.0) as usize;
            let dentro = t - misura as f64 * 2.0;
            let a = (dentro / 0.03).min(1.0);
            for &f in &accordi[misura % 2] {
                *v += accordo * a * (2.0 * std::f64::consts::PI * f * t).sin();
            }
        }
        (x.into_iter().map(|v| v as f32).collect(), veri)
    }

    /// Quanti colpi veri sono trovati (entro 15 ms) e quanti trovati sono in più.
    fn conta(trovati: &[f64], veri: &[f64]) -> (usize, usize) {
        let presi = veri.iter().filter(|&&v| trovati.iter().any(|&t| (t - v).abs() <= 0.015)).count();
        let in_piu = trovati.iter().filter(|&&t| !veri.iter().any(|&v| (t - v).abs() <= 0.015)).count();
        (presi, in_piu)
    }

    #[test]
    fn trova_cassa_rullante_charleston() {
        // accordo leggero e accordo forte nel corpo del rullante (come chitarre e tastiere in un mix)
        for (seme, accordo) in [(0x9E3779B97F4A7C15, 0.06), (7, 0.3)] {
            let (x, veri) = base_con(8, seme, accordo);
            let colpi = analizza(&x, SR, [0.5, 0.5, 0.5]);
            for k in 0..3 {
                let t: Vec<f64> = colpi.iter().filter(|c| c.k == k as u8).map(|c| c.t).collect();
                let (presi, in_piu) = conta(&t, &veri[k]);
                let nome = STRUMENTI[k].0;
                assert!(presi * 100 >= veri[k].len() * 95, "{nome} (accordo {accordo}): presi {presi} di {}", veri[k].len());
                assert!(in_piu * 10 <= veri[k].len(), "{nome} (accordo {accordo}): {in_piu} in più su {}", veri[k].len());
            }
        }
    }

    #[test]
    fn tempi_precisi_e_forza() {
        let (x, veri) = base(4);
        let colpi = analizza(&x, SR, [0.5, 0.5, 0.5]);
        let casse: Vec<&Colpo> = colpi.iter().filter(|c| c.k == 0).collect();
        for v in &veri[0] {
            let c = casse.iter().min_by(|a, b| (a.t - v).abs().total_cmp(&(b.t - v).abs())).unwrap();
            assert!((c.t - v).abs() <= 0.008, "cassa a {v}: trovata a {}", c.t);
        }
        // charleston: gli ottavi in battere sono più forti di quelli in levare
        let ch: Vec<&Colpo> = colpi.iter().filter(|c| c.k == 2).collect();
        let forza = |battere: bool| {
            let v: Vec<f64> = ch.iter().filter(|c| (((c.t - 0.25) / 0.25).round() as i64 % 2 == 0) == battere).map(|c| c.v as f64).collect();
            v.iter().sum::<f64>() / v.len().max(1) as f64
        };
        assert!(forza(true) > forza(false) + 10.0, "battere {} levare {}", forza(true), forza(false));
    }

    #[test]
    fn silenzio_e_accordi_senza_colpi() {
        assert!(analizza(&vec![0.0; SR as usize * 3], SR, [1.0, 1.0, 1.0]).is_empty());
        // solo l'accordo tenuto, a sensibilità media: nessun colpo
        let sr = SR as f64;
        let x: Vec<f32> = (0..SR as usize * 4)
            .map(|i| {
                let t = i as f64 / sr;
                (0.2 * (2.0 * std::f64::consts::PI * 220.0 * t).sin() + 0.1 * (2.0 * std::f64::consts::PI * 330.0 * t).sin()) as f32
            })
            .collect();
        assert!(analizza(&x, SR, [0.5, 0.5, 0.5]).len() <= 1);
    }

    #[test]
    fn legge_un_wav_e_un_tratto() {
        let (x, _) = base(2);
        let dir = std::env::temp_dir().join(format!("thak-analisi-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("base.wav");
        // WAV 16 bit stereo scritto a mano
        let mut w = Vec::new();
        let dati = (x.len() * 4) as u32;
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + dati).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&SR.to_le_bytes());
        w.extend_from_slice(&(SR * 4).to_le_bytes());
        w.extend_from_slice(&4u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&dati.to_le_bytes());
        for &v in &x {
            let s = (v.clamp(-1.0, 1.0) * 32767.0) as i16;
            w.extend_from_slice(&s.to_le_bytes());
            w.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(&p, w).unwrap();
        let (y, sr) = leggi(&p, 0.0, 0.0).unwrap();
        assert_eq!(sr, SR);
        assert_eq!(y.len(), x.len());
        assert!((y[20000] - x[20000]).abs() < 0.001);
        // un tratto: da 1 s per 2 s, tempi dall'inizio del file
        let a = file(&p, 1.0, 2.0, &[50.0, 50.0, 50.0]).unwrap();
        assert!((a.durata - 2.0).abs() < 0.01);
        assert!(a.colpi.iter().all(|c| c.t >= 1.0 && c.t <= 3.0));
        assert!(a.colpi.iter().any(|c| c.k == 0 && (c.t - 1.25).abs() < 0.015), "cassa a 1,25 s");
        assert!(a.colpi.iter().any(|c| c.k == 1 && (c.t - 1.75).abs() < 0.015), "rullante a 1,75 s");
        assert!(leggi(&dir.join("non-c-e.mp3"), 0.0, 0.0).is_err());
        std::fs::write(dir.join("rotto.wav"), b"non un wav").unwrap();
        assert!(leggi(&dir.join("rotto.wav"), 0.0, 0.0).unwrap_err().contains("formato non letto"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
