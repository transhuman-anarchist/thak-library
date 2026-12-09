import { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Motore, adatta, parseDoc, showApi, type Livello, type Scena, type ShowDoc, type Sorgente } from "../lib/show";
import { tr } from "../lib/i18n";

/**
 * Palco: le grafiche dello show in WebGL2. Ogni livello è un quadrato a schermo intero con la sua
 * texture (immagine, video, colore o testo) e i parametri del motore delle reazioni nello shader.
 * La stessa vista fa da anteprima nella console (`anteprima`).
 */

const VERT = `#version 300 es
in vec2 a; out vec2 v;
void main() { v = a * 0.5 + 0.5; gl_Position = vec4(a, 0.0, 1.0); }`;

const FRAG = `#version 300 es
precision highp float;
in vec2 v; out vec4 o;
uniform sampler2D t;
uniform vec2 fit, shake;
uniform float zoom, rot, glitch, rgb, inv, flash, dark, tint, opac, blur, time;
uniform vec3 tcol;
uniform bool contain;
float h(float n) { return fract(sin(n) * 43758.5453); }
vec4 tap(vec2 uv) { return texture(t, uv); }
void main() {
  vec2 p = v - 0.5 - shake;
  float c = cos(rot), s = sin(rot);
  p = mat2(c, -s, s, c) * p / zoom;
  float row = floor(v.y * 28.0);
  float slice = step(0.55, h(row * 1.7 + floor(time * 18.0)));
  p.x += (h(row + floor(time * 30.0)) - 0.5) * glitch * 0.3 * slice;
  vec2 uv = p * fit + 0.5;
  if (contain && (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0)) { o = vec4(0.0); return; }
  vec4 col = tap(uv);
  if (blur > 0.001) {
    vec2 d = vec2(blur * 0.012);
    col = (col * 4.0 + tap(uv + vec2(d.x, 0)) + tap(uv - vec2(d.x, 0)) + tap(uv + vec2(0, d.y)) + tap(uv - vec2(0, d.y))
      + tap(uv + d) + tap(uv - d) + tap(uv + vec2(d.x, -d.y)) + tap(uv - vec2(d.x, -d.y))) / 12.0;
  }
  if (rgb > 0.0001) { col.r = tap(uv + vec2(rgb, 0)).r; col.b = tap(uv - vec2(rgb, 0)).b; }
  col.rgb = mix(col.rgb, tcol, tint);
  col.rgb = mix(col.rgb, 1.0 - col.rgb, inv);
  col.rgb = mix(col.rgb, vec3(1.0), flash);
  col.rgb *= 1.0 - dark;
  float a = col.a * opac;
  o = vec4(col.rgb * a, a);
}`;

const VIDEO = /\.(mp4|webm|mov|m4v|mkv|ogv)$/i;

interface Tex {
  tex: WebGLTexture;
  w: number;
  h: number;
  video?: HTMLVideoElement;
  pronta: boolean;
}

