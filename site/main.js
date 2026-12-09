(() => {
  const C = window.THAK || {};
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];

  // ---------------------------------------------------------------- collegamenti da config.js
  const links = {
    source: C.source,
    license: C.source && C.source + "/blob/main/LICENSE",
    issues: C.source && C.source + "/issues",
  };
  $$("[data-href]").forEach((a) => {
    const url = links[a.dataset.href];
    if (url) { a.href = url; a.target = "_blank"; }
  });
  $$(".js-size").forEach((el) => { if (C.size) el.textContent = C.size; });

  // ---------------------------------------------------------------- lingua: italiano, o inglese se il browser non è in italiano
  const texts = $$("[data-en]");
  texts.forEach((el) => { el.dataset.it = el.innerHTML; });
  const titles = $$("[data-en-title]");
  titles.forEach((el) => { el.dataset.itTitle = el.title; });
  const arias = $$("[data-en-aria]");
  arias.forEach((el) => { el.dataset.itAria = el.getAttribute("aria-label") || ""; });
  const meta = {
    it: { title: document.title, desc: $('meta[name="description"]').content },
    en: {
      title: "Thak Library · the plugin library for REAPER",
      desc: "Free, open source Windows app: find your REAPER plugins by sight, load them with one key, recall effect chains live, from MIDI or from your phone. Works offline.",
    },
  };
  function setLang(l) {
    document.documentElement.lang = l;
    texts.forEach((el) => { el.innerHTML = l === "en" ? el.dataset.en : el.dataset.it; });
    arias.forEach((el) => el.setAttribute("aria-label", l === "en" ? el.dataset.enAria : el.dataset.itAria));
    titles.forEach((el) => { el.title = l === "en" ? el.dataset.enTitle : el.dataset.itTitle; });
    $$(".js-manual").forEach((a) => { a.href = l === "en" ? "manuale/en.html" : "manuale/"; });
    document.title = meta[l].title;
    $('meta[name="description"]').content = meta[l].desc;
    try { localStorage.setItem("thak.lang", l); } catch {}
    document.dispatchEvent(new Event("thak:lang"));
    updateKofi();
  }
  let saved = null;
  try { saved = localStorage.getItem("thak.lang"); } catch {}
  const lang0 = saved || ((navigator.language || "it").toLowerCase().startsWith("it") ? "it" : "en");
  $("#lang").addEventListener("click", () => setLang(document.documentElement.lang === "it" ? "en" : "it"));

  // ---------------------------------------------------------------- donazioni (Ko-fi)
  if (!C.kofi) document.body.classList.add("no-kofi");
  const boxes = $$(".donate-box");
  function updateKofi() {
    const en = document.documentElement.lang === "en";
    boxes.forEach((box) => {
      const sel = $(".amt.sel", box);
      const amt = sel ? sel.dataset.amt : "";
      const label = $(".kofi-label", box);
      label.textContent = amt
        ? (en ? `Donate ${amt} € on Ko-fi` : `Dona ${amt} € su Ko-fi`)
        : (en ? "Donate on Ko-fi" : "Dona su Ko-fi");
      const go = $(".kofi-go", box);
      if (C.kofi) go.href = C.kofi;
    });
  }
  boxes.forEach((box) => {
    $$(".amt", box).forEach((b) => b.addEventListener("click", () => {
      $$(".amt", box).forEach((x) => { x.classList.toggle("sel", x === b); x.setAttribute("aria-pressed", String(x === b)); });
      updateKofi();
    }));
  });
  // Senza Ko-fi la stella su GitHub prende il posto del pulsante
  $$(".kofi-soon").forEach((p) => {
    if (!C.source || C.kofi) return;
    const a = document.createElement("a");
    a.href = C.source; a.target = "_blank"; a.rel = "noopener";
    a.className = "plate plate-iron";
    a.style.marginTop = "12px";
    a.innerHTML = '<svg class="ico" aria-hidden="true"><use href="#gh"/></svg><span data-en="Star on GitHub">Stella su GitHub</span>';
    p.after(a);
    const s = $("span", a); s.dataset.it = s.innerHTML; texts.push(s);
  });

  // ---------------------------------------------------------------- download: parte subito, intanto si apre l'invito
  const dlg = $("#thanks");
  function startDownload() {
    if (!C.download) return;
    const a = document.createElement("a");
    a.href = C.download; a.rel = "noopener";
    document.body.appendChild(a); a.click(); a.remove();
  }
  $$(".js-download").forEach((a) => {
    if (C.download) a.href = C.download;
    a.addEventListener("click", (e) => {
      if (e.ctrlKey || e.metaKey || e.shiftKey) return;
      e.preventDefault();
      startDownload();
      if (dlg && dlg.showModal) dlg.showModal();
    });
  });
  const direct = $(".js-direct");
  if (direct && C.download) direct.href = C.download;
  // chiusura con la stessa strada dell'entrata
  const reduce = matchMedia("(prefers-reduced-motion: reduce)");
  function closeDlg() {
    if (!dlg.open || dlg.classList.contains("closing")) return;
    if (reduce.matches) { dlg.close(); return; }
    dlg.classList.add("closing");
    setTimeout(() => { dlg.classList.remove("closing"); dlg.close(); }, 180);
  }
  $(".close-modal").addEventListener("click", closeDlg);
  dlg.addEventListener("click", (e) => { if (e.target === dlg) closeDlg(); });
  dlg.addEventListener("cancel", (e) => { e.preventDefault(); closeDlg(); });

  // ---------------------------------------------------------------- manopole della console: si girano trascinando o con la rotella
  $$(".knob").forEach((k) => {
    let f = Number(getComputedStyle(k).getPropertyValue("--f")) || 30;
    const set = (v) => { f = Math.max(0, Math.min(64, Math.round(v))); k.style.setProperty("--f", f); };
    k.addEventListener("pointerdown", (e) => {
      const y0 = e.clientY, f0 = f;
      k.setPointerCapture(e.pointerId);
      const move = (ev) => set(f0 + (y0 - ev.clientY) / 3);
      const up = () => { k.removeEventListener("pointermove", move); k.removeEventListener("pointerup", up); };
      k.addEventListener("pointermove", move); k.addEventListener("pointerup", up);
    });
    k.addEventListener("wheel", (e) => { e.preventDefault(); set(f - Math.sign(e.deltaY) * 2); }, { passive: false });
  });

  // ---------------------------------------------------------------- scene: girano solo quando si vedono
  const timers = new Map();
  const io = new IntersectionObserver((entries) => {
    for (const e of entries) {
      e.target.classList.toggle("play", e.isIntersecting);
      const start = e.target.__scene;
      if (!start) continue;
      if (e.isIntersecting && !timers.has(e.target)) timers.set(e.target, start());
      if (!e.isIntersecting && timers.has(e.target)) { timers.get(e.target)(); timers.delete(e.target); }
    }
  }, { threshold: 0.25 });

  // schermo live: Strofa → Ritornello → Assolo, il pad corrispondente si preme
  const stage = $("#stage");
  if (stage) {
    const songs = { it: ["Strofa", "Ritornello", "Assolo", "Finale"], en: ["Verse", "Chorus", "Solo", "Outro"] };
    const pads = $$(".pad");
    let i = 1;
    const paint = () => {
      const L = songs[document.documentElement.lang === "en" ? "en" : "it"], n = L.length;
      $(".prev", stage).textContent = L[(i + n - 1) % n];
      $(".now b", stage).textContent = L[i];
      $(".next", stage).textContent = L[(i + 1) % n];
      $(".now small", stage).textContent = (document.documentElement.lang === "en" ? "GUITAR" : "CHITARRA") + ` · ${i + 2} / 16`;
      pads.forEach((p, k) => p.classList.toggle("on", k === i + 1));
    };
    stage.closest(".scene").__scene = () => {
      const t = setInterval(() => {
        if (reduce.matches) return;
        const pad = pads[((i + 1) % 4) + 1];
        pad && pad.classList.add("hit");
        setTimeout(() => pad && pad.classList.remove("hit"), 90);
        stage.classList.add("swap");
        setTimeout(() => { i = (i + 1) % 4; paint(); }, 150);
        setTimeout(() => stage.classList.remove("swap"), 440);
      }, 3200);
      return () => clearInterval(t);
    };
    document.addEventListener("thak:lang", paint);
  }

  // telefono: ascolta (1,8 s) → frase riconosciuta → carica, poi una pausa
  const phone = $("#phone");
  if (phone) {
    phone.closest(".scene").__scene = () => {
      if (reduce.matches) { phone.classList.add("heard", "done"); return () => {}; }
      const ts = [];
      const cycle = () => {
        phone.classList.remove("heard", "done");
        phone.classList.add("listen");
        ts.push(setTimeout(() => { phone.classList.remove("listen"); phone.classList.add("heard"); }, 1800));
        ts.push(setTimeout(() => phone.classList.add("done"), 2400));
      };
      cycle();
      const t = setInterval(cycle, 6500);
      return () => { clearInterval(t); ts.forEach(clearTimeout); };
    };
  }

  $$(".scene").forEach((s) => io.observe(s));

  setLang(lang0);
})();
