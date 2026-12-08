import { invoke } from "@tauri-apps/api/core";

/** Procedura guidata, backup e avvio con Windows (iterazione 12). Tipi speculari a `setup.rs`. */

export interface SetupInfo {
  resource_dir: string | null;
  resource_valid: boolean;
  /** `assente`, `nostro` (punta a Scripts\thak-library), `altro` (punta altrove). */
  avvio: "assente" | "nostro" | "altro";
  avvio_dir: string | null;
  ponte_installato: boolean;
  ponte_versione_installata: string | null;
  ponte_versione_inclusa: string;
  completata: boolean;
  avvio_windows: boolean;
  ultimo_backup: number | null;
  collegato: boolean;
  ponte_in_esecuzione: string | null;
  proposta: string | null;
}

export const setupApi = {
  status: () => invoke<SetupInfo>("setup_status"),
  install: () => invoke<string>("setup_install"),
  finish: (done: boolean) => invoke<void>("setup_finish", { done }),
  remove: () => invoke<string[]>("setup_remove"),
  setResourceDir: (path: string) => invoke<unknown>("index_set_resource_dir", { path }),
  backup: (path: string) => invoke<void>("db_backup", { path }),
  backupNow: () => invoke<string>("db_backup_now"),
  autostart: (on: boolean) => invoke<boolean>("autostart_set", { on }),
  dataDir: () => invoke<string>("app_data_dir"),
};

/** Il ponte è a posto: installato da noi, avviato da __startup.lua e alla versione inclusa nell'app. */
export function bridgeReady(s: SetupInfo): boolean {
  return s.avvio === "nostro" && s.ponte_installato && s.ponte_versione_installata === s.ponte_versione_inclusa;
}

/** Nome di file proposto per l'esportazione del DB. */
export function backupName(now = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `thak-library-${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}.db`;
}
