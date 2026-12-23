// Pixel scenery, screenshot tour and OS-aware download links from the latest GitHub release.
(() => {
  "use strict";
  const doc = document.documentElement;
  doc.classList.add("js");

  // Belt and braces for the reload position: once fonts and images have
  // settled, make sure a reload without a #section link is at the top.
  if (!location.hash) {
    addEventListener("load", () => { if (scrollY < 200) scrollTo(0, 0); }, { once: true });
  }

  // Mobile menu.
  const menu = document.querySelector(".menu");
  const nav = document.getElementById("site-nav");
  if (menu && nav) {
    const setOpen = (open) => {
      menu.setAttribute("aria-expanded", String(open));
      nav.classList.toggle("open", open);
    };
    menu.addEventListener("click", () => setOpen(menu.getAttribute("aria-expanded") !== "true"));
    nav.querySelectorAll("a").forEach((a) => a.addEventListener("click", () => setOpen(false)));
    document.addEventListener("click", (e) => { if (!e.target.closest(".nav")) setOpen(false); });
    addEventListener("keydown", (e) => { if (e.key === "Escape") setOpen(false); });
  }

  // ---- Pixel scenery. Everything is drawn once per width from a fixed seed,
  // so it never moves, costs nothing while scrolling and looks the same on reload.
  const TILE = 16;
  const random = (seed) => () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const tiles = {};
  const loadTile = (name) => (tiles[name] ||= new Promise((done, fail) => {
    const img = new Image();
    img.onload = () => done(img);
    img.onerror = fail;
    img.src = `assets/blocks/${name}.png?v=0.1.13zr`;
  }));

  const blockScale = () => (innerWidth < 720 ? 2 : innerWidth < 2400 ? 3 : 4);

  // Short screens get thinner ground, so the content keeps its room.
  const stripRows = (n) => (innerWidth < 720 || innerHeight < 820 ? Math.min(n, 2) : Math.min(n, 3));

  // Ore veins in the rock beside the content, only where a wide screen leaves
  // room for them.
  const drawVeins = async (layer, index) => {
    layer.querySelector(".veins")?.remove();
    const scale = blockScale();
    const size = TILE * scale;
    const side = Math.floor((layer.querySelector(".wrap").getBoundingClientRect().left - 40) / size);
    if (side < 3) return;
    const ores = [["stone", "stone", "gold_ore"], ["emerald_ore", "diamond_ore", "gold_ore", "stone"], ["obsidian", "diamond_ore", "obsidian"]][index];
    const art = Object.fromEntries(await Promise.all(ores.map(async (n) => [n, await loadTile(n)])));
    const cols = Math.ceil(innerWidth / size);
    const rows = Math.floor(layer.offsetHeight / size);
    const canvas = document.createElement("canvas");
    canvas.className = "veins pixel";
    canvas.setAttribute("aria-hidden", "true");
    canvas.width = cols * TILE;
    canvas.height = rows * TILE;
    canvas.style.width = `${cols * size}px`;
    canvas.style.height = `${rows * size}px`;
    const ctx = canvas.getContext("2d");
    const rnd = random(311 + index * 53);
    for (const right of [false, true]) {
      for (let y = 1; y < rows - 2; y += 3 + Math.floor(rnd() * 3)) {
        const ore = ores[Math.floor(rnd() * ores.length)];
        let cx = Math.floor(rnd() * side);
        let cy = y;
        ctx.globalAlpha = 0.22 + rnd() * 0.3;
        const seen = new Set();
        for (let k = 2 + Math.floor(rnd() * 4); k > 0; k--) {
          const key = `${cx},${cy}`;
          if (!seen.has(key)) ctx.drawImage(art[ore], (right ? cols - 1 - cx : cx) * TILE, cy * TILE);
          seen.add(key);
          if (rnd() < 0.6) cx = Math.max(0, Math.min(side - 1, cx + (rnd() < 0.5 ? -1 : 1)));
          else cy = Math.min(rows - 1, cy + 1);
        }
      }
    }
    layer.prepend(canvas);
  };

  // A strip of blocks where one material gives way to the next.
  const drawStrata = async (canvas, index) => {
    const { top, from, to, rows, ore } = canvas.dataset;
    const names = [...new Set([top, from, to, "stone", "gold_ore", "diamond_ore", "emerald_ore"].filter(Boolean))];
    const art = Object.fromEntries(await Promise.all(names.map(async (n) => [n, await loadTile(n)])));
    const scale = blockScale();
    const cols = Math.ceil(innerWidth / (TILE * scale));
    // On phones a thin edge is enough, and only one kind of ground.
    const phone = innerWidth <= 720;
    const n = phone ? (top ? 2 : 1) : stripRows(Number(rows));
    canvas.width = cols * TILE;
    canvas.height = n * TILE;
    canvas.style.width = `${cols * TILE * scale}px`;
    canvas.style.height = `${n * TILE * scale}px`;
    const ctx = canvas.getContext("2d");
    const rnd = random(41 + index * 97);
    const next = getComputedStyle(canvas.closest(".screen").nextElementSibling).backgroundColor;
    for (let y = 0; y < n; y++) {
      for (let x = 0; x < cols; x++) {
        const depth = (y + 0.5) / n;
        let name = rnd() < (depth - 0.15) * 1.45 ? to : from;
        const r = rnd();
        if (top) name = y === 0 ? top : r < 0.07 && !phone ? "stone" : name;
        else if (ore && name === "stone" && r < 0.16) name = r < 0.05 ? "diamond_ore" : r < 0.1 ? "emerald_ore" : "gold_ore";
        ctx.drawImage(art[name], x * TILE, y * TILE);
      }
    }
    // Daylight runs out on the way down; the last row meets the section below.
    const [r, g, b] = next.match(/\d+/g);
    const start = top ? 0.12 : 0.62;
    for (let y = 0; y < n; y++) {
      const t = n === 1 ? 1 : y / (n - 1);
      const mid = top ? start + (0.82 - start) * t : 0.45 + Math.abs(t - 0.4) * 0.62;
      ctx.fillStyle = `rgba(${r}, ${g}, ${b}, ${Math.min(0.86, mid)})`;
      ctx.fillRect(0, y * TILE, canvas.width, TILE);
    }
  };

  // The bottom of the world: loose bedrock first, then a floor of it.
  const bedrock = document.getElementById("bedrock");
  const bedrockRows = () => (innerWidth > 980 && innerHeight < 820 ? 1 : 2);
  const bedrockScale = () => (innerWidth > 980 && innerHeight < 1000 ? 2 : blockScale());
  const drawBedrock = async () => {
    const art = await loadTile("bedrock");
    const scale = bedrockScale();
    const cols = Math.ceil(innerWidth / (TILE * scale));
    const n = bedrockRows();
    bedrock.width = cols * TILE;
    bedrock.height = n * TILE;
    bedrock.style.width = `${cols * TILE * scale}px`;
    bedrock.style.height = `${n * TILE * scale}px`;
    const ctx = bedrock.getContext("2d");
    const rnd = random(1999);
    for (let y = 0; y < n; y++) {
      for (let x = 0; x < cols; x++) {
        const floor = y === n - 1;
        if (rnd() > (floor ? 1 : 0.42)) continue;
        ctx.drawImage(art, x * TILE, y * TILE);
        ctx.fillStyle = `rgba(8, 6, 13, ${floor ? 0.3 : 0.52})`;
        ctx.fillRect(x * TILE, y * TILE, TILE, TILE);
      }
    }
  };

  // Night sky with stepped hills behind the window.
  const drawSky = (canvas) => {
    if (innerWidth <= 720) return; // Hidden on phones.
    const unit = innerWidth < 2400 ? 6 : 8;
    const box = canvas.parentElement.getBoundingClientRect();
    const w = (canvas.width = Math.ceil(box.width / unit));
    const h = (canvas.height = Math.ceil(box.height / unit));
    canvas.style.width = `${w * unit}px`;
    canvas.style.height = `${h * unit}px`;
    const ctx = canvas.getContext("2d");
    const rnd = random(7);
    // Keep the sky clear behind the words.
    const text = canvas.parentElement.querySelector(".hero-text").getBoundingClientRect();
    const art = canvas.parentElement.querySelector(".hero-window").getBoundingClientRect();
    const shot = { l: (art.left - box.left) / unit - 2, r: (art.right - box.left) / unit + 1, t: (art.top - box.top) / unit - 7 };
    const clear = { l: (text.left - box.left) / unit - 3, r: (text.right - box.left) / unit + 3, t: (text.top - box.top) / unit - 3, b: (text.bottom - box.top) / unit };
    for (let i = 0; i < (w * h) / 210; i++) {
      ctx.fillStyle = `rgba(214, 230, 255, ${0.15 + rnd() * 0.6})`;
      const x = Math.floor(rnd() * w);
      const y = Math.floor(rnd() * h * 0.62);
      if (x > clear.l && x < clear.r && y > clear.t && y < clear.b) continue;
      if (x > shot.l && x < shot.r && y > shot.t) continue;
      ctx.fillRect(x, y, 1, 1);
    }
    const hills = (base, step, color, trees) => {
      let y = Math.floor(h * base);
      for (let x = 0; x < w; x += step) {
        const r = rnd();
        y += r < 0.3 ? -2 : r > 0.7 ? 2 : 0;
        y = Math.max(Math.floor(h * (base - 0.1)), Math.min(Math.floor(h * (base + 0.08)), y));
        ctx.fillStyle = color;
        ctx.fillRect(x, y, step, h - y);
        if (trees && rnd() < 0.24) {
          const t = 4 + Math.floor(rnd() * 3);
          ctx.fillRect(x + 2, y - t, 2, t);
          ctx.fillRect(x - 1, y - t - 4, 8, 5);
          ctx.fillRect(x + 1, y - t - 6, 4, 2);
        }
      }
    };
    hills(0.62, 8, "#16263f", false);
    hills(0.76, 6, "#0f1a2c", true);
  };

  const sky = document.getElementById("sky");
  const strips = [...document.querySelectorAll(".strata")];
  const measure = () => {
    const px = (name, value) => doc.style.setProperty(name, `${Math.round(value)}px`);
    px("--nav", document.querySelector(".nav").offsetHeight);
    px("--strata", stripRows(3) * TILE * blockScale());
    px("--footer", document.querySelector(".footer").offsetHeight);
  };
  const paint = () => {
    // Its height is known before its picture is, so nothing moves later.
    if (bedrock) {
      bedrock.style.height = `${bedrockRows() * TILE * bedrockScale()}px`;
      drawBedrock().catch(() => { bedrock.style.display = "none"; bedrock.parentElement.style.paddingBottom = "20px"; measure(); });
    }
    measure();
    // The strips set the height of the hero, so the sky goes last.
    Promise.all(strips.map((c, i) => drawStrata(c, i).catch(() => { c.style.display = "none"; })))
      .then(() => sky && drawSky(sky));
    document.querySelectorAll(".layer").forEach((l, i) => drawVeins(l, i).catch(() => {}));
  };
  let paintedWidth = innerWidth;
  let paintedHeight = innerHeight;
  let paintTimer;
  addEventListener("resize", () => {
    // Phone address bars only change the height, and only a little.
    if (innerWidth === paintedWidth && (innerWidth < 981 || innerHeight === paintedHeight)) return;
    paintedWidth = innerWidth;
    paintedHeight = innerHeight;
    clearTimeout(paintTimer);
    paintTimer = setTimeout(paint, 120);
  });
  // The web fonts change the height of the footer and the words in the sky.
  document.fonts?.ready.then(() => { measure(); if (sky) drawSky(sky); });
  addEventListener("load", measure, { once: true });

  // Everything below that moves checks this first.
  const still = matchMedia("(prefers-reduced-motion: reduce)");

  // Tour: a tab list. Arrow keys move along it, and the number keys work
  // like in game while it is on screen.
  const tabs = [...document.querySelectorAll(".tabs button")];
  if (tabs.length) {
    let current = 0;
    // On phones all screens lie side by side in a row that scrolls and snaps;
    // everywhere else one of them shows at a time.
    const phone = matchMedia("(max-width: 720px)");
    const panels = document.querySelector(".panels");
    let aim = null;
    const select = (i, focus, swiped) => {
      const from = current;
      current = i;
      tabs.forEach((tab, k) => {
        const on = k === i;
        tab.setAttribute("aria-selected", String(on));
        tab.tabIndex = on ? 0 : -1;
        document.getElementById(tab.getAttribute("aria-controls")).hidden = !on && !phone.matches;
      });
      if (i !== from && !phone.matches && !still.matches) {
        const panel = document.getElementById(tabs[i].getAttribute("aria-controls"));
        panel.querySelectorAll(".window, .panel-text").forEach((el) => el.animate([{ opacity: 0, transform: "translateY(16px)" }, { opacity: 1, transform: "none" }], { duration: 320, easing: "cubic-bezier(0.22, 1, 0.36, 1)" }));
      }
      if (phone.matches && !swiped) {
        const left = panels.children[i].offsetLeft - panels.children[0].offsetLeft;
        if (Math.abs(panels.scrollLeft - left) > 2) {
          aim = i;
          panels.scrollTo({ left, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth" });
        }
      }
      if (focus) tabs[i].focus({ preventScroll: true });
      // On phones the names are one swipeable row: keep the chosen one in view.
      const row = tabs[i].parentElement;
      if (row.scrollWidth > row.clientWidth) row.scrollTo({ left: tabs[i].offsetLeft - (row.clientWidth - tabs[i].offsetWidth) / 2, behavior: "smooth" });
    };
    tabs.forEach((tab, i) => {
      tab.addEventListener("click", () => select(i));
      tab.addEventListener("keydown", (e) => {
        const to = { ArrowRight: i + 1, ArrowDown: i + 1, ArrowLeft: i - 1, ArrowUp: i - 1, Home: 0, End: tabs.length - 1 }[e.key];
        if (to === undefined) return;
        e.preventDefault();
        select((to + tabs.length) % tabs.length, true);
      });
    });
    addEventListener("keydown", (e) => {
      const i = Number(e.key) - 1;
      if (!tabs[i] || e.ctrlKey || e.metaKey || e.altKey) return;
      const box = document.getElementById("tour").getBoundingClientRect();
      if (box.top < innerHeight * 0.7 && box.bottom > innerHeight * 0.3) select(i);
    });
    const step = (by) => select((current + by + tabs.length) % tabs.length);
    panels.addEventListener("touchstart", () => { aim = null; }, { passive: true });
    panels.addEventListener("scroll", () => {
      if (!phone.matches) return;
      const width = panels.children[1].offsetLeft - panels.children[0].offsetLeft;
      const i = Math.max(0, Math.min(tabs.length - 1, Math.round(panels.scrollLeft / width)));
      // A tapped name is already marked while the row travels to it.
      if (aim !== null) { if (i === aim) aim = null; return; }
      if (i !== current) select(i, false, true);
    }, { passive: true });
    phone.addEventListener("change", () => select(current));
    // Swiping a screenshot sideways turns the page on tablets too.
    let from = null;
    document.querySelectorAll(".panel").forEach((panel) => {
      panel.addEventListener("touchstart", (e) => { from = e.touches.length === 1 ? e.touches[0] : null; }, { passive: true });
      panel.addEventListener("touchend", (e) => {
        if (!from || phone.matches) return;
        const dx = e.changedTouches[0].clientX - from.clientX;
        const dy = e.changedTouches[0].clientY - from.clientY;
        from = null;
        if (Math.abs(dx) > 48 && Math.abs(dx) > Math.abs(dy) * 1.6) step(dx < 0 ? 1 : -1);
      }, { passive: true });
    });
    select(0);
  }
  paint();

  // Download detection.
  const ua = navigator.userAgent;
  const os = /Windows/i.test(ua) ? "windows" : /Linux/i.test(ua) && !/Android/i.test(ua) ? "linux" : "other";
  const matchers = {
    setup: (n) => /^Vanta-Setup-.*\.exe$/.test(n),
    portable: (n) => /-portable\.exe$/.test(n),
    linux: (n) => /^Vanta-linux-x86_64\.tar\.gz$/.test(n),
    appimage: (n) => /\.AppImage$/.test(n),
    deb: (n) => /_amd64\.deb$/.test(n),
    arch: (n) => /\.pkg\.tar\.zst$/.test(n),
    sums: (n) => n === "SHA256SUMS.txt",
    tar: (n) => /-linux\.tar\.gz$/.test(n),
  };
  const preferred = os === "windows" ? "setup" : os === "linux" ? "linux" : null;
  const primary = document.getElementById("download-primary");
  const label = document.getElementById("download-label");
  const hint = document.getElementById("download-hint");

  // Phones can't run Vanta: offer to send the link to a computer instead.
  // iPads report themselves as a Mac; touch support gives them away.
  const mobile = /Android|iPhone|iPad|iPod|Mobile/i.test(ua) || (/Macintosh/i.test(ua) && navigator.maxTouchPoints > 1);
  const mac = !mobile && /Macintosh|Mac OS X/i.test(ua);
  if (mobile) {
    label.textContent = "Send to my computer";
    const secondary = document.getElementById("secondary-cta");
    secondary.textContent = "All downloads";
    secondary.href = "#download";
    secondary.removeAttribute("rel");
    hint.textContent = "For Windows and Linux";
    primary.querySelector("path").setAttribute("d", "M4 0h1v1h1v1h1v1H5v4H4V3H2V2h1V1h1zM0 8h9v1H0z");
    const send = document.getElementById("send");
    const sendNote = send.querySelector("p");
    send.hidden = false;
    const share = (note) => async (e) => {
      e.preventDefault();
      const url = "https://getvanta.xyz/";
      try {
        if (navigator.share) {
          await navigator.share({ title: "Vanta", text: "Vanta — a fast Minecraft launcher", url });
          return;
        }
        await navigator.clipboard.writeText(url);
        note.textContent = "Link copied. Open it on your computer.";
      } catch (error) {
        // Closing the share sheet is fine; anything else needs another way.
        if (error?.name !== "AbortError") note.textContent = "Open getvanta.xyz on your computer.";
      }
    };
    primary.addEventListener("click", share(hint));
    send.querySelector("button").addEventListener("click", share(sendNote));
  }

  // No macOS build yet: say so instead of offering a file that won't run.
  if (mac) {
    label.textContent = "Not available on macOS";
    primary.classList.add("is-disabled");
    primary.setAttribute("aria-disabled", "true");
    primary.removeAttribute("href");
    hint.textContent = "Vanta runs on Windows and Linux for now.";
  }

  // ---- Sections ease in the first time they are reached. Only what is still
  // below the screen waits; without this script nothing is ever hidden.
  if (window.IntersectionObserver && !still.matches) {
    const parts = [...document.querySelectorAll(".layer h2, .tabs, #panel-library .window, #panel-library .panel-text, .kit li, .stats > div, .perf .note, #faq details, .status-row, .release, .send, .platforms > div, .start h3, .start li")]
      .filter((el) => el.getBoundingClientRect().top > innerHeight);
    const watch = new IntersectionObserver((seen) => {
      seen.filter((s) => s.isIntersecting).forEach((s, i) => {
        watch.unobserve(s.target);
        s.target.classList.remove("is-waiting");
        s.target.animate([{ opacity: 0, transform: "translateY(18px)" }, { opacity: 1, transform: "none" }], { duration: 560, delay: Math.min(i, 8) * 55, easing: "cubic-bezier(0.22, 1, 0.36, 1)", fill: "backwards" });
      });
    }, { rootMargin: "0px 0px -6% 0px" });
    parts.forEach((el) => { el.classList.add("is-waiting"); watch.observe(el); });
    // Tour pictures load before they are asked for, so switching never flashes.
    const tour = document.getElementById("tour");
    const early = new IntersectionObserver(([s]) => {
      if (!s.isIntersecting) return;
      early.disconnect();
      tour.querySelectorAll("img[loading]").forEach((img) => { img.loading = "eager"; });
    }, { rootMargin: "50% 0px" });
    early.observe(tour);
  }

  // ---- Picture viewer. Click a screenshot to see it large: wheel, pinch,
  // double tap or the buttons zoom, dragging moves it, and a click beside it,
  // Escape or a swipe down puts it away.
  const shots = [...document.querySelectorAll(".window")];
  if (shots.length && window.HTMLDialogElement && window.PointerEvent) {
    const icon = (d) => `<svg aria-hidden="true" width="18" height="18" viewBox="0 0 9 9" fill="currentColor" shape-rendering="crispEdges"><path d="${d}"/></svg>`;
    const viewer = document.createElement("dialog");
    viewer.className = "viewer";
    viewer.setAttribute("aria-label", "Screenshot");
    viewer.innerHTML = `<div class="viewer-shade"></div><img alt="" decoding="sync" draggable="false">
      <button type="button" class="viewer-close" aria-label="Close">${icon("M1 1h1v1h1v1h1v1h1V3h1V2h1V1h1v1H7v1H6v1H5v1h1v1h1v1h1v1H7V7H6V6H5V5H4v1H3v1H2v1H1V7h1V6h1V5h1V4H3V3H2V2H1z")}</button>
      <div class="viewer-zoom"><button type="button" data-zoom="out" aria-label="Zoom out">${icon("M1 4h7v1H1z")}</button><output aria-live="polite">100%</output><button type="button" data-zoom="in" aria-label="Zoom in">${icon("M4 1h1v3h3v1H5v3H4V5H1V4h3z")}</button></div>`;
    document.body.append(viewer);
    const pic = viewer.querySelector("img");
    const shade = viewer.querySelector(".viewer-shade");
    const level = viewer.querySelector("output");
    const [less, more] = viewer.querySelectorAll("[data-zoom]");
    const MAX = 5;
    let zoom = 1;
    let x = 0;
    let y = 0;
    // Measured once per opening: asking again on every finger movement would
    // make the browser lay out the page each time.
    let wide = 0;
    let high = 0;
    const size = () => { wide = pic.offsetWidth; high = pic.offsetHeight; };
    let shown = "";
    const place = (smooth, busy) => {
      // Never let an edge of the picture come further in than the window's edge.
      const roomX = Math.max(0, (wide * zoom - innerWidth) / 2);
      const roomY = Math.max(0, (high * zoom - innerHeight) / 2);
      x = Math.max(-roomX, Math.min(roomX, x));
      y = Math.max(-roomY, Math.min(roomY, y));
      pic.classList.toggle("is-smooth", Boolean(smooth));
      pic.style.transform = `translate(${x}px, ${y}px) scale(${zoom})`;
      const text = `${Math.round(zoom * 100)}%`;
      // The number waits until the fingers rest; drawing it costs frames.
      if (busy || text === shown) return;
      shown = text;
      viewer.classList.toggle("is-zoomed", zoom > 1);
      level.textContent = text;
      less.disabled = zoom <= 1;
      more.disabled = zoom >= MAX;
    };
    // Fingers report more often than the screen refreshes; draw once per frame.
    let queued = 0;
    const placeSoon = () => { queued ||= requestAnimationFrame(() => { queued = 0; place(false, true); }); };
    const settleNow = () => { cancelAnimationFrame(queued); queued = 0; };
    // Zoom around a point on the screen, so what is under the finger stays there.
    const zoomTo = (next, px = innerWidth / 2, py = innerHeight / 2, smooth = true) => {
      next = Math.max(1, Math.min(MAX, next));
      const cx = px - innerWidth / 2;
      const cy = py - innerHeight / 2;
      x = cx - ((cx - x) * next) / zoom;
      y = cy - ((cy - y) * next) / zoom;
      zoom = next;
      place(smooth);
    };
    // The picture grows out of its place on the page and shrinks back into it.
    let source = null;
    let leaving = false;
    const spot = () => {
      const from = source.getBoundingClientRect();
      const dx = from.left + from.width / 2 - (pic.offsetLeft + pic.offsetWidth / 2);
      const dy = from.top + from.height / 2 - (pic.offsetTop + pic.offsetHeight / 2);
      return { transform: `translate(${dx}px, ${dy}px) scale(${from.width / pic.offsetWidth})` };
    };
    // Only transform and opacity may change in here: phones move those on the
    // graphics chip, anything else is painted again for every frame.
    const open = (shot) => {
      source = shot;
      leaving = false;
      // Exactly the picture on the page: another size of the app would jump
      // when the two trade places.
      pic.style.backgroundImage = `url("${shot.currentSrc}")`;
      pic.src = shot.currentSrc;
      pic.alt = shot.alt;
      zoom = 1;
      x = y = 0;
      shade.style.opacity = "";
      viewer.classList.remove("is-leaving");
      viewer.showModal();
      size();
      place();
      if (still.matches) return;
      const how = { duration: 380, easing: "cubic-bezier(0.22, 1, 0.36, 1)" };
      shot.style.visibility = "hidden";
      pic.animate([spot(), { transform: "none" }], how);
      shade.animate([{ opacity: 0 }, { opacity: 1 }], how);
    };
    const close = () => {
      if (!viewer.open || leaving) return;
      if (still.matches) return viewer.close();
      leaving = true;
      settleNow();
      const at = source.getBoundingClientRect();
      const seen = at.width && at.bottom > 0 && at.top < innerHeight && at.right > 0 && at.left < innerWidth;
      const how = { duration: 300, easing: "cubic-bezier(0.4, 0, 0.2, 1)", fill: "forwards" };
      const now = getComputedStyle(pic).transform;
      const dim = getComputedStyle(shade).opacity;
      pic.getAnimations().forEach((a) => a.cancel());
      shade.getAnimations().forEach((a) => a.cancel());
      pic.classList.remove("is-smooth");
      viewer.classList.add("is-leaving");
      const moves = [
        pic.animate(seen ? [{ transform: now }, spot()] : [{ transform: now, opacity: 1 }, { transform: "scale(0.94)", opacity: 0 }], how),
        shade.animate([{ opacity: dim }, { opacity: 0 }], how),
        ...[...viewer.querySelectorAll(".viewer-close, .viewer-zoom")].map((el) => el.animate([{ opacity: 1 }, { opacity: 0 }], { ...how, duration: 160 })),
      ];
      const done = () => { if (viewer.open) viewer.close(); moves.forEach((a) => a.cancel()); };
      moves[0].finished.then(done, () => {});
    };
    // Escape, and the back gesture on phones.
    viewer.addEventListener("cancel", (e) => { if (!still.matches) { e.preventDefault(); close(); } });
    shots.forEach((shot) => {
      shot.tabIndex = 0;
      shot.setAttribute("role", "button");
      shot.setAttribute("aria-label", `Enlarge picture: ${shot.alt}`);
      shot.addEventListener("click", () => open(shot));
      shot.addEventListener("keydown", (e) => {
        if (e.key !== "Enter" && e.key !== " ") return;
        e.preventDefault();
        open(shot);
      });
    });
    viewer.querySelector(".viewer-close").addEventListener("click", close);
    less.addEventListener("click", () => zoomTo(zoom / 1.6));
    more.addEventListener("click", () => zoomTo(zoom * 1.6));

    // Nothing in here may turn the page behind it.
    viewer.addEventListener("wheel", (e) => {
      e.preventDefault();
      e.stopPropagation();
      const size = e.deltaY * (e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? innerHeight : 1);
      zoomTo(zoom * Math.exp(-Math.max(-120, Math.min(120, size)) * (e.ctrlKey ? 0.01 : 0.0022)), e.clientX, e.clientY, Math.abs(size) >= 50);
    }, { passive: false });
    viewer.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const by = { ArrowLeft: [90, 0], ArrowRight: [-90, 0], ArrowUp: [0, 90], ArrowDown: [0, -90] }[e.key];
      if (by) { x += by[0]; y += by[1]; place(true); }
      else if (e.key === "+" || e.key === "=") zoomTo(zoom * 1.6);
      else if (e.key === "-") zoomTo(zoom / 1.6);
      else if (e.key === "0") zoomTo(1);
      else if (!["PageUp", "PageDown", "Home", "End"].includes(e.key) && !(e.key === " " && !e.target.closest("button"))) return;
      e.preventDefault();
    });

    const fingers = new Map();
    let start = null;
    let moved = false;
    let beside = false;
    let tapped = { at: 0, x: 0, y: 0 };
    const grip = () => {
      const p = [...fingers.values()];
      const mid = { x: p.reduce((s, f) => s + f.x, 0) / p.length, y: p.reduce((s, f) => s + f.y, 0) / p.length };
      return { ...mid, gap: p.length > 1 ? Math.hypot(p[0].x - p[1].x, p[0].y - p[1].y) : 0 };
    };
    viewer.addEventListener("pointerdown", (e) => {
      if (leaving || e.button || e.target.closest("button, .viewer-zoom")) return;
      if (!fingers.size) moved = beside = false;
      fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      viewer.setPointerCapture(e.pointerId);
      if (fingers.size > 1) moved = true;
      start = { ...grip(), zoom, px: x, py: y, onPicture: fingers.size > 1 ? start?.onPicture : e.target === pic };
    });
    viewer.addEventListener("pointermove", (e) => {
      if (!fingers.has(e.pointerId)) return;
      fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      const now = grip();
      if (!moved && Math.hypot(now.x - start.x, now.y - start.y) < 8) return;
      moved = true;
      if (start.gap && now.gap) {
        const next = Math.max(1, Math.min(MAX, (start.zoom * now.gap) / start.gap));
        x = now.x - innerWidth / 2 - ((start.x - innerWidth / 2 - start.px) * next) / start.zoom;
        y = now.y - innerHeight / 2 - ((start.y - innerHeight / 2 - start.py) * next) / start.zoom;
        zoom = next;
        placeSoon();
      } else if (zoom > 1) {
        x = start.px + now.x - start.x;
        y = start.py + now.y - start.y;
        if (e.pointerType === "mouse") viewer.classList.add("is-dragging");
        placeSoon();
      } else if (e.pointerType !== "mouse") {
        pic.classList.remove("is-smooth");
        pic.style.transform = `translateY(${now.y - start.y}px)`;
        shade.style.opacity = 1 - Math.min(0.5, Math.abs(now.y - start.y) / 500);
      }
    });
    const lift = (e) => {
      if (!fingers.has(e.pointerId)) return;
      settleNow();
      const now = grip();
      const pinched = start.gap > 0;
      fingers.delete(e.pointerId);
      viewer.classList.remove("is-dragging");
      if (fingers.size) {
        // One finger left on the glass keeps dragging from where it is.
        start = { ...grip(), zoom, px: x, py: y, onPicture: start.onPicture };
        return;
      }
      if (e.type === "pointercancel") { shade.style.opacity = ""; return place(true); }
      if (moved) {
        if (zoom === 1 && !pinched && e.pointerType !== "mouse" && Math.abs(now.y - start.y) > 90 && Math.abs(now.y - start.y) > Math.abs(now.x - start.x)) return close();
        shade.style.opacity = "";
        return place(true);
      }
      // Close on the click that follows, or it would land on the page behind.
      if (!start.onPicture) { beside = true; return; }
      if (e.pointerType === "mouse") return zoomTo(zoom > 1 ? 1 : 2.2, e.clientX, e.clientY);
      const again = e.timeStamp - tapped.at < 320 && Math.hypot(e.clientX - tapped.x, e.clientY - tapped.y) < 40;
      tapped = { at: again ? 0 : e.timeStamp, x: e.clientX, y: e.clientY };
      if (again) zoomTo(zoom > 1 ? 1 : 2.8, e.clientX, e.clientY);
    };
    viewer.addEventListener("click", () => { if (beside) { beside = false; close(); } });
    viewer.addEventListener("pointerup", lift);
    viewer.addEventListener("pointercancel", lift);
    viewer.addEventListener("close", () => {
      fingers.clear();
      leaving = false;
      viewer.classList.remove("is-dragging");
      if (source) source.style.visibility = "";
    });
    addEventListener("resize", () => { if (viewer.open) { size(); place(); } });
  }

  // ---- One scroll, one screen. Only with a mouse or trackpad on a desktop-size
  // window: touch keeps its own scrolling, and so does anyone who asked for
  // reduced motion. A screen that doesn't fit scrolls normally to its edge first.
  const screens = [...document.querySelectorAll(".screen")];
  const depth = document.querySelector(".depth");
  const paging = matchMedia("(min-width: 981px) and (hover: hover) and (pointer: fine) and (prefers-reduced-motion: no-preference)");
  const navHeight = () => document.querySelector(".nav").offsetHeight;
  const lastTop = () => doc.scrollHeight - innerHeight;
  const topOf = (el) => Math.min(lastTop(), Math.round(el.getBoundingClientRect().top + scrollY - navHeight()));
  const currentScreen = () => {
    let found = 0;
    screens.forEach((el, i) => { if (topOf(el) <= scrollY + (innerHeight - navHeight()) * 0.45) found = i; });
    return found;
  };
  // The last screen owns the footer too.
  const endOf = (i) => (i === screens.length - 1 ? lastTop()
    : Math.min(lastTop(), Math.max(topOf(screens[i]), Math.round(screens[i].getBoundingClientRect().bottom + scrollY - innerHeight))));
  let moving = 0;
  let movedAt = 0;
  const glideTo = (target) => {
    cancelAnimationFrame(moving);
    const from = scrollY;
    const distance = target - from;
    if (Math.abs(distance) < 2) return;
    const time = Math.min(1100, 620 + Math.abs(distance) * 0.12);
    const started = performance.now();
    const frame = (t) => {
      const k = Math.min(1, Math.max(0, (t - started) / time));
      const eased = k < 0.5 ? 4 * k * k * k : 1 - Math.pow(-2 * k + 2, 3) / 2;
      scrollTo({ top: from + distance * eased, behavior: "instant" });
      if (k < 1) moving = requestAnimationFrame(frame);
      else { moving = 0; movedAt = performance.now(); }
    };
    moving = requestAnimationFrame(frame);
  };
  // Returns false when the browser should just scroll.
  const turn = (down, amount) => {
    const i = currentScreen();
    const top = topOf(screens[i]);
    const bottom = endOf(i);
    const room = down ? bottom - scrollY : scrollY - top;
    if (room > 12) {
      if (room > amount) return false;
      glideTo(down ? bottom : top);
      return true;
    }
    const next = screens[i + (down ? 1 : -1)];
    // Going up into a tall screen lands on its end, where reading left off.
    if (next) glideTo(down ? topOf(next) : endOf(i - 1));
    return true;
  };

  let wheelAt = 0;
  let wheelSize = 0;
  addEventListener("wheel", (e) => {
    if (!paging.matches || e.ctrlKey || e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    const size = Math.abs(e.deltaY) * (e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? innerHeight : 1);
    const now = performance.now();
    // A trackpad keeps sending ever smaller steps after the fingers lift.
    // Those belong to the scroll that already happened.
    const fresh = now - wheelAt > 140 || size > wheelSize * 1.35 + 4 || (size >= 60 && size === wheelSize && now - movedAt > 120);
    wheelAt = now;
    wheelSize = size;
    if (moving) return e.preventDefault();
    if (!fresh && now - movedAt < 900) return e.preventDefault();
    if (size < 3) return e.preventDefault();
    if (turn(e.deltaY > 0, size)) e.preventDefault();
  }, { passive: false });

  addEventListener("keydown", (e) => {
    if (!paging.matches || e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented) return;
    if (e.key === " " && e.target.closest("a, button, summary")) return;
    const down = { ArrowDown: true, PageDown: true, " ": !e.shiftKey, ArrowUp: false, PageUp: false }[e.key];
    if (down === undefined) return;
    if (moving || turn(down, e.key.startsWith("Arrow") ? 60 : innerHeight * 0.85)) e.preventDefault();
  });

  document.addEventListener("click", (e) => {
    const link = e.target.closest('a[href^="#"]');
    const target = link && document.getElementById(link.getAttribute("href").slice(1));
    const screen = target?.closest(".screen");
    if (!screen || !paging.matches) return;
    e.preventDefault();
    history.replaceState(null, "", screen === screens[0] ? location.pathname : link.getAttribute("href"));
    glideTo(topOf(screen));
    // Keep keyboard users where they just went.
    target.tabIndex = -1;
    target.focus({ preventScroll: true });
  });

  // Never rest between two screens, for example after resizing the window or
  // dragging the scrollbar.
  const settle = () => {
    if (!paging.matches || moving) return;
    const i = currentScreen();
    const top = topOf(screens[i]);
    const bottom = endOf(i);
    if (scrollY < top - 2) glideTo(top);
    else if (scrollY > bottom + 2) glideTo(bottom);
  };
  let resting;
  const mark = () => {
    const i = currentScreen();
    depth.querySelectorAll("a").forEach((a, k) => (k === i ? a.setAttribute("aria-current", "true") : a.removeAttribute("aria-current")));
    clearTimeout(resting);
    resting = setTimeout(settle, 350);
  };
  const syncPaging = () => { depth.hidden = !paging.matches; };
  paging.addEventListener("change", syncPaging);
  syncPaging();
  addEventListener("scroll", mark, { passive: true });
  addEventListener("resize", mark);
  mark();

  // ---- The status slime. A real little 3D model: a darker cube inside a
  // see-through one, both covered in square texels and lit per side. It turns
  // towards the pointer, hops when the API answers and is made of magma when
  // it doesn't. It only draws while it is on screen.
  const makeSlime = (canvas, row) => {
    const W = 124, H = 142, UNIT = 25, GROUND = 124, WIDTH = 1.25, HEIGHT = 1.25;
    const ctx = canvas.getContext("2d");
    // The jelly is painted solid on its own sheet and then laid over the core
    // see-through, so overlapping texels don't add up.
    const sheet = document.createElement("canvas");
    const jelly = sheet.getContext("2d");
    let pen = ctx;
    const still = matchMedia("(prefers-reduced-motion: reduce)");
    const N = 8;
    const FACES = [
      // name, light, normal, and the corner + axes that texels run along
      { n: [0, 1, 0], light: 1, at: (u, v) => [u, 1, v] },
      { n: [0, 0, 1], light: 0.8, at: (u, v) => [u, -v, 1] },
      { n: [1, 0, 0], light: 0.62, at: (u, v) => [1, -v, -u] },
      { n: [-1, 0, 0], light: 0.62, at: (u, v) => [-1, -v, u] },
      { n: [0, 0, -1], light: 0.8, at: (u, v) => [-u, -v, -1] },
    ];
    // Each side gets its own patchy texture from a fixed seed.
    const texture = (seed, shades) => FACES.map((_, f) => {
      const rnd = random(seed + f * 131);
      const t = Array.from({ length: N * N }, () => shades[Math.floor(rnd() * shades.length)]);
      for (let k = 0; k < 9; k++) {
        const x = Math.floor(rnd() * (N - 1)), y = Math.floor(rnd() * (N - 1)), wide = rnd() < 0.5, c = shades[Math.floor(rnd() * shades.length)];
        t[y * N + x] = c;
        t[wide ? y * N + x + 1 : (y + 1) * N + x] = c;
      }
      return t;
    });
    const G = {
      ok: { shell: [[150, 232, 124], [140, 221, 115], [161, 240, 135], [130, 208, 106]], core: [[92, 178, 68], [83, 165, 61], [102, 190, 77], [75, 151, 55]], eye: [20, 48, 16], pupil: [6, 20, 5] },
      wait: { shell: [[176, 180, 190], [167, 171, 181], [186, 190, 200], [158, 162, 172]], core: [[98, 102, 110], [91, 95, 103], [105, 109, 117], [84, 88, 96]], eye: [34, 36, 42], pupil: [16, 17, 21] },
      down: { shell: [[74, 26, 20], [62, 21, 17], [86, 31, 23], [54, 18, 15]], glow: [[255, 138, 30], [255, 178, 56], [226, 92, 20]], eye: [255, 190, 64], pupil: [196, 74, 14] },
    };
    for (const k in G) {
      G[k].shellTex = texture(7, G[k].shell);
      if (G[k].core) G[k].coreTex = texture(57, G[k].core);
    }
    // Glowing seams wander across the magma, staying clear of the face.
    G.down.shellTex.forEach((t, f) => {
      const rnd = random(900 + f * 17);
      for (const start of [1, 6]) {
        let y = start;
        for (let x = 0; x < N; x++) {
          if (rnd() < 0.45) y = Math.max(0, Math.min(N - 1, y + (rnd() < 0.5 ? -1 : 1)));
          if (f === 1) continue;
          t[y * N + x] = G.down.glow[Math.floor(rnd() * 3)];
        }
      }
      // The face side only smoulders in two corners.
      if (f === 1) [[0, 0], [1, 0], [0, 1], [7, 6], [7, 7], [6, 7], [7, 5]].forEach(([x, y], k) => { t[y * N + x] = G.down.glow[k % 3]; });
    });

    let yaw = -0.55, pitch = 0.42, wantYaw = yaw, wantPitch = pitch;
    let watched = -1e9, glanceAt = 0, hopAt = -1e9, nextHop = 1500, running = 0, visible = false;
    const mood = () => (row.classList.contains("is-ok") ? "ok" : row.classList.contains("is-down") ? "down" : "wait");

    const draw = (lift, squash) => {
      const dpr = Math.min(3, devicePixelRatio || 1);
      if (canvas.width !== Math.round(W * dpr)) { canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr); }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, W, H);
      const look = G[mood()];
      const cy = Math.cos(yaw), sy = Math.sin(yaw), cp = Math.cos(pitch), sp = Math.sin(pitch);
      const wide = WIDTH / Math.sqrt(squash);
      const spin = ([x, y, z]) => [x * cy + z * sy, y, -x * sy + z * cy];
      const project = (point) => {
        const [x, y, z] = spin(point);
        return [W / 2 + x * UNIT * wide, GROUND - lift - ((y + 1) * HEIGHT * squash * cp - z * wide * sp) * UNIT];
      };
      // Shadow, smaller while in the air.
      ctx.fillStyle = `rgba(0, 0, 0, ${0.42 - lift * 0.012})`;
      ctx.beginPath();
      ctx.ellipse(W / 2, GROUND, UNIT * 1.32 * WIDTH * (1 - lift * 0.014), UNIT * 0.6 * WIDTH * (1 - lift * 0.014), 0, 0, 7);
      ctx.fill();

      const quad = (at, u0, v0, u1, v1, half, low, c, light) => {
        const corner = (u, v) => { const [x, y, z] = at(u, v); return project([x * half, y * half + low, z * half]); };
        const p = [corner(u0, v0), corner(u1, v0), corner(u1, v1), corner(u0, v1)];
        pen.fillStyle = `rgb(${c[0] * light}, ${c[1] * light}, ${c[2] * light})`;
        pen.beginPath();
        p.forEach(([x, y], k) => (k ? pen.lineTo(x, y) : pen.moveTo(x, y)));
        pen.fill();
      };
      const facing = (f) => { const [, y, z] = spin(f.n); return y * sp + z * cp > 0.001; };
      const box = (tex, half, low, front) => FACES.forEach((f, i) => {
        if (facing(f) !== front) return;
        const step = 2 / N, over = 0.012; // tiny overlap, so no hairlines show
        for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {
          quad(f.at, -1 + x * step, -1 + y * step, Math.min(1, -1 + (x + 1) * step + over), Math.min(1, -1 + (y + 1) * step + over), half, low, tex[i][y * N + x], f.light);
        }
      });
      const face = (half, low, deep) => {
        if (!facing(FACES[1])) return;
        const at = (u, v) => [u, -v, deep];
        const s = 2 / N;
        const px = (x, y, w, h, c) => quad(at, -1 + x * s, -1 + y * s, -1 + (x + w) * s, -1 + (y + h) * s, half, low, c, 1);
        px(1, 2, 2, 2, look.eye); px(5, 2, 2, 2, look.eye);
        px(yaw > 0.12 ? 2 : 1, 3, 1, 1, look.pupil); px(yaw > 0.12 ? 6 : 5, 3, 1, 1, look.pupil);
        if (look === G.down) { px(3, 5, 2, 1, look.eye); px(2, 6, 1, 1, look.eye); px(5, 6, 1, 1, look.eye); } else px(3, 5, 2, 1, look.eye);
      };
      if (look.coreTex) {
        const layer = (front, alpha) => {
          sheet.width = canvas.width;
          sheet.height = canvas.height;
          jelly.setTransform(dpr, 0, 0, dpr, 0, 0);
          pen = jelly;
          box(look.shellTex, 1, 0, front);
          pen = ctx;
          ctx.globalAlpha = alpha;
          ctx.drawImage(sheet, 0, 0, W, H);
          ctx.globalAlpha = 1;
        };
        layer(false, 0.72);
        box(look.coreTex, 0.7, -0.06, true);
        face(0.7, -0.06, 1.04);
        layer(true, 0.4);
        // Seen through the jelly the eyes would fade: bring them back up a bit.
        ctx.globalAlpha = 0.55;
        face(0.7, -0.06, 1.04);
        ctx.globalAlpha = 1;
      } else {
        box(look.shellTex, 1, 0, true);
        face(1, 0, 1.01);
      }
    };
    // Hop: crouch, fly, land flat, wobble. Returns height and squash.
    const pose = (t) => {
      if (t < 0 || t > 1150) return [0, 1];
      if (t < 160) return [0, 1 - 0.2 * Math.sin((t / 160) * Math.PI / 2)];
      if (t < 620) { const k = (t - 160) / 460; return [4 * k * (1 - k) * 21, 1.1 - 0.06 * k]; }
      const k = (t - 620) / 530;
      return [0, 1 - 0.3 * Math.exp(-4 * k) * Math.cos(k * 11)];
    };
    const hop = () => { if (!still.matches && performance.now() - hopAt > 1150) { hopAt = performance.now(); wake(); } };
    const frame = (now) => {
      running = 0;
      if (!visible || document.hidden) return;
      const state = mood();
      if (!still.matches) {
        if (state === "ok" && now > nextHop) { hop(); nextHop = now + 4200 + Math.random() * 3800; }
        // Nobody to watch: look around.
        if (now - watched > 4000 && now > glanceAt) {
          wantYaw = (Math.random() < 0.5 ? -1 : 1) * (0.25 + Math.random() * 0.4);
          wantPitch = 0.36 + Math.random() * 0.16;
          glanceAt = now + 1600 + Math.random() * 2200;
        }
      }
      yaw += (wantYaw - yaw) * 0.13;
      pitch += (wantPitch - pitch) * 0.13;
      const [lift, squash] = pose(now - hopAt);
      const breath = still.matches ? 0 : Math.sin(now / (state === "down" ? 900 : 520)) * (state === "down" ? 0.045 : 0.018);
      draw(lift, squash + breath);
      if (!still.matches || Math.abs(wantYaw - yaw) > 0.004) wake();
    };
    const wake = () => { if (!running && visible) running = requestAnimationFrame(frame); };

    addEventListener("pointermove", (e) => {
      if (e.pointerType === "touch" || !visible) return;
      const box = canvas.getBoundingClientRect();
      const dx = e.clientX - (box.left + box.width / 2);
      const dy = e.clientY - (box.top + box.height * 0.6);
      wantYaw = Math.max(-0.68, Math.min(0.68, Math.atan2(dx, 300)));
      wantPitch = Math.max(0.22, Math.min(0.62, 0.42 + dy / 1600));
      watched = performance.now();
      wake();
    }, { passive: true });
    canvas.addEventListener("click", hop);
    document.addEventListener("visibilitychange", wake);
    new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; wake(); }).observe(canvas);
    new MutationObserver(wake).observe(row, { attributes: true, attributeFilter: ["class"] });
  };

  // Status board: live health of the cosmetics API, checked from the browser.
  // The response never contains anything sensitive: status, version, uptime.
  const statusRow = document.getElementById("status-api");
  if (statusRow) {
    const badge = document.getElementById("status-api-badge");
    const metrics = document.getElementById("status-api-metrics");
    const note = document.getElementById("status-api-note");
    const checked = document.getElementById("status-checked");
    const refresh = document.getElementById("status-refresh");
    const set = (id, text) => {
      const el = document.getElementById(id);
      if (el) el.textContent = text;
    };
    const uptime = (seconds) => {
      const d = Math.floor(seconds / 86400);
      const h = Math.floor((seconds % 86400) / 3600);
      const m = Math.floor((seconds % 3600) / 60);
      if (d > 0) return `${d} d ${h} h`;
      if (h > 0) return `${h} h ${m} min`;
      return `${m} min`;
    };
    const stamp = () => {
      if (checked) checked.textContent = `${new Date().toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}`;
    };
    const check = async () => {
      statusRow.classList.add("is-checking");
      if (badge.textContent !== "Operational") badge.textContent = "Checking…";
      note.hidden = true;
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 8000);
      const started = performance.now();
      try {
        const res = await fetch("https://api.getvanta.xyz/health", { signal: controller.signal, cache: "no-store" });
        if (!res.ok) throw new Error(res.status);
        const data = await res.json();
        const ms = Math.round(performance.now() - started);
        set("status-api-latency", `${ms} ms`);
        set("status-api-uptime", uptime(Number(data.uptime_seconds) || 0));
        set("status-api-version", String(data.api || data.version || "—"));
        metrics.hidden = false;
        badge.textContent = "Operational";
        statusRow.classList.remove("is-down");
        statusRow.classList.add("is-ok");
      } catch {
        for (const id of ["latency", "uptime", "version"]) set(`status-api-${id}`, "—");
        badge.textContent = "Unreachable";
        note.textContent = "Could not reach the API from here. It may be down, or your network or an extension may be blocking it. The launcher will keep retrying on its own.";
        note.hidden = false;
        statusRow.classList.remove("is-ok");
        statusRow.classList.add("is-down");
      } finally {
        clearTimeout(timer);
        statusRow.classList.remove("is-checking");
        stamp();
      }
    };
    makeSlime(document.getElementById("slime"), statusRow);

    refresh.hidden = false;
    refresh.addEventListener("click", check);
    // Refresh only while the tab is visible; the fetch is tiny but pointless in the background.
    setInterval(() => { if (!document.hidden) check(); }, 60000);
    check();
  }

  if (preferred && !mobile) {
    document.querySelector(`[data-asset="${preferred}"]`)?.classList.add("recommended");
    label.textContent = os === "windows" ? "Download for Windows" : "Download for Linux";
  }

  const RELEASES = "https://github.com/Inpriv/vanta/releases";
  const numberOf = (release) => String(release.tag_name || "").replace(/^v/, "");
  const fileOf = (release, key) => {
    const files = release.assets || [];
    return files.find((a) => matchers[key](a.name))
      // The first releases only had the Linux archive under its versioned name.
      || (key === "linux" ? files.find((a) => /-x86_64-linux\.tar\.gz$/.test(a.name)) : undefined);
  };

  const picker = document.getElementById("version");

  // Point the download section at one release.
  const offer = (release, latest) => {
    const version = numberOf(release);
    const date = new Date(release.published_at).toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" });
    document.getElementById("release-line").textContent = picker.hidden ? `Version ${version}, ${date}` : date;
    // Microsoft sign-in arrived in 0.1.13.
    const signIn = version.localeCompare("0.1.13", "en", { numeric: true }) >= 0;
    const note = document.getElementById("release-note");
    note.textContent = `Older version${signIn ? "" : " without Microsoft sign-in"}. Vanta will offer to update.`;
    note.hidden = release === latest;
    for (const key of Object.keys(matchers)) {
      const link = document.querySelector(`[data-asset="${key}"]`);
      // Never leave a button on another version than the one that was picked.
      if (link) link.href = fileOf(release, key)?.browser_download_url || `${RELEASES}/tag/${release.tag_name}`;
    }
  };

  fetch("https://api.github.com/repos/Inpriv/vanta/releases?per_page=100", { headers: { Accept: "application/vnd.github+json" } })
    .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
    .then((all) => {
      const releases = all
        .filter((r) => !r.draft && !r.prerelease)
        .sort((a, b) => numberOf(b).localeCompare(numberOf(a), "en", { numeric: true }));
      const latest = releases[0];
      if (!latest) return;
      const version = numberOf(latest);
      offer(latest, latest);

      // The big button at the top always stays on the newest version.
      const file = preferred && !mobile && fileOf(latest, preferred);
      if (file) {
        primary.href = file.browser_download_url;
        hint.textContent = `Version ${version} · ${(file.size / 1e6).toFixed(1)} MB · Free and open source`;
      }

      if (releases.length > 1) {
        const select = picker.querySelector("select");
        select.replaceChildren(...releases.map((r) => new Option(`Version ${numberOf(r)}`, r.tag_name)));
        select.value = latest.tag_name;
        select.addEventListener("change", () => offer(releases.find((r) => r.tag_name === select.value) || latest, latest));
        picker.hidden = false;
        document.getElementById("older").hidden = true;
        offer(latest, latest);
      }

      // Keep the SoftwareApplication structured data at the released version.
      const ld = document.getElementById("ld-json");
      if (ld) {
        try {
          const data = JSON.parse(ld.textContent);
          const app = (data["@graph"] || []).find((node) => node["@type"] === "SoftwareApplication");
          if (app) {
            app.softwareVersion = version;
            app.dateModified = String(latest.published_at).slice(0, 10);
            ld.textContent = JSON.stringify(data);
          }
        } catch { /* static fallback is fine */ }
      }
    })
    .catch(() => { /* Links already point at the releases page. */ });
})();
