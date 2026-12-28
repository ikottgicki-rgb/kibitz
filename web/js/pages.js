// The list of games, habits, practice and settings.
import { h, api, cap, plural, icon, CLASS, badge, tempo, when, area, prefs, rich, sound } from "./ui.js";
import { file, depth } from "./backend.js";
import { Review } from "./review.js";

const mine = g => (g.you === "w" ? g.summary?.white : g.you === "b" ? g.summary?.black : null);
const outcome = g => (g.result === "1/2-1/2" ? "draw" : g.result !== "1-0" && g.result !== "0-1" ? "none" : !g.you ? "none" : (g.result === "1-0") === (g.you === "w") ? "win" : "loss");
const spark = (g, cls = "spark") => {
  const p = g.summary?.graph;
  if (!p?.length) return h("span." + cls);
  const v = g.you === "b" ? p.map(x => 100 - x) : p;
  return h("span." + cls, { html: `<svg viewBox="0 0 ${p.length - 1 || 1} 100" preserveAspectRatio="none"><path d="${area(v, p.length)}"/></svg>` });
};

let synced = 0;

export class Home {
  constructor(host, go) {
    this.go = go;
    this.host = host;
    this.list = h("div.games");
    this.note = h("p.note");
    this.input = h("textarea", { rows: 1, placeholder: "Paste a link, PGN or position", spellcheck: false, "aria-label": "Game link, PGN or position" });
    this.input.addEventListener("input", () => this.grow());
    this.input.addEventListener("keydown", e => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); this.add(); } });
    this.input.addEventListener("paste", () => setTimeout(() => this.input.value.trim() && this.add(), 0));
    this.root = h("div.page.home-page", h("form.add", { onsubmit: e => { e.preventDefault(); this.add(); } }, this.input, h("button.main", { type: "submit" }, "Open")), this.note, this.list, (this.more = h("div.more-row")));
    host.replaceChildren(this.root);
    this.load();
  }
  grow() {
    this.input.style.height = "auto";
    this.input.style.height = Math.min(220, this.input.scrollHeight + 2) + "px";
  }
  async load() {
    this.games = await api("games?limit=80").catch(e => { this.say(e.message, true); return []; });
    if (this.dead) return;
    this.draw();
    const u = prefs.get("chesscom", "") || prefs.get("lichess", "");
    if (u && Date.now() - synced > 60000) {
      synced = Date.now();
      this.say("Looking for new games");
      const r = await api("sync", {}).catch(e => ({ new: 0, errors: [e.message] }));
      if (this.dead) return;
      this.say(r.errors?.length ? r.errors.map(cap).join(". ") + "." : "", !!r.errors?.length);
      if (r.new) {
        this.games = await api("games?limit=80");
        this.draw();
      }
    }
    this.watch();
  }
  /** Reviews that run in the background show up as they finish. */
  async watch() {
    clearTimeout(this.timer);
    const q = await api("queue").catch(() => null);
    if (this.dead || !q) return;
    const left = q.waiting + (q.now ? 1 : 0);
    if (left !== this.left && this.left != null) {
      this.games = await api("games?limit=" + Math.max(80, this.games.length));
      if (this.dead) return;
      this.left = left;
      this.draw();
    }
    this.left = left;
    this.now = q.now;
    this.draw_more();
    if (left) this.timer = setTimeout(() => this.watch(), 2500);
  }
  close() {
    this.dead = true;
    clearTimeout(this.timer);
  }
  say(t, bad) {
    this.note.textContent = t || "";
    this.note.classList.toggle("trouble", !!bad);
  }
  async add() {
    const text = this.input.value.trim();
    if (!text) return this.input.focus();
    this.say("Reading");
    try {
      const r = await api("add", { text });
      this.input.value = "";
      this.grow();
      this.say("");
      if (r.fen) return this.go("#/position/" + encodeURIComponent(r.fen));
      if (r.ids.length === 1) return this.go("#/game/" + r.ids[0]);
      this.games = await api("games?limit=80");
      this.say(plural(r.ids.length, "game") + " added");
      this.draw();
    } catch (e) {
      this.say(e.message, true);
    }
  }
  draw() {
    if (!this.games.length) {
      const f = (k, label) => h("label", h("span", label), h("input", { type: "text", name: k, value: prefs.get(k, ""), autocomplete: "off", spellcheck: false }));
      const form = h("form.first", { onsubmit: async e => {
        e.preventDefault();
        await prefs.set({ chesscom: form.chesscom.value.trim(), lichess: form.lichess.value.trim() });
        synced = 0;
        this.load();
      } }, h("h2", "Get your games"), f("chesscom", "chess.com username"), f("lichess", "Lichess username"), h("button.main", "Get games"));
      this.list.replaceChildren(form);
      return this.more.replaceChildren();
    }
    let day = "";
    const out = [];
    for (const g of this.games) {
      const d = g.played ? new Date(g.played * 1000).toLocaleDateString([], { month: "long", year: "numeric" }) : "No date";
      if (d !== day) out.push(h("h3", (day = d)));
      out.push(this.row(g));
    }
    this.list.replaceChildren(...out);
    this.draw_more();
  }
  draw_more() {
    const waiting = this.games.filter(g => !g.reviewed && g.you).length;
    const kids = [];
    if (this.left) kids.push(h("span", `Reviewing, ${plural(this.left, "game")} left`), h("button.link", { onclick: async () => { await api("queue", { stop: true }); this.watch(); } }, "Stop"));
    else if (waiting) kids.push(h("button.link", { onclick: async () => { await api("queue", { count: 20 }); this.watch(); } }, `Review the last ${Math.min(20, waiting)} in the background`));
    if (this.games.length && this.games.length % 80 === 0) kids.push(h("button.link", { onclick: async () => { const m = await api("games?limit=80&offset=" + this.games.length); this.games.push(...m); this.draw(); } }, "Older games"));
    this.more.replaceChildren(...kids);
  }
  row(g) {
    const s = mine(g), o = outcome(g);
    const other = g.you === "w" ? "black" : "white";
    const name = g.you ? [h("b", g[other]), g[other + "_elo"] ? h("span.elo", g[other + "_elo"]) : ""] : [h("b", g.white), g.white_elo ? h("span.elo", g.white_elo) : "", h("span.vs", "–"), h("b", g.black), g.black_elo ? h("span.elo", g.black_elo) : ""];
    const loud = s ? ["brilliant", "great", "blunder"].filter(c => s.counts[c]).map(c => h("span.count", badge(c, "small"), s.counts[c])) : "";
    return h("a.game", { href: "#/game/" + g.id },
      h("i.res." + o, { title: { win: "Won", loss: "Lost", draw: "Draw", none: g.result }[o] }),
      h("span.names", g.you ? h("span.side-dot." + (g.you === "w" ? "white" : "black"), { title: g.you === "w" ? "You had White" : "You had Black" }) : "", name),
      h("span.opening", g.opening || g.eco),
      h("span.loud", loud),
      spark(g),
      h("span.acc", s?.accuracy != null ? s.accuracy.toFixed(1) : ""),
      h("span.tc", cap(tempo(g.tc))),
      h("span.date", when(g.played)),
      h("button.round.bin", { title: "Remove", "aria-label": "Remove this game", onclick: async e => { e.preventDefault(); e.stopPropagation(); await api("game/" + g.id, {}, "DELETE"); this.games = this.games.filter(x => x !== g); this.draw(); } }, icon("close")));
  }
}

