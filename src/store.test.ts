import { beforeEach, describe, expect, it, vi } from "vitest";

// Il backend Tauri è finto: ogni caricamento resta in sospeso finché il test non lo risolve.
const pending: Array<() => void> = [];
const invoke = vi.fn((cmd: string, _args?: unknown) =>
  cmd === "load_plugin"
    ? new Promise((res) => pending.push(() => res({ track_guid: "{T}", track_name: "T", track_created: false, fx_guid: "{F}", fx_name: "X", ms: 1 })))
    : Promise.resolve(null),
);
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args: unknown) => invoke(cmd, args) }));

const { useStore } = await import("./store");
const loads = () => invoke.mock.calls.filter(([c]) => c === "load_plugin").length;

describe("clic ripetuti sulla stessa carta", () => {
  beforeEach(() => {
    invoke.mockClear();
    pending.length = 0;
    useStore.setState({ pending: [], loading: 0 });
  });

  it("si ignorano mentre il caricamento è in corso, poi si accettano di nuovo", async () => {
    const st = useStore.getState();
    const a = st.loadPlugin(1);
    st.loadPlugin(1);
    st.loadPlugin(1);
    expect(loads()).toBe(1);

    st.loadPlugin(2); // un'altra carta va comunque in coda
    expect(loads()).toBe(2);

    pending[0]();
    await a;
    useStore.getState().loadPlugin(1);
    expect(loads()).toBe(3);
  });
});