function hexRgb(hex: string): [number, number, number] {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  const n = m ? parseInt(m[1], 16) : 0xffffff;
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

class Renderer {
  private gl: WebGL2RenderingContext;
  private prog: WebGLProgram;
  private u: Record<string, WebGLUniformLocation | null> = {};
  private tex = new Map<string, Tex>();

  constructor(private canvas: HTMLCanvasElement, private mediaDir: string) {
    const gl = canvas.getContext("webgl2", { premultipliedAlpha: true, antialias: false, powerPreference: "high-performance" });
    if (!gl) throw new Error(tr("WebGL2 non disponibile"));
    this.gl = gl;
    const sh = (type: number, src: string) => {
      const s = gl.createShader(type)!;
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? "shader");
      return s;
    };
    const p = gl.createProgram()!;
    gl.attachShader(p, sh(gl.VERTEX_SHADER, VERT));
    gl.attachShader(p, sh(gl.FRAGMENT_SHADER, FRAG));
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? "programma");
    this.prog = p;
    gl.useProgram(p);
    for (const n of ["t", "fit", "shake", "zoom", "rot", "glitch", "rgb", "inv", "flash", "dark", "tint", "opac", "blur", "time", "tcol", "contain"]) this.u[n] = gl.getUniformLocation(p, n);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    const loc = gl.getAttribLocation(p, "a");
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
    gl.enable(gl.BLEND);
  }

  private newTex(): WebGLTexture {
    const gl = this.gl;
    const t = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([0, 0, 0, 0]));
    return t;
  }

  private upload(t: Tex, src: TexImageSource) {
    const gl = this.gl;
    gl.bindTexture(gl.TEXTURE_2D, t.tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, src);
  }

  /** Texture di un file della cartella dello show (immagine o video, caricata una volta). */
  private media(name: string): Tex {
    let t = this.tex.get("m:" + name);
    if (t) return t;
    t = { tex: this.newTex(), w: 1, h: 1, pronta: false };
    this.tex.set("m:" + name, t);
    const url = convertFileSrc(`${this.mediaDir}\\${name}`);
    const tt = t;
    if (VIDEO.test(name)) {
      const v = document.createElement("video");
      v.src = url;
      v.muted = true;
      v.loop = true;
      v.playsInline = true;
      v.crossOrigin = "anonymous";
      v.addEventListener("loadeddata", () => {
        tt.w = v.videoWidth;
        tt.h = v.videoHeight;
        tt.pronta = true;
      });
      v.play().catch(() => {});
      t.video = v;
    } else {
      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = () => {
        tt.w = img.naturalWidth;
        tt.h = img.naturalHeight;
        this.upload(tt, img);
        tt.pronta = true;
      };
      img.src = url;
    }
    return t;
  }

  private colore(hex: string): Tex {
    let t = this.tex.get("c:" + hex);
    if (t) return t;
    const [r, g, b] = hexRgb(hex);
    t = { tex: this.newTex(), w: 1, h: 1, pronta: true };
    this.gl.bindTexture(this.gl.TEXTURE_2D, t.tex);
    this.gl.texImage2D(this.gl.TEXTURE_2D, 0, this.gl.RGBA, 1, 1, 0, this.gl.RGBA, this.gl.UNSIGNED_BYTE, new Uint8Array([r * 255, g * 255, b * 255, 255]));
    this.tex.set("c:" + hex, t);
    return t;
  }

  private testo(text: string, hex: string): Tex {
    const key = `t:${hex}:${text}`;
    let t = this.tex.get(key);
    if (t) return t;
    const c = document.createElement("canvas");
    c.width = 1920;
    c.height = 1080;
    const g = c.getContext("2d")!;
    g.fillStyle = hex;
    g.textAlign = "center";
    g.textBaseline = "middle";
    const righe = text.split("\n");
    let size = 220;
    g.font = `800 ${size}px "Grenze Gotisch", serif`;
    while (size > 40 && (righe.some((r) => g.measureText(r).width > 1760) || righe.length * size * 1.1 > 1000)) {
      size -= 10;
      g.font = `800 ${size}px "Grenze Gotisch", serif`;
    }
    righe.forEach((r, i) => g.fillText(r, 960, 540 + (i - (righe.length - 1) / 2) * size * 1.1));
    t = { tex: this.newTex(), w: 1920, h: 1080, pronta: true };
    this.upload(t, c);
    // le texture di testo cambiano col testo: si tengono le ultime, non tutte
    if ([...this.tex.keys()].filter((k) => k.startsWith("t:")).length > 32) {
      for (const k of this.tex.keys()) if (k.startsWith("t:")) { this.gl.deleteTexture(this.tex.get(k)!.tex); this.tex.delete(k); break; }
    }
    this.tex.set(key, t);
    return t;
  }

  private texture(l: Livello, idx: number, scena: Scena): Tex | null {
    if (l.tipo === "colore") return this.colore(l.colore);
    if (l.tipo === "testo") return this.testo(l.testo.split("{scena}").join(scena.nome), l.colore);
    const name = l.media[idx];
    if (!name) return null;
    const t = this.media(name);
    if (t.video && t.pronta && t.video.readyState >= 2) this.upload(t, t.video);
    return t.pronta ? t : null;
  }

  frame(scene: { scena: Scena; alfa: number }[], motore: Motore, ora: number) {
    const gl = this.gl;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const W = Math.max(1, Math.round(this.canvas.clientWidth * dpr));
    const H = Math.max(1, Math.round(this.canvas.clientHeight * dpr));
    if (this.canvas.width !== W || this.canvas.height !== H) {
      this.canvas.width = W;
      this.canvas.height = H;
    }
    gl.viewport(0, 0, W, H);
    const fondo = scene.length ? hexRgb(scene[scene.length - 1].scena.sfondo) : [0, 0, 0];
    gl.clearColor(fondo[0], fondo[1], fondo[2], 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(this.prog);
    const u = this.u;
    gl.uniform1i(u.t, 0);
    gl.activeTexture(gl.TEXTURE0);
    gl.uniform1f(u.time, ora / 1000);
    for (const { scena, alfa } of scene) {
      for (const l of scena.livelli) {
        if (!l.visibile) continue;
        const r = motore.resa(l, ora);
        const opac = r.opacita * alfa;
        if (opac <= 0.001) continue;
        const t = this.texture(l, r.media, scena);
        if (!t) continue;
        gl.bindTexture(gl.TEXTURE_2D, t.tex);
        const fit = l.tipo === "colore" ? [1, 1] : adatta(W / H, t.w / t.h, l.adatta);
        gl.uniform2f(u.fit, fit[0], fit[1]);
        gl.uniform2f(u.shake, r.scossa[0], r.scossa[1]);
        gl.uniform1f(u.zoom, r.zoom);
        gl.uniform1f(u.rot, r.ruota);
        gl.uniform1f(u.glitch, r.glitch);
        gl.uniform1f(u.rgb, r.rgb);
        gl.uniform1f(u.inv, r.inverti);
        gl.uniform1f(u.flash, r.lampo);
        gl.uniform1f(u.dark, r.buio);
        gl.uniform1f(u.tint, r.colore);
        gl.uniform1f(u.opac, opac);
        gl.uniform1f(u.blur, r.sfoca);
        gl.uniform3fv(u.tcol, hexRgb(l.colore));
        gl.uniform1i(u.contain, l.tipo !== "colore" && l.adatta === "contieni" ? 1 : 0);
        switch (l.fusione) {
          case "somma": gl.blendFunc(gl.ONE, gl.ONE); break;
          case "schermo": gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_COLOR); break;
          case "moltiplica": gl.blendFunc(gl.DST_COLOR, gl.ONE_MINUS_SRC_ALPHA); break;
          default: gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        }
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      }
    }
  }

  dispose() {
    for (const t of this.tex.values()) {
      t.video?.pause();
      this.gl.deleteTexture(t.tex);
    }
    this.tex.clear();
  }
}

