import { afterEach, describe, expect, it } from "vitest";
import { EN } from "./i18n-en";
import { _setLangForTest, lang, t } from "./i18n";
import { STRUMENTI } from "./library";

// Il codice dell'app (senza i test e senza il dizionario) e i JSFX dello show, da cui vengono i
// nomi dei parametri mostrati nel rack.
const codice = import.meta.glob(["../**/*.{ts,tsx}", "!../**/*.test.ts", "!./i18n-en.ts"], { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const jsfx = import.meta.glob("../../show/jsfx/*.jsfx", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const tutto = Object.values(codice).join("\n");

/** Testi passati a tr() come letterale: devono avere la traduzione. */
function letterali(): Map<string, string> {
  const out = new Map<string, string>();
  const re = /\btr\(\s*"((?:[^"\\]|\\.)*)"/g;
  for (const [file, src] of Object.entries(codice)) {
    for (const m of src.matchAll(re)) out.set(JSON.parse(`"${m[1]}"`), file);
  }
  return out;
}

const segnaposti = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

describe("dizionario inglese", () => {
  afterEach(() => _setLangForTest("it"));

  it("ogni testo italiano passato a tr() ha la sua voce inglese", () => {
    const mancanti = [...letterali()].filter(([k]) => !(k in EN)).map(([k, f]) => `${f}: ${k}`);
    expect(mancanti).toEqual([]);
  });

  it("ogni voce inglese corrisponde a un testo italiano dell'app (stesse chiavi nelle due lingue)", () => {
    const sorgente = tutto + Object.values(jsfx).join("\n");
    // nomi costruiti a runtime con l'iniziale maiuscola (strumenti dei toni)
    const dinamici = new Set(STRUMENTI.map((s) => s[0].toUpperCase() + s.slice(1)));
    const orfane = Object.keys(EN).filter((k) => !dinamici.has(k) && !sorgente.includes(JSON.stringify(k)) && !sorgente.includes(k));
    expect(orfane).toEqual([]);
  });

  it("le traduzioni non sono vuote e tengono gli stessi segnaposti", () => {
    for (const [it, en] of Object.entries(EN)) {
      expect(en.trim(), it).not.toBe("");
      expect(segnaposti(en), it).toEqual(segnaposti(it));
    }
  });

  it("i titoli in gotico non sono tutti maiuscoli in inglese se non lo sono in italiano", () => {
    for (const [it, en] of Object.entries(EN)) {
      if (it !== it.toUpperCase()) expect(en === en.toUpperCase() && /[a-z]/i.test(en) && en.length > 4, it).toBe(false);
    }
  });
});

describe("t()", () => {
  afterEach(() => _setLangForTest("it"));

  it("senza browser parte in italiano e restituisce il testo com'è", () => {
    expect(lang()).toBe("it");
    expect(t("Chiudi")).toBe("Chiudi");
  });

  it("in inglese traduce, e un testo senza voce resta italiano", () => {
    _setLangForTest("en");
    expect(t("Chiudi")).toBe("Close");
    expect(t("Testo che non esiste")).toBe("Testo che non esiste");
  });

  it("sostituisce i segnaposti in tutte e due le lingue", () => {
    expect(t("{n} varianti", { n: 3 })).toBe("3 varianti");
    _setLangForTest("en");
    expect(t("{n} varianti", { n: 3 })).toBe("3 variants");
    expect(t("Faro {f}: {m} · {n} canali da {a}.", { f: 2, m: "PAR", n: 4, a: 10 })).toBe("Fixture 2: PAR · 4 channels from 10.");
  });
});
