// Small helpers shared by every page.
import { call, file } from "./backend.js";

export function h(tag, props, ...kids) {
  const [t, ...cls] = tag.split(".");
  const e = document.createElement(t || "div");
  if (cls.length) e.className = cls.join(" ");
  if (props && (typeof props !== "object" || props instanceof Node || Array.isArray(props))) {
    kids.unshift(props);
    props = null;
  }
  for (const k in props || {}) {
    const v = props[k];
    if (v == null || v === false) continue;
    if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (k === "style" && typeof v === "object") for (const s in v) e.style.setProperty(s, v[s]);
    else if (k === "class") e.className += (e.className ? " " : "") + v;
    else if (k === "html") e.innerHTML = v;
    else if (k in e && k !== "list") e[k] = v;
    else e.setAttribute(k, v);
  }
  for (const c of kids.flat(9)) if (c != null && c !== false && c !== "") e.append(c);
  return e;
}

/** Ask the app for something. What goes wrong reads as a sentence. */
export const api = (path, body, method) => call(path, body, method).catch(e => { throw new Error(cap(e.message) + (/[.?!]$/.test(e.message) ? "" : ".")); });

export const cap = s => (s ? s[0].toUpperCase() + s.slice(1) : s);
export const plural = (n, one, many = one + "s") => `${n} ${n === 1 ? one : many}`;

const path = (d, more = "") => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" ${more}>${d}</svg>`;
export const icons = {
  first: path('<path d="M18 6l-6 6 6 6M7 6v12"/>'),
  prev: path('<path d="M15 6l-6 6 6 6"/>'),
  next: path('<path d="M9 6l6 6-6 6"/>'),
  last: path('<path d="M6 6l6 6-6 6M17 6v12"/>'),
  play: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M8 5.5v13a.6.6 0 00.9.5l10.4-6.5a.6.6 0 000-1L8.9 5a.6.6 0 00-.9.5z"/></svg>',
  pause: '<svg viewBox="0 0 24 24" fill="currentColor"><rect x="7" y="5.5" width="3.6" height="13" rx="1"/><rect x="13.4" y="5.5" width="3.6" height="13" rx="1"/></svg>',
  again: path('<path d="M4.5 12a7.5 7.5 0 107.5-7.5c-2.4 0-4.4 1-6 2.700M5.500 3.500V7.500H9.500"/>'),
  close: path('<path d="M7 7l10 10M17 7L7 17"/>'),
  flip: path('<path d="M8 4v15M8 4L4.500 7.500M8 4l3.500 3.500M16 20V5M16 20l-3.500-3.500M16 20l3.500-3.500"/>'),
  gear: path('<circle cx="12" cy="12" r="3"/><path d="M12 3.500v2.200M12 18.300v2.200M3.500 12h2.200M18.300 12h2.200M6 6l1.600 1.600M16.400 16.400L18 18M18 6l-1.600 1.600M7.600 16.400L6 18"/>'),
  back: path('<path d="M10 6l-6 6 6 6M4 12h16"/>'),
  lines: path('<path d="M5 7h14M5 12h10M5 17h6"/>'),
  more: '<svg viewBox="0 0 24 24" fill="currentColor"><circle cx="6" cy="12" r="1.700"/><circle cx="12" cy="12" r="1.700"/><circle cx="18" cy="12" r="1.700"/></svg>',
  dart: path('<path d="M4 12h15M13 6l6 6-6 6"/>', 'stroke-width="3.2"').replace('stroke-width="2" ', ""),
  link: path('<path d="M9 5H5v14h14v-4M13 5h6v6M19 5l-9 9"/>'),
};
export const icon = n => h("span.icon", { html: icons[n], "aria-hidden": "true" });

