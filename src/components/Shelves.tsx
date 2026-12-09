import { useEffect, useMemo } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { shelves, type Item } from "../lib/filter";
import { useStore } from "../store";
import { Card } from "./Card";
import { cardSize, TEXT_H, useWidth } from "./Grid";
import { tr } from "../lib/i18n";

const PER_SHELF = 24; // carte per riga; il resto si vede con TUTTI
const HEAD = 28;
const GAP = 16;

/** Scaffali: una riga per categoria, scorrimento orizzontale; righe virtualizzate in verticale. */
export function Shelves({ items }: { items: Item[] }) {
  const set = useStore((s) => s.set);
  const rows = useMemo(() => shelves(items), [items]);
  const [ref, width] = useWidth<HTMLDivElement>();
  const colW = Math.min(cardSize(width, 168).cardW, 220);
  const cardH = Math.ceil((colW - 2) * 0.75 + TEXT_H);
  const rowH = HEAD + cardH + 8 + 8 + GAP; // titolo + carte + spazio per la barra di scorrimento
  const v = useVirtualizer({ count: rows.length, getScrollElement: () => ref.current, estimateSize: () => rowH, overscan: 2 });
  // l'altezza delle righe dipende dalla larghezza, nota solo dopo il primo disegno: senza ricalcolo gli scaffali si sovrappongono
  useEffect(() => v.measure(), [rowH, v]);

  return (
    <div className="scroll" ref={ref}>
      <div style={{ height: v.getTotalSize(), position: "relative" }}>
        {width > 0 &&
          v.getVirtualItems().map((r) => {
            const s = rows[r.index];
            return (
              <section key={s.nome} className="shelf" style={{ top: r.start, height: rowH - GAP, left: 0, right: 0 }}>
                <div className="shelf-head">
                  <span className="title">{tr(s.nome)}</span>
                  <span className="mono dust">{s.items.length}</span>
                  {s.items.length > PER_SHELF && (
                    <button
                      className="chip more"
                      onClick={() => set({ scope: { kind: "categoria", nome: s.nome }, view: "griglia" })}
                    >
                      {tr("TUTTI")} {s.items.length} →
                    </button>
                  )}
                </div>
                <div className="shelf-strip" style={{ gridAutoColumns: `${colW}px`, gridTemplateRows: `${cardH}px` }}>
                  {s.items.slice(0, PER_SHELF).map((it) => (
                    <Card key={it.p.id} p={it.p} />
                  ))}
                </div>
              </section>
            );
          })}
      </div>
    </div>
  );
}
