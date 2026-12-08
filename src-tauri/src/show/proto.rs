//! Protocollo tra REAPER e l'app: eventi MIDI di Thak Uscita (show/jsfx/uscita.jsfx) portati da
//! ReaStream (plugin di serie di REAPER) in pacchetti UDP verso 127.0.0.1:58710.
//!
//! Pacchetto MIDI di ReaStream (interi little endian):
//!   0..4   "mRSR"
//!   4..8   lunghezza del pacchetto
//!   8..40  identificatore, zero finale
//!   40..   eventi VST: tipo (1 = MIDI), byteSize (dimensione dell'evento meno 8), delta, flag,
//!          lunghezza e offset della nota, poi i 3 byte MIDI a +24. Il passo è byteSize + 8.
//!
//! Messaggi di Thak Uscita:
//!   colpo        nota sul canale 10, nota per strumento (`NOTES`), forza = velocità
//!   valore DMX   stato 0xA0 (universi 1-2) o 0xE0 (universi 3-4); bit 3 = universo dispari/pari,
//!                bit 2-1 = canale bit 8-7, bit 0 = valore bit 7; dato 1 e 2 = bit bassi
//!   tempo        CC sul canale 16 da 1 a 11 (vedi `Transport`), mandati in ordine a ogni giro

pub const PORT: u16 = 58710;
pub const IDENT: &str = "thak";

/// Strumenti di Thak Colpo, nell'ordine dei suoi cursori, e le loro note.
pub const SOURCES: [&str; 8] = ["rullante", "cassa", "charleston", "tom", "piatti", "percussioni", "voce", "altro"];
pub const NOTES: [u8; 8] = [38, 36, 42, 45, 49, 39, 61, 60];