export class Habits {
  constructor(host, go) {
    this.root = h("div.page.habits");
    host.replaceChildren(this.root);
    this.go = go;
    this.load();
  }
  close() {
    this.dead = true;
  }
  async load() {
    const v = await api("habits").catch(e => ({ error: e.message }));
    if (this.dead) return;
    if (v.error) return this.root.replaceChildren(h("p.trouble", v.error));
    const n = v.games.length;
    if (!n) return this.root.replaceChildren(h("div.empty", h("h2", "Nothing to go on yet"), h("p", "This fills up as your own games are reviewed."), h("a.main", { href: "#/" }, "Games")));
    const g = v.games.slice().reverse(), acc = g.map(x => x.accuracy).filter(x => x != null);
    const avg = a => a.reduce((x, y) => x + y, 0) / a.length;
    const top = v.kinds[0]?.count || 1;
    const lo = Math.max(0, Math.min(...acc) - 4), hi = Math.min(100, Math.max(...acc) + 2);
    const y = a => 100 - ((a - lo) / Math.max(1, hi - lo)) * 100;
    const pts = g.map((x, i) => (x.accuracy == null ? null : { ...x, l: n > 1 ? (i / (n - 1)) * 100 : 50, t: y(x.accuracy) })).filter(Boolean);
    this.root.replaceChildren(
      h("section", h("h2", `Average accuracy ${avg(acc).toFixed(1)}`), h("p.meta", `${plural(n, "reviewed game")}, ${plural(v.slips, "mistake")}${v.rushed ? `, ${v.rushed} of them played too fast` : ""}`),
        n > 1 ? h("div.trend", h("span.scale", Math.round(hi)), h("span.scale.low", Math.round(lo)), h("div.dots", pts.map(p => h("a", { href: "#/game/" + p.id, class: p.result === "1/2-1/2" ? "draw" : p.won ? "win" : "loss", title: `${p.accuracy.toFixed(1)}, ${p.result === "1/2-1/2" ? "draw" : p.won ? "won" : "lost"}, ${when(p.played)}`, style: { left: p.l + "%", top: p.t + "%" } })))) : ""),
      h("section", h("h2", "What your mistakes have in common"), v.kinds.map(k => {
        const box = h("div.examples", { hidden: true });
        const b = h("button.kind", { "aria-expanded": "false", onclick: () => {
          box.hidden = !box.hidden;
          b.setAttribute("aria-expanded", String(!box.hidden));
          if (!box.childNodes.length) box.append(...k.examples.slice(0, 40).map(x => h("a.example", { href: `#/game/${x.game}/${x.ply + 1}` }, badge(x.class, "small"), h("b", `${(x.ply >> 1) + 1}${x.ply % 2 ? "…" : "."} ${x.san}`), h("span", rich(x.head)), h("span.against", `against ${x.against}`))));
        } }, h("span.name", k.name), h("span.track", h("i", { style: { width: (100 * k.count) / top + "%" } })), h("span.num", k.count));
        return h("div", b, box);
      })));
  }
}

