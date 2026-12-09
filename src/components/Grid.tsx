import { useEffect, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { Item } from "../lib/filter";
import type { Preset } from "../lib/library";
import { AddToneCard, Card, PresetCard } from "./Card";

const MIN_CARD = 176; // px, larghezza minima di una carta
const GAP = 16;
export const TEXT_H = 2 + 8 + 18 + 16 + 9; // bordi + padding + nome + marca

/** Larghezza disponibile dell'elemento, aggiornata al ridimensionamento. */
export function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [w, setW] = useState(0);
  useEffect(() => {
    if (!ref.current) return;
    // rimandato al frame successivo: evita il ciclo "ResizeObserver loop" quando compare la barra di scorrimento
    let raf = 0;
    const ro = new ResizeObserver(([e]) => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => setW(e.contentRect.width));
    });
    ro.observe(ref.current);
    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
    };
  }, []);
  return [ref, w] as const;
}

export function cardSize(width: number, min = MIN_CARD) {
  const cols = Math.max(1, Math.floor((width + GAP) / (min + GAP)));
  const cardW = (width - GAP * (cols - 1)) / cols;
  return { cols, cardW, cardH: Math.ceil((cardW - 2) * 0.75 + TEXT_H) };
}

/** Griglia virtualizzata per righe: nel DOM ci sono solo le righe visibili (fluida con migliaia di carte). */
/** `addTone`: prima carta col più per salvare un tono (ambito dei preset di tono). */
export function Grid({ items, presets = [], addTone = false }: { items: Item[]; presets?: Preset[]; addTone?: boolean }) {
  const [ref, width] = useWidth<HTMLDivElement>();
  // contentRect esclude già il padding del contenitore: è la larghezza utile
  const { cols, cardH } = cardSize(width);
  // i preset di tono vengono prima dei plugin, nella stessa griglia
  const extra = addTone ? 1 : 0;
  const total = extra + presets.length + items.length;
  const rows = Math.ceil(total / cols);
  const v = useVirtualizer({
    count: rows,
    getScrollElement: () => ref.current,
    estimateSize: () => cardH + GAP,
    overscan: 4,
  });
  useEffect(() => v.measure(), [cardH, v]);
  // entrata delle prime righe solo subito dopo il montaggio, non quando si scorre
  const [intro, setIntro] = useState(true);
  useEffect(() => {
    const t = setTimeout(() => setIntro(false), 600);
    return () => clearTimeout(t);
  }, []);

  return (
    <div className="scroll" ref={ref} role="grid">
      <div style={{ height: v.getTotalSize(), position: "relative" }}>
        {width > 0 &&
          v.getVirtualItems().map((r) => (
            <div
              key={r.key}
              className={intro && r.index < 6 ? "grid-row intro" : "grid-row"}
              role="row"
              style={{ animationDelay: intro ? `${r.index * 30}ms` : undefined, top: r.start, height: cardH, gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`, left: 0, right: 0 }}
            >
              {Array.from({ length: Math.min(cols, total - r.index * cols) }, (_, j) => {
                const k = r.index * cols + j;
                if (k < extra) return <AddToneCard key="nuovo-tono" />;
                const i = k - extra;
                if (i < presets.length) return <PresetCard key={`t${presets[i].id}`} pr={presets[i]} />;
                const it = items[i - presets.length];
                return <Card key={it.p.id} p={it.p} />;
              })}
            </div>
          ))}
      </div>
    </div>
  );
}
