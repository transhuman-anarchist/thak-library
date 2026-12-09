import { memo, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { captureApi, coverPluginId, imageFileToWebp, type Plugin, type Preset } from "../lib/library";
import { splitCats } from "../lib/filter";
import { formatCombo } from "../lib/keys";
import { useStore } from "../store";
import { InstrumentIcon, PlusIcon, StarIcon } from "./icons";
import { tr } from "../lib/i18n";

/** Lapide: compare finché non c'è la GUI catturata del plugin; se la cattura è fallita, il motivo è nel tooltip. */
export const Tombstone = ({ p }: { p: Plugin }) => (
  <div className="tomb" title={p.motivo ? tr("Cattura fallita: {m}", { m: p.motivo }) : undefined}>
    <div className="tomb-name">{p.nome}</div>
    <div className="tomb-cat">{splitCats(p.categoria).join(" · ") || p.formato}</div>
  </div>
);

/**
 * GUI generica di Windows (plugin di REAPER, JSFX con i soli cursori): grigia e uguale per tutti,
 * quindi la carta la mostra invertita e attenuata, come un disegno tecnico, con il nome sopra.
 */
const GenericCover = ({ p }: { p: Plugin }) => (
  <>
    <img className="generic" src={convertFileSrc(p.immagine!)} alt="" loading="lazy" draggable={false} />
    <div className="tomb over">
      <div className="tomb-name">{p.nome}</div>
      <div className="tomb-cat">{splitCats(p.categoria).join(" · ") || p.formato}</div>
    </div>
  </>
);

export const PLUGIN_MIME = "application/x-thak-plugin";

/** Un file trascinato da Esplora risorse (non una carta). */
const hasFiles = (e: React.DragEvent) => e.dataTransfer.types.includes("Files");

/** Immagine scelta dall'utente per un plugin: convertita in WebP e salvata; la cattura non la tocca più. */
export async function setPluginImage(id: number, file: File) {
  const st = useStore.getState();
  await st.run(async () => captureApi.imageSet(id, await imageFileToWebp(file)));
}

export const Card = memo(function Card({ p }: { p: Plugin }) {
  const selected = useStore((s) => s.selected === p.id);
  const set = useStore((s) => s.set);
  const toggleFavorite = useStore((s) => s.toggleFavorite);
  const loadPlugin = useStore((s) => s.loadPlugin);
  const flash = useStore((s) => (s.flash?.id === p.id ? s.flash.n : 0));
  // tasto mappato: badge in alto a destra (design §5)
  const key = useStore((s) => s.keymap.find((m) => m.tipo === "plugin" && m.ref === String(p.id))?.codice);
  const nVar = useStore((s) => s.lib.varianti.filter((v) => v.plugin_id === p.id).length);
  const [dropping, setDropping] = useState(false);

  return (
    <div
      key={flash /* nuova chiave = l'animazione del lampo riparte */}
      className={`card${p.stato === "mancante" ? " missing" : ""}${flash ? " flash" : ""}${dropping ? " img-drop" : ""}`}
      tabIndex={0}
      role="gridcell"
      aria-selected={selected}
      title={`${p.chiave}\n${tr("Clic: traccia selezionata · Alt+clic: item selezionato (take FX)")}`}
      draggable
      onDragStart={(e) => {
        e.dataTransfer.setData(PLUGIN_MIME, String(p.id));
        e.dataTransfer.effectAllowed = "copy";
      }}
      onFocus={() => set({ selected: p.id })}
      onClick={(e) => {
        set({ selected: p.id });
        loadPlugin(p.id, e.altKey ? "take" : "track");
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter") loadPlugin(p.id, e.altKey ? "take" : "track");
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        set({ selected: p.id, menu: { x: e.clientX, y: e.clientY, kind: "plugin", id: p.id } });
      }}
      onDragOver={(e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = "copy";
        setDropping(true);
      }}
      onDragLeave={() => setDropping(false)}
      onDrop={(e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        setDropping(false);
        const f = e.dataTransfer.files[0];
        if (f) setPluginImage(p.id, f);
      }}
    >
      <div className="card-in">
        <div className="cover">
          {p.immagine && p.immagine_generica ? (
            <GenericCover p={p} />
          ) : p.immagine ? (
            <img src={convertFileSrc(p.immagine)} alt="" loading="lazy" draggable={false} />
          ) : (
            <Tombstone p={p} />
          )}
          {p.stato === "mancante" && <div className="miss-line" />}
        </div>
        <button
          className={`star${p.preferito ? " on" : ""}`}
          aria-label={p.preferito ? tr("Togli dai preferiti") : tr("Aggiungi ai preferiti")}
          onClick={(e) => {
            e.stopPropagation();
            toggleFavorite(p.id);
          }}
        >
          <StarIcon filled={p.preferito} />
        </button>
        {key && <span className="badge tr" title={tr("Tasto: {k}", { k: formatCombo(key) })}>{formatCombo(key)}</span>}
        <div className="card-txt">
          <div className="card-name">{p.nome}</div>
          <div className="card-sub">
            {p.marca ?? "—"} · {p.formato}
            {nVar > 0 ? ` · ${nVar} VAR` : ""}
            {p.stato === "mancante" ? ` · ${tr("MANCANTE")}` : ""}
          </div>
        </div>
      </div>
    </div>
  );
});

export const PRESET_MIME = "application/x-thak-preset";

/** Prima carta dei preset di tono: solo un più, salva un tono nuovo dalla traccia selezionata. */
export function AddToneCard() {
  const set = useStore((s) => s.set);
  const open = () => set({ dialog: { kind: "salva" } });
  return (
    <div
      className="card preset add-tone"
      tabIndex={0}
      role="gridcell"
      title={tr("Salva tono dalla traccia selezionata")}
      aria-label={tr("Salva tono dalla traccia selezionata")}
      onClick={open}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          open();
        }
      }}
    >
      <div className="card-in">
        <PlusIcon size={44} />
      </div>
    </div>
  );
}

