// Decodifica l'LTC di un file WAV (per provare Thak Timecode: registrare l'uscita della traccia
// Timecode e passare qui il file). Controlla parola di sincronia, bit di polarità e fotogrammi
// consecutivi.
// Uso: node tools/ltc-decode.mjs <file.wav> [fps nominali, es. 25]
import fs from "node:fs";

const [file, nbArg] = process.argv.slice(2);
if (!file) {
  console.error("uso: node tools/ltc-decode.mjs <file.wav> [fps]");
  process.exit(2);
}

function readWav(buf) {
  if (buf.toString("ascii", 0, 4) !== "RIFF" || buf.toString("ascii", 8, 12) !== "WAVE") throw new Error("non è un WAV");
  let off = 12, fmt = null, data = null;
  while (off + 8 <= buf.length) {
    const id = buf.toString("ascii", off, off + 4);
    const size = buf.readUInt32LE(off + 4);
    if (id === "fmt ") fmt = { format: buf.readUInt16LE(off + 8), ch: buf.readUInt16LE(off + 10), rate: buf.readUInt32LE(off + 12), bits: buf.readUInt16LE(off + 22) };
    if (id === "data") data = buf.subarray(off + 8, off + 8 + size);
    off += 8 + size + (size & 1);
  }
  if (!fmt || !data) throw new Error("WAV senza fmt o data");
  const bps = fmt.bits / 8, n = Math.floor(data.length / (bps * fmt.ch));
  const out = new Float32Array(n);
  const fmtTag = fmt.format === 0xfffe ? (fmt.bits === 32 ? 3 : 1) : fmt.format;
  for (let i = 0; i < n; i++) {
    const p = i * bps * fmt.ch; // primo canale
    out[i] = fmtTag === 3 ? (bps === 4 ? data.readFloatLE(p) : data.readDoubleLE(p))
      : bps === 2 ? data.readInt16LE(p) / 32768 : bps === 3 ? data.readIntLE(p, 3) / 8388608 : data.readInt32LE(p) / 2147483648;
  }
  return { rate: fmt.rate, samples: out };
}

const { rate, samples } = readWav(fs.readFileSync(file));
// fronti: passaggi per lo zero con isteresi
let peak = 0;
for (const v of samples) peak = Math.max(peak, Math.abs(v));
if (peak < 1e-4) {
  console.log("silenzio: nessun LTC");
  process.exit(1);
}
const th = peak * 0.3;
const edges = [];
let state = 0;
for (let i = 0; i < samples.length; i++) {
  const v = samples[i];
  if (state <= 0 && v > th) { edges.push(i); state = 1; } else if (state >= 0 && v < -th) { edges.push(i); state = -1; }
}
const iv = edges.slice(1).map((e, i) => e - edges[i]);
// mezzo bit: mediana degli intervalli corti (bit 0 = un intervallo lungo, bit 1 = due corti)
const sorted = [...iv].sort((a, b) => a - b);
const short = sorted[Math.floor(sorted.length * 0.15)];
const cut = short * 1.5;
const bits = [];
const bitAt = [];
for (let k = 0; k < iv.length; k++) {
  if (iv[k] > cut) { bits.push(0); bitAt.push(edges[k]); }
  else if (k + 1 < iv.length && iv[k + 1] <= cut) { bits.push(1); bitAt.push(edges[k]); k++; }
}
const SYNC = [0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1];
const bcd = (b, s, n) => { let v = 0; for (let k = 0; k < n; k++) v |= b[s + k] << k; return v; };
const frames = [];
let polaritaSbagliata = 0;
for (let i = 64; i + 16 <= bits.length; i++) {
  if (!SYNC.every((v, k) => bits[i + k] === v)) continue;
  const b = bits.slice(i - 64, i + 16);
  const f = bcd(b, 0, 4) + 10 * bcd(b, 8, 2), s = bcd(b, 16, 4) + 10 * bcd(b, 24, 3);
  const m = bcd(b, 32, 4) + 10 * bcd(b, 40, 3), h = bcd(b, 48, 4) + 10 * bcd(b, 56, 2);
  if (b.reduce((a, x) => a + x, 0) % 2) polaritaSbagliata++;
  frames.push({ h, m, s, f, df: b[10], at: bitAt[i] });
}
const p = (n) => String(n).padStart(2, "0");
const fmt = (x) => `${p(x.h)}:${p(x.m)}:${p(x.s)}${x.df ? ";" : ":"}${p(x.f)}`;
// fotogrammi al secondo misurati tra la prima e l'ultima parola di sincronia
const fps = frames.length > 1 ? ((frames.length - 1) * rate) / (frames[frames.length - 1].at - frames[0].at) : 0;
const nb = Number(nbArg) || (fps < 24.5 ? 24 : fps < 27 ? 25 : 30);
const count = (x) => {
  if (x.df) { const tm = x.h * 60 + x.m; return (tm * 60 + x.s) * 30 + x.f - 2 * (tm - Math.floor(tm / 10)); }
  return ((x.h * 60 + x.m) * 60 + x.s) * nb + x.f;
};
let salti = 0;
for (let i = 1; i < frames.length; i++) if (count(frames[i]) !== count(frames[i - 1]) + 1) salti++;
console.log(JSON.stringify({
  campionamento: rate, fps_misurati: +fps.toFixed(3), fps_nominali: nb,
  fotogrammi: frames.length, primo: frames[0] && fmt(frames[0]), ultimo: frames.length ? fmt(frames[frames.length - 1]) : null,
  drop_frame: frames[0]?.df === 1, salti, polarita_sbagliata: polaritaSbagliata,
}, null, 2));
process.exit(frames.length > 0 && salti === 0 && polaritaSbagliata === 0 ? 0 : 1);
