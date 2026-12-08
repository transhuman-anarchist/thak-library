import { describe, expect, it } from "vitest";
import { P, PARAMS } from "./jsfx";
import { FUNZIONI, GENERICI, MAX_CANALI, canaliShow, cerca, copia, daOFL, layoutLibero, leggiLibreria, leggiScheda, libero, problema, scheda } from "./fari";

// scheda di prova nel formato di Open Fixture Library (faro inventato)
const OFL = {
  $schema: "https://raw.githubusercontent.com/OpenLightingProject/open-fixture-library/master/schemas/fixture.json",
  name: "PAR di prova 9",
  categories: ["Color Changer"],
  availableChannels: {
    Dimmer: { fineChannelAliases: ["Dimmer fine"], capability: { type: "Intensity" } },
    Red: { capability: { type: "ColorIntensity", color: "Red" } },
    Green: { capability: { type: "ColorIntensity", color: "Green" } },
    Blue: { capability: { type: "ColorIntensity", color: "Blue" } },
    "Warm White": { capability: { type: "ColorIntensity", color: "Warm White" } },
    Shutter: {
      capabilities: [
        { dmxRange: [0, 9], type: "ShutterStrobe", shutterEffect: "Closed" },
        { dmxRange: [10, 19], type: "ShutterStrobe", shutterEffect: "Open" },
        { dmxRange: [20, 255], type: "ShutterStrobe", shutterEffect: "Strobe" },
      ],
    },
    "Color Macros": {
      capabilities: [
        { dmxRange: [0, 7], type: "NoFunction" },
        { dmxRange: [8, 255], type: "ColorPreset" },
      ],
    },
    Pan: { capability: { type: "Pan" } },
    Zoom: { defaultValue: "50%", capability: { type: "Zoom" } },
    Lime: { capability: { type: "ColorIntensity", color: "Lime" } },
  },
  modes: [
    { name: "9-channel", channels: ["Dimmer", "Dimmer fine", "Red", "Green", "Blue", "Warm White", "Shutter", "Color Macros", "Pan"] },
    { name: "3-channel", shortName: "3ch", channels: ["Red", "Green", null] },
    { name: "Pixel", channels: ["Dimmer", { insert: "matrixChannels", repeatFor: "eachPixelABC", channelOrder: "perPixel", templateChannels: ["Red $pixelKey"] }] },
    { name: "Enorme", channels: Array.from({ length: 18 }, () => "Zoom") },
    { name: "Lime", channels: ["Lime", "Zoom"] },
  ],
};

describe("libreria dei fari", () => {
  it("codici delle funzioni uguali al JSFX", () => {
    const l = PARAMS["Thak Luce"];
    expect(l[P.luce.tipo].scelte?.[13]).toMatch(/^Libero/);
    expect(l[P.luce.liberoQuanti].nome).toBe("Libero: quanti canali");
    // Thak Luce ha le funzioni fino allo strobo; pan e tilt (in coda) solo Thak Show
    expect(l[P.luce.liberoFunz].scelte).toEqual(FUNZIONI.slice(0, 9).map((f) => f.nome));
    expect(l[P.luce.liberoFunz + 15].nome).toBe("Libero: canale 16");
    expect(l[P.luce.liberoFisso].nome).toBe("Libero: valore fisso 1");
    expect(l.length).toBe(P.luce.liberoFisso + MAX_CANALI);
  });

  it("i generici sono validi e si traducono per il JSFX", () => {
    for (const f of GENERICI) expect(problema(f)).toBeNull();
    const par7 = GENERICI.find((f) => f.id === "gen:par7")!;
    expect(libero(par7.modi[0])).toEqual([{ f: 1, v: 0 }, { f: 2, v: 0 }, { f: 3, v: 0 }, { f: 4, v: 0 }, { f: 8, v: 0 }, { f: 0, v: 0 }, { f: 0, v: 0 }]);
    expect(scheda(par7, par7.modi[0]).nomi[4]).toBe("Strobo");
    expect(cerca(GENERICI, "rgbw par").map((f) => f.id)).toContain("gen:rgbw");
  });

  it("Open Fixture Library: colori e dimmer seguono, il resto fisso e sicuro", () => {
    const f = daOFL(JSON.stringify(OFL), "C:\\ofl\\fixtures\\prova-luci\\par-di-prova-9.json");
    expect(f.marca).toBe("Prova Luci");
    expect(f.modello).toBe("PAR di prova 9");
    const m = f.modi[0];
    expect(m.no).toBeUndefined();
    expect(m.canali.map((k) => [k.f, k.v])).toEqual([
      ["dimmer", undefined], ["fisso", 0], ["r", undefined], ["g", undefined], ["b", undefined], ["w", undefined],
      ["fisso", 10], ["fisso", 0], ["pan", undefined],
    ]);
    expect(f.modi[1].canali.map((k) => k.nome)).toEqual(["Red", "Green", "(vuoto)"]);
    expect(f.modi[2].no).toMatch(/matrice/);
    expect(f.modi[3].no).toMatch(/18 canali/);
    expect(f.modi[4].canali.map((k) => [k.f, k.v])).toEqual([["fisso", 0], ["fisso", 128]]);
    // Thak Luce non muove le teste: il pan resta fisso al centro; Thak Show lo segue (codice 9)
    expect(libero(m)[m.canali.length - 1]).toEqual({ f: 0, v: 128 });
    expect(canaliShow(m).map((k) => k.f)).toEqual([1, 0, 2, 3, 4, 5, 0, 0, 9]);
    // marca dalla cartella solo se non è una cartella qualsiasi
    expect(daOFL(JSON.stringify(OFL), "C:\\Users\\x\\Downloads\\par.json").marca).toBe("");
    expect(daOFL(JSON.stringify({ ...OFL, manufacturerKey: "luci-finte" })).marca).toBe("Luci Finte");
  });

  it("Open Fixture Library: errori chiari", () => {
    expect(() => daOFL("{")).toThrow(/JSON/);
    expect(() => daOFL(JSON.stringify({ name: "x" }))).toThrow(/Open Fixture Library/);
  });

  it("schema letto dal JSFX, scheda, libreria salvata, copia", () => {
    const v = PARAMS["Thak Luce"].map((p) => p.def);
    v[P.luce.liberoQuanti] = 4;
    [1, 2, 3, 0].forEach((code, k) => (v[P.luce.liberoFunz + k] = code));
    expect(layoutLibero(v, P.luce.liberoQuanti, P.luce.liberoFunz)).toBe("DRGX");
    expect(leggiScheda('{"marca":"a","modello":"b","modo":"c","nomi":["x"]}')?.nomi).toEqual(["x"]);
    expect(leggiScheda("rotto")).toBeNull();
    expect(leggiLibreria('[{"id":"a","modello":"m","modi":[]},{"x":1}]')).toHaveLength(1);
    expect(leggiLibreria("{}")).toEqual([]);
    const k = copia(GENERICI[1]);
    expect(k.fonte).toBe("mio");
    expect(k.id).not.toBe(GENERICI[1].id);
    expect(problema({ ...k, modi: [{ nome: "x", canali: Array.from({ length: 17 }, () => ({ nome: "a", f: "fisso" as const })) }] })).toMatch(/17 canali/);
  });
});
