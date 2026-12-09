// Lingua dell'interfaccia: italiano o inglese. La chiave è il testo italiano stesso, così il codice
// resta leggibile e un testo senza traduzione si vede in italiano invece di sparire.
// Variabili tra graffe: t("{n} plugin", { n: 3 }).
import { EN } from "./i18n-en";

export type Lang = "it" | "en";

const KEY = "thak.lingua";

function detect(): Lang {
  try {
    const saved = localStorage.getItem(KEY);
    if (saved === "it" || saved === "en") return saved;
  } catch {
    /* localStorage assente (test) */
  }
  // senza browser (test) resta l'italiano
  if (typeof navigator === "undefined" || typeof window === "undefined") return "it";
  return (navigator.language || "").toLowerCase().startsWith("it") ? "it" : "en";
}

let current: Lang = detect();

export function lang(): Lang {
  return current;
}

/** Cambia lingua: si salva e si ricarica la finestra (le altre finestre si ricaricano dall'evento storage). */
export function setLang(l: Lang) {
  if (l === current) return;
  try {
    localStorage.setItem(KEY, l);
  } catch {
    /* niente */
  }
  current = l;
  if (typeof location !== "undefined") location.reload();
}

/** Solo per i test. */
export function _setLangForTest(l: Lang) {
  current = l;
}

export function t(it: string, vars?: Record<string, string | number>): string {
  let s = current === "en" ? EN[it] ?? it : it;
  if (vars) for (const [k, v] of Object.entries(vars)) s = s.split(`{${k}}`).join(String(v));
  return s;
}

// Un'altra finestra dell'app ha cambiato lingua: si allinea anche questa.
if (typeof window !== "undefined") {
  window.addEventListener("storage", (e) => {
    if (e.key === KEY && (e.newValue === "it" || e.newValue === "en") && e.newValue !== current) location.reload();
  });
  document.documentElement.lang = current;
}

export const tr = t;
