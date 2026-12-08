import { describe, expect, it, vi } from "vitest";

const invoke = vi.fn((_cmd: string, _args?: unknown) => Promise.resolve(null as unknown));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args: unknown) => invoke(cmd, args) }));

const { ASSIGNABLE, MAIN_ROWS, NAV_ROWS, NUM_ROWS, combo, comboFromEvent, formatCombo, mappingLabel, parseCombo, searchActions, writesText } = await import("./keys");
const { useStore, conflictsOf } = await import("../store");

const ev = (code: string, m: Partial<{ ctrlKey: boolean; altKey: boolean; shiftKey: boolean }> = {}) => ({
  code, ctrlKey: false, altKey: false, shiftKey: false, ...m,
});

describe("combinazioni", () => {
  it("forma canonica dal tasto fisico, modificatori in ordine fisso", () => {
    expect(comboFromEvent(ev("KeyQ", { shiftKey: true, ctrlKey: true }))).toBe("Ctrl+Shift+KeyQ");
    expect(comboFromEvent(ev("Semicolon"))).toBe("Semicolon"); // la ò dell'italiano
    expect(comboFromEvent(ev("ShiftLeft", { shiftKey: true }))).toBeNull();
    expect(comboFromEvent(ev("CapsLock"))).toBeNull();
    expect(comboFromEvent(ev("NumpadEnter"))).toBeNull();
    expect(parseCombo("Ctrl+Alt+Numpad3")).toEqual({ code: "Numpad3", ctrl: true, alt: true, shift: false });
    expect(combo("F5", { ctrl: false, alt: true, shift: true })).toBe("Alt+Shift+F5");
  });

  it("etichette italiane per il badge", () => {
    expect(formatCombo("Shift+KeyF")).toBe("⇧F");
    expect(formatCombo("Ctrl+Semicolon")).toBe("Ctrl+Ò");
    expect(formatCombo("Equal")).toBe("Ì");
    expect(formatCombo("Numpad4")).toBe("Tn 4");
    expect(writesText("Shift+KeyF")).toBe(true);
    expect(writesText("Alt+KeyF")).toBe(false);
  });

  it("righe della tastiera di larghezza costante", () => {
    const w = (rows: { w?: number }[][]) => rows.map((r) => r.reduce((s, d) => s + (d.w ?? 1), 0));
    expect(new Set(w(MAIN_ROWS))).toEqual(new Set([15]));
    expect(new Set(w(NAV_ROWS))).toEqual(new Set([3]));
    expect(new Set(w(NUM_ROWS))).toEqual(new Set([4]));
    expect(ASSIGNABLE.size).toBe(90); // gli stessi 90 codici di CODES in src-tauri/src/keys/mod.rs
  });

  it("ricerca delle azioni per nome o ID", () => {
    const a = [
      { id: 40044, name: "Transport: Play/stop", keys: [] },
      { id: 40001, name: "Track: Insert new track", keys: [] },
      { id: 55825, name: "Script: bridge.lua", named: "_RS299c", keys: [] },
    ];
    expect(searchActions(a, "play stop").map((x) => x.id)).toEqual([40044]);
    expect(searchActions(a, "40001").map((x) => x.id)).toEqual([40001]);
    expect(searchActions(a, "_rs299").map((x) => x.id)).toEqual([55825]);
    expect(searchActions(a, "")).toEqual([]);
  });
});

describe("assegnazione con conflitti", () => {
  it("libera: assegna subito; usata in REAPER o già mappata: chiede conferma", async () => {
    useStore.setState({
      shortcuts: { "Ctrl+KeyT": [{ command: "40001", name: "Track: Insert new track" }] },
      keymap: [{ codice: "KeyQ", tipo: "plugin", ref: "7", nome: null }],
      assigning: null,
    });
    const target = { tipo: "plugin" as const, id: 1, nome: "ReaEQ" };
    useStore.getState().requestAssign("KeyW", target);
    expect(useStore.getState().assigning).toBeNull();
    expect(invoke).toHaveBeenCalledWith("keymap_set", { mapping: { codice: "KeyW", tipo: "plugin", ref: "1", nome: null, contesto: null } });

    useStore.getState().requestAssign("Ctrl+KeyT", target);
    expect(useStore.getState().assigning).toEqual({ target, codice: "Ctrl+KeyT" });

    useStore.setState({ assigning: null });
    useStore.getState().requestAssign("KeyQ", target);
    expect(useStore.getState().assigning?.codice).toBe("KeyQ");
    // riassegnare lo stesso plugin allo stesso tasto non è un conflitto
    expect(conflictsOf(useStore.getState(), "KeyQ", { tipo: "plugin", id: 7, nome: "x" }).mine).toBeNull();
  });
});

describe("varianti e take (iterazione 9)", () => {
  it("etichetta di una variante e destinazione take", () => {
    const lib = {
      plugin: [{ id: 7, nome: "Krush" }],
      tag: [], deck: [], preset: [],
      varianti: [{ id: 3, plugin_id: 7, nome: "Squeal", preset: "Squeal", fonte: "fabbrica" }],
    } as unknown as import("./library").Library;
    expect(mappingLabel({ codice: "F1", tipo: "variante_plugin", ref: "3", nome: null }, lib)).toBe("Krush · Squeal");
    expect(mappingLabel({ codice: "F2", tipo: "plugin", ref: "7", nome: null, contesto: "take" }, lib)).toBe("Krush · TAKE");
    expect(mappingLabel({ codice: "F3", tipo: "variante_plugin", ref: "99", nome: null }, lib)).toBe("variante 99");
  });
});
