import React from "react";
import { StageWindow } from "./components/Stage";
import ReactDOM from "react-dom/client";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
// Fonti incluse nell'app (OFL), nessun caricamento da rete
import "@fontsource/grenze-gotisch/700.css";
import "@fontsource/grenze-gotisch/800.css";
import "@fontsource/texturina/400.css";
import "@fontsource/texturina/500.css";
import "@fontsource/texturina/600.css";
import "@fontsource/new-rocker/400.css";
import "@fontsource/big-shoulders-display/700";
import "@fontsource/big-shoulders-display/800";
import "@fontsource/big-shoulders-text/500";
import "@fontsource/big-shoulders-text/600";
import "@fontsource/big-shoulders-text/700";
import "./styles/app.css";
import App from "./App";
import { Mini } from "./components/forms/Mini";
import { Ring } from "./components/forms/Ring";
import { Sidecar } from "./components/forms/Sidecar";
import { LiveScreen } from "./components/Live";
import { Casella } from "./components/forms/Casella";
import { setupCasella } from "./lib/casella";

// Stesso frontend per tutte le finestre: la forma si riconosce dall'etichetta della finestra
// (main, sidecar, mini, anello, live: vedi tauri.conf.json; casella la crea il backend).
let label = "main";
try {
  label = getCurrentWebviewWindow().label;
} catch {
  // fuori da Tauri (prove nel browser): finestra piena
}
document.documentElement.dataset.form = label;
// Tasto destro: niente menu di serie di WebView2 (Indietro, Aggiorna, Ispeziona…), che con l'app
// non c'entra. Resta nei campi di testo, per copia e incolla; i menu di Thak (carte, deck, tag)
// hanno i loro gestori.
window.addEventListener("contextmenu", (e) => {
  if ((e.target as HTMLElement | null)?.closest?.("input, textarea, [contenteditable=\"true\"]")) return;
  e.preventDefault();
});
// al posto della casella FX di REAPER: effetti e toni, in una finestra che si chiude come una casella
if (label === "casella") setupCasella();
const root = label === "casella" ? <Casella /> : label === "sidecar" ? <Sidecar /> : label === "mini" ? <Mini /> : label === "anello" ? <Ring /> : label === "live" ? <LiveScreen /> : label === "palco" ? <StageWindow /> : <App />;

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(<React.StrictMode>{root}</React.StrictMode>);
