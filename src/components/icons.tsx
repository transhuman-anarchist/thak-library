// Icone a linea sottile, geometriche (design §1–2).
const base = { fill: "none", stroke: "currentColor", strokeWidth: 1.25, strokeLinecap: "square" as const };

export const StarIcon = ({ filled = false, size = 14 }: { filled?: boolean; size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden>
    <path d="M8 1.5l1.9 4.2 4.6.5-3.4 3.1 1 4.5L8 11.5l-4.1 2.3 1-4.5L1.5 6.2l4.6-.5z" {...base} fill={filled ? "currentColor" : "none"} strokeLinejoin="miter" />
  </svg>
);

export const PinIcon = ({ size = 12 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden>
    <path d="M6 2h4l-.5 4 2.5 2.5H4L6.5 6zM8 8.5V14" {...base} />
  </svg>
);

export const PlusIcon = ({ size = 12 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden>
    <path d="M8 2v12M2 8h12" {...base} />
  </svg>
);

/** Icone di navigazione e comandi: stessa linea sottile, griglia 16. */
const UI_PATHS = {
  griglia: "M2 2h5v5H2zM9 2h5v5H9zM2 9h5v5H2zM9 9h5v5H9z",
  scaffali: "M2 3h12M2 8h12M2 13h12M4 3v3M8 3v3M5 8v3M10 8v3",
  mappatura: "M1.5 4h13v8h-13zM4 6.5h1M7 6.5h1M10 6.5h1M4.5 9.5h7",
  salute: "M1 8h3.5l1.5-4 3 8 1.5-4H15",
  live: "M2 6v4M5 4v8M8 2v12M11 4v8M14 6v4",
  telecomando: "M5 1.5h6v13H5zM7 12h2M7 4h2",
  copertine: "M1.5 4h3l1-1.5h5l1 1.5h3v9.5h-13zM8 6.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 1 0 0-5",
  sostieni: "M8 13.5S2 10 2 6a3 3 0 0 1 6-1.2A3 3 0 0 1 14 6c0 4-6 7.5-6 7.5z",
  impostazioni: "M2 4h7M12 4h2M2 12h2M7 12h7M9 2.5v3M7 10.5v3M2 8h3M8 8h6M5 6.5v3",
  cerca: "M7 2.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 1 0 0-9M10.5 10.5L14 14",
  indietro: "M10 3L5 8l5 5",
  libro: "M8 4.5C6.5 3 4 2.6 1.5 3v10c2.5-.4 5 0 6.5 1.5 1.5-1.5 4-1.9 6.5-1.5V3C12 2.6 9.5 3 8 4.5zM8 4.5v10M3.5 5.5c1.2 0 2.4.3 3 .8M3.5 8c1.2 0 2.4.3 3 .8M12.5 5.5c-1.2 0-2.4.3-3 .8",
};
export type UiIconName = keyof typeof UI_PATHS;
export const UiIcon = ({ name, size = 14 }: { name: UiIconName; size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden className="ui-icon">
    <path d={UI_PATHS[name]} {...base} />
  </svg>
);

/** Icone degli strumenti dei preset di tono (carta preset, design §5). */
const INSTRUMENT_PATHS: Record<string, string> = {
  basso: "M3 13l7-7M9 3l4 4M8.5 4.5l3 3M4.5 9.5l2 2", // manico con meccaniche
  chitarra: "M3 13l6-6M10 2l4 4M5 8.5a2.5 2.5 0 1 0 2.5 2.5",
  voce: "M6 2h4v6H6zM4 7a4 4 0 0 0 8 0M8 11v3M5.5 14h5", // microfono
  batteria: "M2 6h12v5H2zM2 6l2-2h8l2 2M4 11v3M12 11v3", // fusto
  bus: "M2 4h12M2 8h12M2 12h12M5 2v12", // linee di bus
  master: "M4 2v12M8 2v12M12 2v12M2.5 10h3M6.5 5h3M10.5 8h3", // fader
  altro: "M8 2l5 3v6l-5 3-5-3V5z",
};

export const InstrumentIcon = ({ strumento, size = 12 }: { strumento: string; size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden>
    <path d={INSTRUMENT_PATHS[strumento] ?? INSTRUMENT_PATHS.altro} {...base} />
  </svg>
);

/** Ornamento dello stato vuoto: geometria radiale da tavola di progetto (un solo ornamento per schermata). */
export const RadialOrnament = () => (
  <svg width="160" height="160" viewBox="0 0 160 160" aria-hidden style={{ color: "var(--line-hi)" }}>
    <g fill="none" stroke="currentColor" strokeWidth="1">
      <circle cx="80" cy="80" r="70" />
      <circle cx="80" cy="80" r="46" strokeDasharray="2 4" />
      <circle cx="80" cy="80" r="22" />
      {Array.from({ length: 8 }, (_, i) => {
        const a = (i * Math.PI) / 4;
        return <line key={i} x1={80 + 22 * Math.cos(a)} y1={80 + 22 * Math.sin(a)} x2={80 + 78 * Math.cos(a)} y2={80 + 78 * Math.sin(a)} />;
      })}
      <path d="M80 4v8M80 148v8M4 80h8M148 80h8" stroke="var(--signal)" />
    </g>
  </svg>
);

/**
 * Marchio (design §8): T e L intrecciate dentro un cerchio, con 8 spine geometriche regolari.
 * Disegno originale su griglia di 2 unità; `spines={false}` per la versione semplificata.
 */
export const Monogram = ({ size = 40, spines = true }: { size?: number; spines?: boolean }) => (
  <svg width={size} height={size} viewBox="-32 -32 64 64" aria-hidden>
    <g fill="none" stroke="currentColor" strokeLinecap="square">
      <circle r="20" strokeWidth="1.5" />
      {spines &&
        Array.from({ length: 8 }, (_, i) => (
          <path key={i} d="M-3 -21 L0 -30 L3 -21" strokeWidth="1.2" strokeLinejoin="miter" transform={`rotate(${i * 45})`} />
        ))}
      {/* T: traversa e fusto; la L passa sopra il fusto, staccata da un contorno del colore di fondo */}
      <path d="M-11 -10 H11 M0 -10 V12" strokeWidth="3" />
      <path d="M-6 -3 V11 H9" stroke="var(--hull)" strokeWidth="7" />
      <path d="M-6 -3 V11 H9" strokeWidth="3" />
    </g>
  </svg>
);