const glyph = {
  star: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M12 3.200l2.600 5.700 6.200.700-4.600 4.200 1.300 6.100L12 16.800l-5.500 3.100 1.300-6.100L3.200 9.600l6.200-.700z"/></svg>',
  check: path('<path d="M5.500 12.500l4.300 4.300 8.700-9.300"/>', 'stroke-width="3.200"').replace('stroke-width="2" ', ""),
  book: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M11.200 6.600C9.500 5.500 7 5 3.800 5v12.300c3 0 5.500.500 7.400 1.700zM12.800 6.600c1.700-1.100 4.200-1.600 7.400-1.600v12.300c-3 0-5.500.500-7.400 1.700z"/></svg>',
  cross: path('<path d="M7 7l10 10M17 7L7 17"/>', 'stroke-width="3.400"').replace('stroke-width="2" ', ""),
  only: path('<path d="M5 12h13M13 7l5 5-5 5"/>', 'stroke-width="3"').replace('stroke-width="2" ', ""),
};
const cls = (name, colour, mark, loud = false) => ({ name, colour, html: glyph[mark] || `<b>${mark}</b>`, loud });
/** What each verdict looks like. `loud` ones are marked in the move list. */
export const CLASS = {
  brilliant: cls("Brilliant", "#25bfae", "!!", true),
  great: cls("Great", "#6b9bd8", "!", true),
  tricky: cls("Tricky", "#b48af0", "!?", true),
  best: cls("Best", "#86b84c", "star"),
  excellent: cls("Excellent", "#86b84c", "check"),
  good: cls("Good", "#7f9c78", "check"),
  book: cls("Book", "#b3946c", "book"),
  forced: cls("Forced", "#80827f", "only"),
  inaccuracy: cls("Inaccuracy", "#f0bf47", "?!", true),
  mistake: cls("Mistake", "#ee8d3a", "?", true),
  miss: cls("Miss", "#f07264", "cross", true),
  blunder: cls("Blunder", "#e5453b", "??", true),
};
export const badge = (c, size = "") => h("span.mark" + (size ? "." + size : ""), { html: CLASS[c].html, style: { "--c": CLASS[c].colour } });

/** Text with {e5} squares, {e5:queen} pieces and «Nf3|g1f3» moves in it. `on` gets hover and press. A move may bring the way to it, counted from before the move that is discussed. */
export function rich(text, on = {}) {
  const out = [];
  let k = 0;
  for (const m of text.matchAll(/«([^|»]+)\|([^|»]+)(?:\|(\d+|~[a-h1-8nbrq.]+))?»|\{([a-h][1-8])(?::([^}]+))?\}/g)) {
    out.push(text.slice(k, m.index));
    k = m.index + m[0].length;
    if (m[4]) out.push(h("span.sq", { onmouseenter: () => on.square?.(m[4]), onmouseleave: () => on.square?.(null) }, m[5] || m[4]));
    else {
      const uci = m[2], way = m[3]?.[0] === "~" ? m[3].slice(1).split(".") : null, ply = m[3] == null || way ? null : +m[3];
      const move = way && on.way ? on.way(way) : ply == null ? on.link?.(uci, m[1]) : on.ply && (() => on.ply(ply));
      out.push(h(move ? "button.mv" : "span.mv", { class: (ply == null && on.tint?.(uci)) || null, onmouseenter: () => on.arrow?.(uci, ply), onmouseleave: () => on.arrow?.(null), onclick: move || null }, m[1]));
    }
  }
  out.push(text.slice(k));
  return out;
}

export const evaluation = (cp, mate) => {
  if (mate != null) return mate === 0 ? "#" : `M${Math.abs(mate)}`;
  if (cp == null) return "";
  const v = Math.abs(cp) / 100;
  return (cp > 4 ? "+" : cp < -4 ? "−" : "") + (v >= 10 ? Math.round(v) : v.toFixed(1));
};

