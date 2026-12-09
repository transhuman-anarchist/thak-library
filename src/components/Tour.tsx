import { useEffect, useState } from "react";
import { useJoyride, STATUS, type Step, type TooltipRenderProps } from "react-joyride";
import { UiIcon } from "./icons";
import { tr } from "../lib/i18n";

/**
 * Tiene il riquadro sotto l'intestazione della vista (titolo, libro, stato): Floating UI lo
 * metterebbe sopra una zona alta come il pannello del rack, cioè sul titolo.
 */
function sottoTesta(sel: string) {
  return {
    name: "sottoTesta",
    fn: ({ x, y, rects }: { x: number; y: number; rects: { floating: { height: number } } }) => {
      const testa = document.querySelector(sel)?.getBoundingClientRect().bottom ?? 0;
      const max = window.innerHeight - rects.floating.height - 12;
      return { x, y: Math.max(testa + 10, Math.min(y, max)) };
    },
  };
}

/**
 * Tutorial guidato (React Joyride v3) nello stile della casa: riquadro col taglio a 45°,
 * titolo in gotico, pulsanti come il resto dell'app. Si apre dal libro nell'intestazione.
 * Esc chiude il tutorial senza uscire dalla vista.
 */
function Tip({ step, index, size, isLastStep, backProps, primaryProps, skipProps, tooltipProps, controls }: TooltipRenderProps) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation(); // l'Esc dell'app riporterebbe alla libreria
      e.preventDefault();
      controls.skip();
    };
    window.addEventListener("keydown", k, true);
    return () => window.removeEventListener("keydown", k, true);
  }, [controls]);
  return (
    <div {...tooltipProps} className="tour-tip">
      <div className="tour-tip-in">
        <div className="tour-tip-head">
          <span className="tour-tip-title">{step.title}</span>
          <span className="mono dust">{String(index + 1).padStart(2, "0")} / {String(size).padStart(2, "0")}</span>
        </div>
        <div className="tour-tip-body">{step.content}</div>
        <div className="tour-tip-foot">
          {!isLastStep && <button className="chip" {...skipProps}>{tr("Salta")}</button>}
          <span className="spacer" />
          {index > 0 && <button className="chip" {...backProps}>{tr("Indietro")}</button>}
          <div className="edge"><button className="btn primary" {...primaryProps}>{isLastStep ? tr("Fine") : tr("Avanti")}</button></div>
        </div>
      </div>
    </div>
  );
}

/** Tutorial pronto da montare: `Tour` va nel JSX, `start()` lo fa partire dal primo passo. */
export function useTour(steps: Step[], testa = ".live-bank-head") {
  const [run, setRun] = useState(false);
  const { Tour, controls } = useJoyride({
    run,
    steps,
    continuous: true,
    scrollToFirstStep: true,
    tooltipComponent: Tip,
    // la freccia non segue lo spostamento sotto la testata: la zona illuminata basta
    floatingOptions: { hideArrow: true, middleware: [sottoTesta(testa)] },
    options: {
      skipBeacon: true,
      overlayColor: "rgb(5 3 4 / 0.74)",
      arrowColor: "#5E2026",
      spotlightRadius: 0,
      spotlightPadding: 6,
      width: 400,
      zIndex: 70,
      dismissKeyAction: false,
      overlayClickAction: false,
      targetWaitTimeout: 600,
    },
    onEvent: (data) => {
      if (data.status === STATUS.FINISHED || data.status === STATUS.SKIPPED) setRun(false);
    },
  });
  const start = () => {
    if (run) controls.reset(true);
    else setRun(true);
  };
  return { Tour, start, running: run };
}

/** Il libro: un clic e parte il tutorial della vista. */
export function TourButton({ onClick, label = "Tutorial" }: { onClick: () => void; label?: string }) {
  return (
    <button className="back tour-book" data-tour="tutorial" title={tr("Tutorial: le funzioni principali, passo per passo")} onClick={onClick}>
      <UiIcon name="libro" size={16} />{tr(label)}
    </button>
  );
}