/** Disegna lo show; segue la scena attiva dello show, o `forza` (anteprima di una scena in modifica). */
export function Stage({ doc, scenaId, mediaDir, forza, className }: { doc: ShowDoc; scenaId: string | null; mediaDir: string; forza?: string | null; className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const motore = useRef(new Motore());
  const docRef = useRef(doc);
  const attiva = forza ?? scenaId;
  // dissolvenza: scena precedente e istante del cambio
  const cambio = useRef<{ prima: string | null; ora: string | null; t: number }>({ prima: null, ora: attiva, t: 0 });
  const [errore, setErrore] = useState<string | null>(null);
  docRef.current = doc;

  useEffect(() => motore.current.pulisci(doc), [doc]);

  useEffect(() => {
    const c = cambio.current;
    if (c.ora === attiva) return;
    cambio.current = { prima: c.ora, ora: attiva, t: performance.now() };
    const s = doc.scene.find((x) => x.id === attiva);
    if (s) motore.current.evento(s, "scena", 127, performance.now());
  }, [attiva, doc]);

  // eventi dello show: colpi, battiti
  useEffect(() => {
    const scena = () => docRef.current.scene.find((x) => x.id === cambio.current.ora);
    const fire = (src: Sorgente, forza: number) => {
      const s = scena();
      if (s) motore.current.evento(s, src, forza, performance.now());
    };
    const un = [
      listen<{ nome: Sorgente; forza: number }>("show-hit", (e) => fire(e.payload.nome, e.payload.forza)),
      listen<{ beat: number; misura: boolean }>("show-beat", (e) => {
        fire("battito", 127);
        if (e.payload.misura) fire("misura", 127);
      }),
    ];
    return () => un.forEach((p) => p.then((f) => f()));
  }, []);

  useEffect(() => {
    if (!canvas.current || !mediaDir) return;
    let r: Renderer;
    try {
      r = new Renderer(canvas.current, mediaDir);
    } catch (e) {
      setErrore(String(e));
      return;
    }
    let raf = 0;
    const loop = () => {
      const ora = performance.now();
      const d = docRef.current;
      const c = cambio.current;
      const nuova = d.scene.find((x) => x.id === c.ora);
      const vecchia = d.scene.find((x) => x.id === c.prima);
      const durata = Math.max(1, nuova?.dissolvenza ?? 0);
      const k = Math.min(1, (ora - c.t) / durata);
      const list: { scena: Scena; alfa: number }[] = [];
      if (vecchia && k < 1) list.push({ scena: vecchia, alfa: 1 - k });
      if (nuova) list.push({ scena: nuova, alfa: vecchia ? k : 1 });
      r.frame(list, motore.current, ora);
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => {
      cancelAnimationFrame(raf);
      r.dispose();
    };
  }, [mediaDir]);

  return (
    <div className={`stage ${className ?? ""}`}>
      <canvas ref={canvas} />
      {errore && <p className="stage-error mono">{errore}</p>}
    </div>
  );
}

/** Finestra Palco (etichetta `palco`): a schermo intero sul proiettore. Esc la chiude. */
export function StageWindow() {
  const [doc, setDoc] = useState<ShowDoc>({ scene: [] });
  const [scena, setScena] = useState<string | null>(null);
  const [mediaDir, setMediaDir] = useState("");

  useEffect(() => {
    const load = () =>
      showApi.info().then((i) => {
        setDoc(parseDoc(i.scene));
        setScena(i.stato.scena);
        setMediaDir(i.media_dir);
      }).catch(() => setTimeout(load, 500)); // backend non ancora pronto
    load();
    const un = [
      listen<string>("show-scene-doc", (e) => setDoc(parseDoc(e.payload))),
      listen<{ id: string }>("show-scene", (e) => setScena(e.payload.id)),
    ];
    const k = (e: KeyboardEvent) => {
      if (e.key === "Escape") showApi.closeStage();
      else if (e.key === "ArrowRight" || e.key === "PageDown") showApi.stepScene(1);
      else if (e.key === "ArrowLeft" || e.key === "PageUp") showApi.stepScene(-1);
    };
    window.addEventListener("keydown", k);
    return () => {
      un.forEach((p) => p.then((f) => f()));
      window.removeEventListener("keydown", k);
    };
  }, []);

  return <Stage doc={doc} scenaId={scena} mediaDir={mediaDir} className="full" />;
}
