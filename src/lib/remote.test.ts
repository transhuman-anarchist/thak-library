import { describe, expect, it } from "vitest";
import { formatMidi } from "./remote";

describe("MIDI", () => {
  it("codici leggibili, con C4 = nota 60 come in REAPER", () => {
    expect(formatMidi("nota:1:60")).toBe("NOTA C4 · CH 1");
    expect(formatMidi("nota:10:37")).toBe("NOTA C#2 · CH 10");
    expect(formatMidi("nota:1:0")).toBe("NOTA C-1 · CH 1");
    expect(formatMidi("cc:2:20")).toBe("CC 20 · CH 2");
    expect(formatMidi("pc:1:5")).toBe("PC 5 · CH 1");
  });
});
