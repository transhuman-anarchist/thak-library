import { describe, expect, it } from "vitest";
import { Motore, adatta, discesa, nuovaReazione, nuovaScena, nuovoLivello, parseDoc, type Scena } from "./show";

function scena(...reazioni: Parameters<typeof nuovaReazione>[0][]): Scena {
  const s = nuovaScena("Prova");
  s.livelli.push(nuovoLivello("media", { media: ["a.png", "b.png", "c.png"], reazioni: reazioni.map((r) => nuovaReazione(r)) }));
  return s;
}

describe("motore delle reazioni", () => {
  it("lampo: parte al colpo, scende e finisce", () => {
    const s = scena({ effetto: "lampo", quantita: 1, durata: 100, forzaConta: false });
    const m = new Motore();
    const l = s.livelli[0];
    expect(m.resa(l, 0).lampo).toBe(0);
    m.evento(s, "rullante", 127, 1000);
    expect(m.resa(l, 1000).lampo).toBe(1);
    expect(m.resa(l, 1050).lampo).toBeCloseTo(0.25);
    expect(m.resa(l, 1100).lampo).toBe(0);
  });

  it("solo la sorgente giusta, forza minima, ogni N colpi", () => {
    const s = scena({ sorgente: "cassa", effetto: "zoom", quantita: 1, durata: 100, ogni: 2, forzaMin: 50, forzaConta: false });
    const m = new Motore();
    const l = s.livelli[0];
    m.evento(s, "rullante", 127, 0);
    expect(m.resa(l, 0).zoom).toBe(1);
    m.evento(s, "cassa", 40, 0);
    m.evento(s, "cassa", 127, 0);
    expect(m.resa(l, 0).zoom).toBe(1); // primo colpo valido: conta, non parte
    m.evento(s, "cassa", 127, 10);
    expect(m.resa(l, 10).zoom).toBeCloseTo(1.25);
  });

  it("qualsiasi colpo, ma non battito", () => {
    const s = scena({ sorgente: "qualsiasi", effetto: "buio", quantita: 1, durata: 100, forzaConta: false });
    const m = new Motore();
    m.evento(s, "battito", 127, 0);
    expect(m.resa(s.livelli[0], 0).buio).toBe(0);
    m.evento(s, "tom", 127, 0);
    expect(m.resa(s.livelli[0], 0).buio).toBe(1);
  });

  it("la forza scala l'effetto", () => {
    const s = scena({ effetto: "inverti", quantita: 1, durata: 100, forzaConta: true });
    const m = new Motore();
    m.evento(s, "rullante", 64, 0);
    expect(m.resa(s.livelli[0], 0).inverti).toBeCloseTo(64 / 127);
  });

  it("immagine successiva e a caso", () => {
    const s = scena({ effetto: "avanti" });
    const m = new Motore();
    const l = s.livelli[0];
    expect(m.resa(l, 0).media).toBe(0);
    m.evento(s, "rullante", 100, 0);
    m.evento(s, "rullante", 100, 1);
    expect(m.resa(l, 2).media).toBe(2);
    m.evento(s, "rullante", 100, 3);
    expect(m.resa(l, 4).media).toBe(0);
    const c = scena({ effetto: "casuale" });
    const m2 = new Motore();
    m2.evento(c, "rullante", 100, 0, () => 0);
    expect(m2.resa(c.livelli[0], 0).media).toBe(1); // mai la stessa di prima
  });

  it("appari: invisibile finché non arriva il colpo", () => {
    const s = scena({ effetto: "appari", quantita: 1, durata: 100, forzaConta: false });
    const m = new Motore();
    expect(m.resa(s.livelli[0], 0).opacita).toBe(0);
    m.evento(s, "rullante", 127, 0);
    expect(m.resa(s.livelli[0], 0).opacita).toBe(1);
  });

  it("strobo alterna l'opacità durante la durata", () => {
    const s = scena({ effetto: "strobo", quantita: 1, durata: 200, forzaConta: false });
    const m = new Motore();
    m.evento(s, "rullante", 127, 0);
    expect(m.resa(s.livelli[0], 10).opacita).toBe(1);
    expect(m.resa(s.livelli[0], 50).opacita).toBe(0);
    expect(m.resa(s.livelli[0], 90).opacita).toBe(1);
  });
});

describe("utilità", () => {
  it("discesa", () => {
    expect(discesa(0)).toBe(1);
    expect(discesa(1)).toBe(0);
    expect(discesa(-0.1)).toBe(0);
  });

  it("adatta: riempi e contieni", () => {
    // schermo 16:9, immagine quadrata
    expect(adatta(16 / 9, 1, "riempi")).toEqual([1, 9 / 16]);
    expect(adatta(16 / 9, 1, "contieni")[0]).toBeCloseTo(16 / 9);
    // immagine più larga dello schermo
    expect(adatta(1, 2, "riempi")).toEqual([0.5, 1]);
    expect(adatta(1, 2, "contieni")).toEqual([1, 2]);
  });

  it("documento: valori mancanti completati, JSON rotto = vuoto", () => {
    const d = parseDoc(JSON.stringify({ scene: [{ id: "x", nome: "Intro", livelli: [{ id: "l", tipo: "colore", reazioni: [{ effetto: "zoom" }] }] }] }));
    expect(d.scene[0].dissolvenza).toBe(300);
    expect(d.scene[0].livelli[0].fusione).toBe("somma");
    expect(d.scene[0].livelli[0].reazioni[0].sorgente).toBe("rullante");
    expect(d.scene[0].livelli[0].reazioni[0].effetto).toBe("zoom");
    expect(parseDoc("{rotto").scene).toEqual([]);
  });
});