export class Practice {
  constructor(host, go) {
    this.host = host;
    this.go = go;
    this.load();
  }
  close() {
    this.dead = true;
    this.view?.close();
  }
  async load() {
    const v = await api("practice").catch(e => ({ error: e.message }));
    if (this.dead) return;
    const say = (t, p) => this.host.replaceChildren(h("div.page", h("div.empty", h("h2", t), h("p", p), h("a.main", { href: "#/" }, "Games"))));
    if (v.error) return say("Something went wrong", v.error);
    this.items = v.items.filter(x => x.due <= v.now);
    if (!v.items.length) return say("Nothing to practise yet", "Positions where you missed a clearly better move land here once your games are reviewed.");
    if (!this.items.length) {
      const next = Math.min(...v.items.map(x => x.due));
      return say("Done for today", `${plural(v.items.length, "position")} saved. The next one comes back ${new Date(next * 1000).toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}.`);
    }
    this.next();
  }
  async next() {
    const x = this.items.shift();
    this.view?.close();
    this.view = new Review(this.host, this.go);
    const left = this.items.length;
    await this.view.open(x.game, x.ply + 1, {
      ply: x.ply,
      where: `Against ${x.against}, ${when(x.when)}${left ? ` · ${left} more` : ""}`,
      next: left ? () => this.next() : null,
      done: ok => api("practice", { key: x.key, ok }).catch(() => {}),
    });
  }
}

const BOARDS = { sage: "Sage", slate: "Slate", wood: "Wood", plain: "Grey" };
const SOUNDS = { soft: "Soft", wood: "Wood", click: "Click", off: "Off" };
const SETS = { cburnett: "Classic", merida: "Merida", celtic: "Celtic", mpchess: "Bold" };

export function settings(done) {
  const d = h("dialog.settings");
  const pick = (k, dflt, opts, draw, then) => {
    const box = h("div.choices", Object.entries(opts).map(([v, label]) => h("button", { type: "button", class: prefs.get(k, dflt) === v ? "on" : "", onclick: e => { prefs.set({ [k]: v }); box.querySelector(".on")?.classList.remove("on"); e.currentTarget.classList.add("on"); then?.(v); done(); } }, draw?.(v), label)));
    return box;
  };
  const flag = (k, dflt, label) => h("label.flag", h("input", { type: "checkbox", checked: prefs.get(k, dflt), onchange: e => { prefs.set({ [k]: e.target.checked }); done(); } }), h("span", label));
  const text = (k, label) => h("label.field", h("span", label), h("input", { type: "text", value: prefs.get(k, ""), spellcheck: false, autocomplete: "off", onchange: e => { prefs.set({ [k]: e.target.value.trim() }); synced = 0; } }));
  d.append(
    h("div.settings-head", h("h2", { tabIndex: -1, autofocus: true }, "Settings"), h("button.round", { onclick: () => d.close(), "aria-label": "Close" }, icon("close"))),
    text("chesscom", "chess.com username"), text("lichess", "Lichess username"),
    h("h3", "Board"), pick("board", "sage", BOARDS, v => h("i.swatch", { "data-board": v })),
    h("h3", "Pieces"), pick("pieces", "cburnett", SETS, v => h("img", { src: file(`pieces/${v}/wN.svg`), alt: "", width: 30, height: 30 })),
    h("h3", "Sounds"), pick("sounds", prefs.get("sound", true) ? "soft" : "off", SOUNDS, null, v => v !== "off" && (sound("move", v), setTimeout(() => sound("capture", v), 420))),
    h("h3", "How long to look"), pick("depth", depth, { quick: "Quick", normal: "Normal", deep: "Deep" }),
    h("div.flags", flag("arrows", true, "Arrow for the best move"), flag("bar", true, "Evaluation bar"), flag("auto", false, "Review new games in the background")),
    h("a.source", { href: "https://github.com/ikottgicki-rgb/kibitz", target: "_blank", rel: "noreferrer" }, "Source code"),
  );
  d.addEventListener("close", () => { d.remove(); done(true); });
  d.addEventListener("click", e => e.target === d && d.close());
  document.body.append(d);
  d.showModal();
}