/// Eventi MIDI (3 byte) di un pacchetto ReaStream con l'identificatore dato; `None` se il
/// pacchetto non è MIDI, è di un altro identificatore o è rovinato.
pub fn reastream_midi(pkt: &[u8], ident: &str) -> Option<Vec<[u8; 3]>> {
    if pkt.len() < 40 || &pkt[..4] != b"mRSR" {
        return None;
    }
    let id = &pkt[8..40];
    let id = &id[..id.iter().position(|&b| b == 0).unwrap_or(32)];
    if !id.eq_ignore_ascii_case(ident.as_bytes()) {
        return None;
    }
    let size = (u32::from_le_bytes(pkt[4..8].try_into().ok()?) as usize).min(pkt.len());
    let mut out = Vec::new();
    let mut off = 40;
    while off + 27 <= size {
        let typ = i32::from_le_bytes(pkt[off..off + 4].try_into().ok()?);
        let bs = i32::from_le_bytes(pkt[off + 4..off + 8].try_into().ok()?);
        if bs < 20 {
            break; // evento rovinato: il resto non si può leggere
        }
        if typ == 1 {
            out.push([pkt[off + 24], pkt[off + 25], pkt[off + 26]]);
        }
        off += bs as usize + 8;
    }
    Some(out)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Msg {
    /// Colpo: indice dello strumento in `SOURCES`, forza 1..127.
    Hit { src: u8, vel: u8 },
    /// Valore DMX: indice 0..2047 (universo * 512 + canale), valore 0..255.
    Dmx { index: u16, value: u8 },
    /// CC di tempo sul canale 16.
    Cc { n: u8, v: u8 },
}

pub fn decode(m: [u8; 3]) -> Option<Msg> {
    let [st, d1, d2] = m;
    match st & 0xF0 {
        0x90 if st == 0x99 && d2 > 0 => NOTES.iter().position(|&n| n == d1).map(|src| Msg::Hit { src: src as u8, vel: d2 }),
        0xA0 | 0xE0 => {
            let u = if st & 0xF0 == 0xA0 { 0 } else { 2 } + ((st >> 3) & 1) as u16;
            let ch = (((st >> 1) & 3) as u16) << 7 | (d1 & 0x7F) as u16;
            let value = ((st & 1) << 7) | (d2 & 0x7F);
            Some(Msg::Dmx { index: u * 512 + ch, value })
        }
        0xB0 if st == 0xBF => Some(Msg::Cc { n: d1, v: d2 & 0x7F }),
        _ => None,
    }
}

/// Codifica di un valore DMX come la fa Thak Uscita (per le prove).
pub fn encode_dmx(index: u16, value: u8) -> [u8; 3] {
    let (u, ch) = (index / 512, index % 512);
    let st = if u < 2 { 0xA0 } else { 0xE0 } | (((u & 1) as u8) << 3) | ((((ch >> 7) & 3) as u8) << 1) | (value >> 7);
    [st, (ch & 0x7F) as u8, value & 0x7F]
}

/// Stato del trasporto di REAPER.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, Default)]
pub struct Transport {
    /// 0 fermo, 1 in riproduzione, 2 in pausa, 5 in registrazione, 6 registrazione in pausa.
    pub play: u8,
    /// Posizione in ms.
    pub ms: u32,
    pub bpm: f32,
    /// Posizione in battiti (semiminime), risoluzione 1/24.
    pub beat: f64,
    /// Battiti della misura.
    pub ts_num: u8,
}

impl Transport {
    pub fn playing(&self) -> bool {
        self.play & 1 == 1
    }
}

/// Ricompone il trasporto dai CC: 1 stato, 2-5 posizione (28 bit), 6-7 BPM x 10, 8-10 battito x 24,
/// 11 battiti della misura. Il giro completo si chiude con l'11.
#[derive(Default)]
pub struct Assembler {
    cc: [u8; 12],
}

impl Assembler {
    pub fn feed(&mut self, n: u8, v: u8) -> Option<Transport> {
        if !(1..=11).contains(&n) {
            return None;
        }
        self.cc[n as usize] = v & 0x7F;
        (n == 11).then(|| {
            let c = |i: usize| self.cc[i] as u32;
            Transport {
                play: self.cc[1],
                ms: c(2) << 21 | c(3) << 14 | c(4) << 7 | c(5),
                bpm: (c(6) << 7 | c(7)) as f32 / 10.0,
                beat: (c(8) << 14 | c(9) << 7 | c(10)) as f64 / 24.0,
                ts_num: self.cc[11].max(1),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(ident: &str, events: &[[u8; 3]]) -> Vec<u8> {
        let mut p = b"mRSR".to_vec();
        p.extend(0u32.to_le_bytes());
        let mut id = ident.as_bytes().to_vec();
        id.resize(32, 0);
        p.extend(id);
        for e in events {
            p.extend(1i32.to_le_bytes());
            p.extend(24i32.to_le_bytes());
            p.extend([0u8; 16]);
            p.extend(e);
            p.extend([0u8; 5]);
        }
        let n = p.len() as u32;
        p[4..8].copy_from_slice(&n.to_le_bytes());
        p
    }

    #[test]
    fn pacchetto_come_quello_di_reaper() {
        // com'è arrivato da ReaStream il 04/12/2026: 72 byte, una nota 0x90 38 33, byteSize 24, delta 127
        let mut b = b"mRSR".to_vec();
        b.extend(72u32.to_le_bytes());
        b.extend(b"thak");
        b.extend([0u8; 28]);
        for w in [1i32, 24, 0x7f, 0, 0, 0] {
            b.extend(w.to_le_bytes());
        }
        b.extend([0x90, 0x26, 0x21, 0, 0, 0, 0, 0]);
        assert_eq!(b.len(), 72);
        assert_eq!(reastream_midi(&b, "thak"), Some(vec![[0x90, 0x26, 0x21]]));
        assert_eq!(reastream_midi(&b, "altro"), None);
        assert_eq!(reastream_midi(&b"MRSR"[..], "thak"), None);
    }

    #[test]
    fn piu_eventi() {
        let p = packet("THAK", &[[0x99, 38, 100], [0xBF, 1, 1], encode_dmx(700, 200)]);
        let ev = reastream_midi(&p, "thak").unwrap();
        assert_eq!(ev.len(), 3);
        assert_eq!(decode(ev[0]), Some(Msg::Hit { src: 0, vel: 100 }));
        assert_eq!(decode(ev[1]), Some(Msg::Cc { n: 1, v: 1 }));
        assert_eq!(decode(ev[2]), Some(Msg::Dmx { index: 700, value: 200 }));
    }

    #[test]
    fn dmx_andata_e_ritorno() {
        for index in [0u16, 1, 127, 128, 511, 512, 1023, 1024, 1535, 1536, 2047] {
            for value in [0u8, 1, 127, 128, 255] {
                assert_eq!(decode(encode_dmx(index, value)), Some(Msg::Dmx { index, value }), "{index} {value}");
            }
        }
    }

    #[test]
    fn note_e_scarti() {
        assert_eq!(decode([0x99, 36, 5]), Some(Msg::Hit { src: 1, vel: 5 }));
        assert_eq!(decode([0x99, 36, 0]), None, "velocità 0 = rilascio");
        assert_eq!(decode([0x89, 36, 0]), None);
        assert_eq!(decode([0x90, 38, 90]), None, "solo canale 10");
        assert_eq!(decode([0x99, 70, 90]), None, "nota di nessuno strumento");
        assert_eq!(decode([0xB0, 1, 1]), None, "solo canale 16");
    }

    #[test]
    fn trasporto() {
        let mut a = Assembler::default();
        let ms: u32 = 123_456_789 & 0x0FFF_FFFF;
        let bpm = 1205u32; // 120,5
        let bt = (37.5 * 24.0) as u32;
        let cc = [(1, 1), (2, ms >> 21), (3, ms >> 14), (4, ms >> 7), (5, ms), (6, bpm >> 7), (7, bpm), (8, bt >> 14), (9, bt >> 7), (10, bt)];
        for (n, v) in cc {
            assert_eq!(a.feed(n, (v & 0x7F) as u8), None);
        }
        let t = a.feed(11, 4).unwrap();
        assert_eq!(t, Transport { play: 1, ms, bpm: 120.5, beat: 37.5, ts_num: 4 });
        assert!(t.playing());
    }
}
