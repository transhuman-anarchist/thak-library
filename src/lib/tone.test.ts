import { describe, expect, it, vi } from "vitest";

const invoke = vi.fn((cmd: string, _args?: unknown) =>
  Promise.resolve(cmd === "tone_load" ? { track_guid: "{T}", track_name: "T", track_created: false, fx_guid: "{F}", fx_name: "5 FX", ms: 3 } : null),
);
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args: unknown) => invoke(cmd, args) }));

const { filterPresets, NO_FILTERS } = await import("./filter");
const { coverPluginId, fxLabel } = await import("./library");
const { useStore } = await import("../store");
type Preset = import("./library").Preset;

const preset = (id: number, nome: string, extra: Partial<Preset> = {}): Preset => ({
  id, nome, strumento: "basso", note: "", tag: [], preferito: false, copertina_plugin_id: null, creato_il: 0,
  varianti: [{ id: id * 10, nome: "principale", path: `Thak Library/${nome}.RfxChain`, mancante: false,
    fx: [{ chiave: "JS: utility/volume", plugin_id: null }, { chiave: "VST3: Pro-Q 4 (FabFilter)", plugin_id: 42 }] }],
  ...extra,
});
const all = [
  preset(1, "Basso pulito"),
  preset(2, "Chitarra lead", { strumento: "chitarra", preferito: true, tag: [7] }),
  preset(3, "Voce radio", { strumento: "voce", note: "telefono" }),
];
const tags = [{ id: 7, nome: "live" }];

describe("preset di tono", () => {
  it("compaiono nel loro ambito, nei preferiti e nei tag, non tra i plugin", () => {
    expect(filterPresets(all, { kind: "preset", strumento: null }, "", NO_FILTERS, tags).map((p) => p.id)).toEqual([2, 1, 3]);
    expect(filterPresets(all, { kind: "preset", strumento: "voce" }, "", NO_FILTERS, tags).map((p) => p.id)).toEqual([3]);
    expect(filterPresets(all, { kind: "preferiti" }, "", NO_FILTERS, tags).map((p) => p.id)).toEqual([2]);
    expect(filterPresets(all, { kind: "tag", id: 7 }, "", NO_FILTERS, tags).map((p) => p.id)).toEqual([2]);
    expect(filterPresets(all, { kind: "tutti" }, "", NO_FILTERS, tags)).toEqual([]);
    expect(filterPresets(all, { kind: "preset", strumento: null }, "", { ...NO_FILTERS, formati: ["VST3"] }, tags)).toEqual([]);
  });

  it("la ricerca guarda nome, note, tag e FX della catena", () => {
    const q = (s: string) => filterPresets(all, { kind: "preset", strumento: null }, s, NO_FILTERS, tags).map((p) => p.id);
    expect(q("telefono")).toEqual([3]);
    expect(q("live")).toEqual([2]);
    expect(q("pro-q")).toEqual([2, 1, 3]);
    expect(q("basso pul")).toEqual([1]);
  });

  it("copertina di default: il primo FX presente nell'indice", () => {
    expect(coverPluginId(all[0])).toBe(42);
    expect(coverPluginId({ ...all[0], copertina_plugin_id: 5 })).toBe(5);
    expect(fxLabel("VST3: Pro-Q 4 (FabFilter)")).toBe("Pro-Q 4");
    expect(fxLabel("JS: utility/volume")).toBe("utility/volume");
    expect(fxLabel("VST3i: Surge XT (Surge Synth Team)")).toBe("Surge XT");
  });

  it("replace chiede conferma, append carica subito", async () => {
    useStore.setState({ lib: { plugin: [], tag: [], deck: [], preset: all, varianti: [] }, dialog: null, pendingPreset: [], loading: 0 });
    await useStore.getState().loadPreset(1, null, "replace");
    expect(useStore.getState().dialog).toEqual({ kind: "sostituisci", preset: 1, variante: null, target: "track" });
    expect(invoke).not.toHaveBeenCalledWith("tone_load", expect.anything());

    await useStore.getState().loadPreset(1, null, "replace", true);
    expect(invoke).toHaveBeenLastCalledWith("tone_load", { preset: 1, variante: null, mode: "replace", target: "track" });
    expect(useStore.getState().dialog).toBeNull();

    await useStore.getState().loadPreset(1, 10, "append");
    expect(invoke).toHaveBeenLastCalledWith("tone_load", { preset: null, variante: 10, mode: "append", target: "track" });
    expect(useStore.getState().flashPreset?.id).toBe(1);
    expect(useStore.getState().lastLoad?.nome).toBe("Basso pulito (principale)");
  });

  it("senza modalità scelta vale quella delle impostazioni (predefinita: sostituisce), subito e senza conferma", async () => {
    useStore.setState({ lib: { plugin: [], tag: [], deck: [], preset: all, varianti: [] }, dialog: null, pendingPreset: [], loading: 0 });
    expect(useStore.getState().toneMode).toBe("replace");
    await useStore.getState().loadPreset(2);
    expect(useStore.getState().dialog).toBeNull();
    expect(invoke).toHaveBeenLastCalledWith("tone_load", { preset: 2, variante: null, mode: "replace", target: "track" });

    await useStore.getState().setToneMode("append");
    expect(invoke).toHaveBeenLastCalledWith("tone_mode_set", { mode: "append" });
    await useStore.getState().loadPreset(2, null, undefined, false, "take");
    expect(invoke).toHaveBeenLastCalledWith("tone_load", { preset: 2, variante: null, mode: "append", target: "take" });
  });
});