/** 600+5 -> 10+5, 1/86400 -> 1 day */
export function tempo(tc) {
  if (!tc || tc === "-" || tc === "?") return "";
  const d = tc.match(/^1\/(\d+)$/);
  if (d) return plural(Math.round(d[1] / 86400), "day");
  const m = tc.match(/^(\d+)(?:\+(\d+))?/);
  if (!m) return "";
  const s = +m[1], base = s >= 60 ? +(s / 60).toFixed(1) : `${s} s`;
  return m[2] && m[2] !== "0" ? `${base}+${m[2]}` : typeof base === "string" ? base : `${base} min`;
}

export function when(t) {
  if (!t) return "";
  const d = new Date(t * 1000), now = new Date(), days = (new Date(now.toDateString()) - new Date(d.toDateString())) / 864e5;
  if (days <= 0) return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  if (days === 1) return "Yesterday";
  if (days < 7) return d.toLocaleDateString([], { weekday: "long" });
  return d.toLocaleDateString([], { day: "numeric", month: "short", ...(d.getFullYear() !== now.getFullYear() ? { year: "numeric" } : {}) });
}

export const clock = s => {
  if (s == null) return "";
  const t = Math.floor(s), m = Math.floor(t / 60) % 60, hh = Math.floor(t / 3600);
  if (t < 20) return `0:${s.toFixed(1).padStart(4, "0")}`;
  return (hh ? hh + ":" + String(m).padStart(2, "0") : m) + ":" + String(t % 60).padStart(2, "0");
};
export const spent = s => (s == null ? "" : s < 9.95 ? `${s.toFixed(1)} s` : s < 60 ? `${Math.round(s)} s` : `${Math.floor(s / 60)} min ${Math.round(s % 60)} s`);

/** Win chances over the game as a filled shape. */
export function area(points, n) {
  const pts = points.map((w, i) => (w == null ? null : [i, 100 - w])).filter(Boolean);
  if (!pts.length) return "";
  return `M${pts[0][0]},100 ` + pts.map(p => `L${p[0]},${p[1].toFixed(1)}`).join(" ") + ` L${pts.at(-1)[0]},100 Z`;
}

export const prefs = {
  v: {},
  get(k, d) { return this.v[k] ?? d; },
  async set(o) {
    Object.assign(this.v, o);
    await api("prefs", o);
  },
};

// Board sounds: recordings of real pieces, one file per set with a quarter of a second for each sound.
const SLOT = 0.25, TAKES = { move: [0, 1, 2], capture: [3, 4], check: [5] };
let ac = null, prev = -1;
const sets = {};
function load(set) {
  return (sets[set] ??= fetch(file(`sounds/${set}.wav`)).then(r => (r.ok ? r.arrayBuffer() : Promise.reject())).then(b => ac.decodeAudioData(b)).catch(() => { delete sets[set]; }));
}
/** kind: move, capture, castle, check or end. `set` plays another set than the chosen one. */
export async function sound(kind, set) {
  // `sound` is the plain on and off switch from before there were sets.
  const now = set || prefs.get("sounds", prefs.get("sound", true) ? "soft" : "off");
  if (now === "off" || document.hidden || !navigator.userActivation?.hasBeenActive) return;
  ac ??= new AudioContext({ latencyHint: "interactive" });
  if (ac.state === "suspended") ac.resume().catch(() => {});
  const buf = await load(now);
  if (!buf) return;
  const play = (k, at = 0, gain = 1) => {
    // Not the same take twice in a row, and never quite as loud.
    const list = TAKES[k].filter(x => x !== prev || TAKES[k].length === 1), n = (prev = list[Math.floor(Math.random() * list.length)]);
    const src = ac.createBufferSource(), g = ac.createGain();
    src.buffer = buf;
    src.playbackRate.value = 0.985 + Math.random() * 0.03;
    g.gain.value = 0.8 * gain * (0.92 + Math.random() * 0.08);
    src.connect(g).connect(ac.destination);
    src.start(ac.currentTime + at, n * SLOT, SLOT - 0.004);
  };
  if (kind === "castle") play("move"), play("move", 0.13, 0.85);
  else if (kind === "end") play("capture"), play("move", 0.19, 0.75);
  else play(kind);
}
