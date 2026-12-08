import { invoke } from "@tauri-apps/api/core";
import { useStore } from "../store";

/** Thak al posto della casella FX di REAPER: accesa o spenta. */
export const casellaApi = {
  set: (on: boolean) => invoke<boolean>("casella_set", { on }),
  status: () => invoke<boolean>("casella_status"),
  hide: () => invoke<void>("casella_hide"),
};

/**
 * Comportamento della finestra "casella" (effetti e toni al posto del browser FX di REAPER): si
 * chiude come la casella di REAPER, con Esc o dopo un caricamento riuscito.
 */
export function setupCasella() {
  const hide = () => casellaApi.hide().catch(() => {});

  window.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || e.defaultPrevented) return;
    const st = useStore.getState();
    // Esc chiude prima menu, dialoghi e palette (ognuno col suo gestore), poi la finestra
    if (st.menu || st.dialog || st.paletteOpen || document.querySelector(".modal-back")) return;
    hide();
  });

  useStore.subscribe((s, prev) => {
    if (s.lastLoad && s.lastLoad !== prev.lastLoad) hide();
  });
}
