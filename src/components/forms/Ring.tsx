import { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { formsApi, type Voce } from "../../lib/forms";
import { Monogram } from "../icons";
import { tr } from "../../lib/i18n";

/**
 * Anello (design §6, "Anello: specifica"): disco di 8 settori attorno al cursore. Un tocco della
 * scorciatoia lo apre e resta aperto (non si tiene premuto): il backend segue il cursore; qui si
 * disegna e si inoltrano frecce, numeri, Invio, Esc e clic. Finestra 360×420, trasparente: il
 * centro del disco è a (180, 180).
 */
const C = 180;
const R = 128; // raggio esterno
const HUB = 38; // raggio del mozzo col marchio
const THUMB_R = 153; // miniature appena fuori dal bordo

const pt = (deg: number, r: number) => {
  const a = (deg * Math.PI) / 180;
  return [C + r * Math.sin(a), C - r * Math.cos(a)] as const;
};

function sectorPath(i: number) {
  const a0 = i * 45 - 22.5;
  const a1 = a0 + 45;
  const [x0, y0] = pt(a0, HUB);
  const [x1, y1] = pt(a0, R);
  const [x2, y2] = pt(a1, R);
  const [x3, y3] = pt(a1, HUB);
  return `M${x0} ${y0} L${x1} ${y1} A${R} ${R} 0 0 1 ${x2} ${y2} L${x3} ${y3} A${HUB} ${HUB} 0 0 0 ${x0} ${y0} Z`;
}

/** Nome su due righe al massimo, tagliato: nel settore c'è posto per ~11 caratteri per riga. */
function lines(nome: string): string[] {
  const words = nome.split(/\s+/);
  const out: string[] = [];
  let cur = "";
  for (const w of words) {
    if ((cur + " " + w).trim().length <= 11) cur = (cur + " " + w).trim();
    else {
      if (cur) out.push(cur);
      cur = w;
    }
  }
  if (cur) out.push(cur);
  const two = out.slice(0, 2).map((l) => (l.length > 11 ? l.slice(0, 10) + "…" : l));
  if (out.length > 2) two[1] = two[1].slice(0, 10) + "…";
  return two;
}

export function Ring() {
  const [items, setItems] = useState<(Voce | null)[]>(Array(8).fill(null));
  const [sel, setSel] = useState<number | null>(null);
  const [n, setN] = useState(0); // a ogni apertura l'animazione riparte

  useEffect(() => {
    formsApi.ringList().then(setItems).catch(() => {});
    const unOpen = listen<(Voce | null)[]>("ring-open", (e) => {
      setItems(e.payload);
      setSel(null);
      setN((x) => x + 1);
    });
    const unSel = listen<number | null>("ring-select", (e) => setSel(e.payload));
    const keys = (e: KeyboardEvent) => {
      const k = { ArrowRight: "next", ArrowLeft: "prev", ArrowUp: "up", ArrowDown: "down", Escape: "cancel" } as const;
      const cmd = k[e.key as keyof typeof k];
      if (cmd) {
        e.preventDefault();
        formsApi.ringInput(cmd);
      } else if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        formsApi.ringInput("pick", sel ?? undefined);
      } else if (/^[1-8]$/.test(e.key)) {
        // 1 = in alto, poi in senso orario
        e.preventDefault();
        formsApi.ringInput("pick", Number(e.key) - 1);
      }
    };
    // clic fuori dall'Anello (la finestra perde il fuoco): si chiude senza caricare
    const blur = () => formsApi.ringInput("cancel");
    window.addEventListener("keydown", keys);
    window.addEventListener("blur", blur);
    return () => {
      unOpen.then((f) => f());
      unSel.then((f) => f());
      window.removeEventListener("keydown", keys);
      window.removeEventListener("blur", blur);
    };
  }, [sel]);

  const cur = sel != null ? items[sel] : null;
  return (
    <div className="ring" key={n}>
      <svg width="360" height="360" viewBox="0 0 360 360">
        <circle cx={C} cy={C} r={R + 1} className="ring-disk" />
        {items.map((v, i) => {
          const mid = i * 45;
          const [tx, ty] = pt(mid, (HUB + R) / 2 + 4);
          const [mx, my] = pt(mid, THUMB_R);
          const ls = v ? lines(v.nome) : ["—"];
          return (
            <g
              key={i}
              className={`ring-sec${sel === i ? " on" : ""}${v ? "" : " empty"}`}
              style={{ animationDelay: `${i * 10}ms` }}
              onMouseDown={(e) => {
                e.preventDefault();
                formsApi.ringInput("pick", i);
              }}
            >
              <path d={sectorPath(i)} />
              <text x={tx} y={ty - (ls.length - 1) * 6.5} textAnchor="middle" dominantBaseline="middle">
                {ls.map((l, j) => (
                  <tspan key={j} x={tx} dy={j ? 13 : 0}>{l}</tspan>
                ))}
              </text>
              {v?.immagine && (
                <g className={v.generica ? "ring-thumb generic" : "ring-thumb"}>
                  <clipPath id={`th${i}`}><rect x={mx - 18} y={my - 13.5} width="36" height="27" /></clipPath>
                  <image href={convertFileSrc(v.immagine)} x={mx - 18} y={my - 13.5} width="36" height="27" preserveAspectRatio="xMidYMin slice" clipPath={`url(#th${i})`} />
                  <rect x={mx - 18} y={my - 13.5} width="36" height="27" className="ring-thumb-edge" />
                </g>
              )}
            </g>
          );
        })}
        <circle cx={C} cy={C} r={HUB} className="ring-hub" onMouseDown={(e) => { e.preventDefault(); formsApi.ringInput("cancel"); }} />
        <g transform={`translate(${C - 18} ${C - 18})`} className="ring-mark" pointerEvents="none">
          <Monogram size={36} />
        </g>
      </svg>
      <div className="ring-name">
        {cur ? (
          <>
            <span className={cur.tipo === "preset" ? "nebula" : ""}>{cur.tipo === "preset" ? "◆ " : ""}</span>
            {cur.nome}
          </>
        ) : (
          <span className="dust">{items.some(Boolean) ? tr("Clic, Invio o 1–8 · Esc chiude") : tr("Anello vuoto: metti le voci dal menu delle carte")}</span>
        )}
      </div>
    </div>
  );
}