/**
 * Carta preset di tono (design §5): stessa forma della carta plugin, bordo sinistro di 2 px in
 * `--nebula`, copertina dalla GUI del plugin scelto (lapide finché non ci sono le immagini),
 * badge con la lunghezza della catena, strumento e numero di varianti sotto il nome.
 */
export const PresetCard = memo(function PresetCard({ pr }: { pr: Preset }) {
  const set = useStore((s) => s.set);
  const loadPreset = useStore((s) => s.loadPreset);
  const toggle = useStore((s) => s.togglePresetFavorite);
  const flash = useStore((s) => (s.flashPreset?.id === pr.id ? s.flashPreset.n : 0));
  const coverId = coverPluginId(pr);
  const cover = useStore((s) => (coverId != null ? s.lib.plugin.find((p) => p.id === coverId)?.immagine ?? null : null));
  const key = useStore((s) => s.keymap.find((m) => m.tipo === "preset" && m.ref === String(pr.id))?.codice);
  const first = pr.varianti[0];
  const missing = !first || first.mancante;

  return (
    <div
      key={flash}
      className={`card preset${missing ? " missing" : ""}${flash ? " flash" : ""}`}
      tabIndex={0}
      role="gridcell"
      title={first ? `FXChains/${first.path}` : pr.nome}
      draggable
      onDragStart={(e) => {
        e.dataTransfer.setData(PRESET_MIME, String(pr.id));
        e.dataTransfer.effectAllowed = "copy";
      }}
      onClick={(e) => loadPreset(pr.id, null, undefined, false, e.altKey ? "take" : "track")}
      onKeyDown={(e) => {
        if (e.key === "Enter") loadPreset(pr.id, null, undefined, false, e.altKey ? "take" : "track");
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        set({ menu: { x: e.clientX, y: e.clientY, kind: "preset", id: pr.id } });
      }}
    >
      <div className="card-in">
        <div className="cover">
          {cover ? (
            <img src={convertFileSrc(cover)} alt="" loading="lazy" draggable={false} />
          ) : (
            <div className="tomb">
              <div className="tomb-name">{pr.nome}</div>
              <div className="tomb-cat">{pr.strumento.toUpperCase()}</div>
            </div>
          )}
          {missing && <div className="miss-line" />}
          <span className="badge br">{first?.fx.length ?? 0} FX</span>
        </div>
        <button
          className={`star${pr.preferito ? " on" : ""}`}
          aria-label={pr.preferito ? tr("Togli dai preferiti") : tr("Aggiungi ai preferiti")}
          onClick={(e) => {
            e.stopPropagation();
            toggle(pr.id);
          }}
        >
          <StarIcon filled={pr.preferito} />
        </button>
        {key && <span className="badge tr" title={tr("Tasto: {k}", { k: formatCombo(key) })}>{formatCombo(key)}</span>}
        <div className="card-txt">
          <div className="card-name">{pr.nome}</div>
          <div className="card-sub preset-sub">
            <InstrumentIcon strumento={pr.strumento} size={11} />
            {tr(pr.strumento[0].toUpperCase() + pr.strumento.slice(1))} · {pr.varianti.length} VAR{missing ? ` · ${tr("FILE MANCANTE")}` : ""}
          </div>
        </div>
      </div>
    </div>
  );
});
