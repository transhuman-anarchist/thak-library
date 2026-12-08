// Libreria finta per le prove di carico (accettazione: oltre 2000 carte).
import type { Formato, Plugin } from "./library";

const WORDS = ["Pro", "Comp", "EQ", "Verb", "Delay", "Sat", "Amp", "Cab", "Gate", "Limit", "Chorus", "Phase", "Drive", "Tape", "Room", "Plate"];
const BRANDS = ["FabFilter", "Cockos", "Tokyo Dawn Labs", "Voxengo", "Neural DSP", "iZotope", "ML Sound Lab", "LePou plugins"];
const CATS = ["EQ", "Dynamics", "Reverb", "Delay", "Distortion", "Modulation", "Tools", "Synth"];
const FMT: Formato[] = ["VST2", "VST3", "CLAP", "JSFX"];

export function synthetic(n: number, startId = 1_000_000): Plugin[] {
  return Array.from({ length: n }, (_, i) => {
    const nome = `${WORDS[i % 16]} ${WORDS[(i * 7) % 16]} ${i}`;
    const marca = BRANDS[i % BRANDS.length];
    return {
      id: startId + i,
      chiave: `VST3: ${nome} (${marca})`,
      nome,
      marca,
      formato: FMT[i % 4],
      strumento: i % 9 === 0,
      categoria: i % 5 === 0 ? null : `${CATS[i % 8]}${i % 3 === 0 ? `|${CATS[(i + 3) % 8]}` : ""}`,
      stato: i % 97 === 0 ? "mancante" : "ok",
      immagine_manuale: false,
      immagine_generica: false,
      motivo: null,
      immagine: null,
      preferito: i % 37 === 0,
      tag: [],
    };
  });
}
