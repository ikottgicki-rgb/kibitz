// The board: pieces that slide, drag and click moves, arrows, marks on squares.
import { file } from "./backend.js";
import { Position, FILES, index, name } from "./chess.js";

const NS = "http://www.w3.org/2000/svg";
const svg = (t, a) => {
  const e = document.createElementNS(NS, t);
  for (const k in a) e.setAttribute(k, a[k]);
  return e;
};
const div = c => Object.assign(document.createElement("div"), { className: c });

export class Board {
  /** on.move(uci) is called for a legal move made by hand. */
  constructor(host, on) {
    this.on = on;
    this.el = div("board");
    this.squares = div("squares");
    this.under = svg("svg", { class: "under", viewBox: "0 0 8 8" });
    this.men = div("men");
    this.over = svg("svg", { class: "over", viewBox: "0 0 8 8" });
    this.badges = div("badges");
    this.el.append(this.squares, this.under, this.men, this.over, this.badges);
    host.append(this.el);
    this.flip = false;
    this.set = "cburnett";
    this.pos = new Position();
    this.list = new Map(); // square -> element
    this.arrows = [];
    this.drawn = [];
    this.glow = [];
    this.stamps = [];
    this.hover = null;
    this.free = true;
    this.picked = null;
    this.grid();
    this.el.addEventListener("pointerdown", e => this.down(e));
    this.el.addEventListener("contextmenu", e => e.preventDefault());
  }
  xy(sq) {
    const f = FILES.indexOf(sq[0]), r = +sq[1] - 1;
    return this.flip ? [7 - f, r] : [f, 7 - r];
  }
  sq(x, y) {
    if (x < 0 || y < 0 || x > 7 || y > 7) return null;
    return this.flip ? FILES[7 - x] + (y + 1) : FILES[x] + (8 - y);
  }
  under_pointer(e) {
    const r = this.el.getBoundingClientRect();
    return this.sq(Math.floor(((e.clientX - r.left) / r.width) * 8), Math.floor(((e.clientY - r.top) / r.height) * 8));
  }
  grid() {
    this.squares.replaceChildren();
    this.cells = {};
    for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) {
      const s = this.sq(x, y), d = div("cell " + ((x + y) % 2 ? "dark" : "light"));
      if (x === 0) d.append(Object.assign(document.createElement("i"), { className: "rank", textContent: s[1] }));
      if (y === 7) d.append(Object.assign(document.createElement("i"), { className: "file", textContent: s[0] }));
      this.cells[s] = d;
      this.squares.append(d);
    }
  }
  turn_round(f) {
    if (f === this.flip) return;
    this.flip = f;
    this.grid();
    this.men.classList.add("still");
    for (const [s, e] of this.list) this.place(e, s);
    this.men.offsetWidth;
    this.men.classList.remove("still");
    this.paint();
  }
  pieces(set) {
    if (set === this.set) return;
    this.set = set;
    for (const e of this.list.values()) this.dress(e, e.dataset.p);
  }
  dress(e, p) {
    e.dataset.p = p;
    e.style.backgroundImage = `url(${file(`pieces/${this.set}/${p[0]}${p[1].toUpperCase()}.svg`)})`;
  }
  place(e, s) {
    const [x, y] = this.xy(s);
    e.style.transform = `translate(${x * 100}%, ${y * 100}%)`;
  }
  /** Show a position. `last` is the move that led to it, `jump` skips the slide. */
  show(pos, last, jump) {
    this.drop_drag();
    this.close_promo();
    const next = new Map(), spare = [], need = [];
    for (let i = 0; i < 64; i++) {
      const s = name(i), p = pos.at[i], e = this.list.get(s);
      if (e && e.dataset.p === p) next.set(s, e);
      else {
        if (e) spare.push([s, e]);
        if (p) need.push([s, p]);
      }
    }
    if (jump) this.men.classList.add("still");
    // The moved piece first, then whatever is nearest.
    const far = (a, b) => Math.hypot(FILES.indexOf(a[0]) - FILES.indexOf(b[0]), a[1] - b[1]) - (last && a === last.slice(0, 2) && b === last.slice(2, 4) ? 99 : 0);
    for (const [s, p] of need) {
      let k = -1;
      spare.forEach((x, i) => { if (x[1].dataset.p === p && (k < 0 || far(x[0], s) < far(spare[k][0], s))) k = i; });
      // Promotion: the pawn becomes the new piece on arrival.
      if (k < 0 && last && last[4] && last.slice(2, 4) === s) k = spare.findIndex(x => x[0] === last.slice(0, 2));
      if (k >= 0) {
        const [, e] = spare.splice(k, 1)[0];
        if (e.dataset.p !== p) this.dress(e, p);
        e.classList.add("top");
        setTimeout(() => e.classList.remove("top"), 200);
        this.place(e, s);
        next.set(s, e);
      } else {
        const e = div("man");
        this.dress(e, p);
        this.place(e, s);
        this.men.append(e);
        next.set(s, e);
      }
    }
    for (const [, e] of spare) {
      if (jump) e.remove();
      else {
        e.classList.add("gone");
        setTimeout(() => e.remove(), 180);
      }
    }
    if (jump) {
      this.men.offsetWidth;
      this.men.classList.remove("still");
    }
    this.list = next;
    this.pos = pos;
    this.last = last;
    this.picked = null;
    this.drawn = [];
    this.hover = null;
    this.paint();
  }
  /** Arrows [{from,to,kind}], squares that glow, and badges [{sq, html, colour}]. */
  mark({ arrows = [], glow = [], badges = [], tint = null } = {}) {
    // Only new arrows fade in, once the piece has landed.
    const key = l => l.map(a => a.from + a.to + a.kind).join();
    this.fresh = key(arrows) !== key(this.arrows);
    this.arrows = arrows;
    this.glow = glow;
    this.stamps = badges;
    this.tint = tint;
    this.paint();
  }
  point(hover) {
    this.hover = hover;
    this.paint();
  }
  paint() {
    const to = this.picked && this.free ? this.pos.dests(this.picked) : [];
    const k = this.pos.check ? name(this.pos.king(this.pos.turn)) : null;
    const h = this.hover?.sq ? [this.hover.sq] : [];
    for (const s in this.cells) {
      const c = this.cells[s].classList;
      const last = this.last && (this.last.slice(0, 2) === s || this.last.slice(2, 4) === s);
      c.toggle("last", !!last);
      c.toggle("picked", this.picked === s);
      c.toggle("check", k === s);
      c.toggle("glow", this.glow.includes(s) || h.includes(s));
      c.toggle("dest", to.includes(s));
      c.toggle("take", to.includes(s) && !!this.pos.at[index(s)]);
      this.cells[s].style.setProperty("--tint", last && this.tint ? this.tint : "");
    }
    this.over.replaceChildren();
    this.over.classList.toggle("fresh", !!this.fresh);
    this.fresh = false;
    // A hovered move replaces the arrows, so there is one thing to look at.
    const list = this.hover?.arrow ? [this.hover.arrow] : this.arrows;
    for (const a of [...list, ...this.drawn]) {
      if (a.from === a.to) this.ring(a.from);
      else this.arrow(a.from, a.to, a.kind);
    }
    this.badges.replaceChildren();
    for (const m of this.stamps) {
      if (m.arrow && this.hover?.arrow) continue;
      const [x, y] = this.xy(m.sq), b = div("badge");
      b.style.cssText = `left:${(x + 1) * 12.5}%;top:${y * 12.5}%;--c:${m.colour}`;
      if (x === 7) b.classList.add("edge");
      if (y === 0) b.classList.add("roof");
      b.innerHTML = m.html;
      this.badges.append(b);
    }
  }
  ring(s) {
    const [x, y] = this.xy(s);
    this.over.append(svg("circle", { cx: x + 0.5, cy: y + 0.5, r: 0.44, class: "ring" }));
  }
  arrow(from, to, kind = "hint") {
    const [ax, ay] = this.xy(from).map(v => v + 0.5), [bx, by] = this.xy(to).map(v => v + 0.5);
    const dx = bx - ax, dy = by - ay, knight = Math.abs(dx * dy) === 2;
    const corner = knight ? (Math.abs(dx) > Math.abs(dy) ? [bx, ay] : [ax, by]) : null;
    const [px, py] = corner || [ax, ay];
    const l = Math.hypot(bx - px, by - py), ux = (bx - px) / l, uy = (by - py) / l;
    const l0 = Math.hypot((corner || [bx])[0] - ax, (corner || [0, by])[1] - ay);
    const sx = ax + (((corner || [bx, by])[0] - ax) / l0) * 0.32, sy = ay + (((corner || [bx, by])[1] - ay) / l0) * 0.32;
    const w = 0.078, hw = 0.21, hl = 0.35, ex = bx - ux * hl, ey = by - uy * hl;
    const pts = corner ? [[sx, sy], corner, [ex, ey]] : [[sx, sy], [ex, ey]];
    const g = svg("g", { class: "arrow " + kind });
    g.append(svg("polyline", { points: pts.map(p => p.join()).join(" "), "stroke-width": w * 2 }));
    g.append(svg("polygon", { points: [[bx - ux * 0.02, by - uy * 0.02], [ex - uy * hw, ey + ux * hw], [ex + uy * hw, ey - ux * hw]].map(p => p.join()).join(" ") }));
    this.over.append(g);
  }

  down(e) {
    const s = this.under_pointer(e);
    if (!s || e.target.closest(".promo")) return;
    if (e.button === 2) return this.draw(e, s);
    if (e.button) return;
    if (this.drawn.length) {
      this.drawn = [];
      this.paint();
    }
    if (!this.free) return;
    const was = this.picked;
    if (was && was !== s && this.pos.dests(was).includes(s)) return this.make(was, s, false);
    const p = this.pos.at[index(s)];
    if (!p || p[0] !== this.pos.turn) {
      this.picked = null;
      return this.paint();
    }
    this.picked = s;
    this.paint();
    const man = this.list.get(s), r = this.el.getBoundingClientRect(), size = r.width / 8;
    let moved = false;
    e.preventDefault();
    const go = v => {
      if (!moved && Math.hypot(v.clientX - e.clientX, v.clientY - e.clientY) < 4) return;
      moved = true;
      man.classList.add("held");
      man.style.transform = `translate(${v.clientX - r.left - size / 2}px, ${v.clientY - r.top - size / 2}px)`;
      const o = this.under_pointer(v);
      if (o !== this.aim) {
        this.cells[this.aim]?.classList.remove("aim");
        this.aim = o;
        this.cells[o]?.classList.add("aim");
      }
    };
    const stop = v => {
      this.drop_drag();
      const t = v && this.under_pointer(v);
      if (moved && t && t !== s && this.pos.dests(s).includes(t)) return this.make(s, t, true);
      this.place(man, s);
      if (moved || was === s) {
        this.picked = null;
        this.paint();
      }
    };
    this.drop_drag = () => {
      removeEventListener("pointermove", go);
      removeEventListener("pointerup", stop);
      removeEventListener("pointercancel", cancel);
      man.classList.remove("held");
      this.cells[this.aim]?.classList.remove("aim");
      this.aim = null;
      this.drop_drag = () => {};
    };
    const cancel = () => stop(null);
    addEventListener("pointermove", go);
    addEventListener("pointerup", stop);
    addEventListener("pointercancel", cancel);
  }
  drop_drag() {}
  async make(from, to, dragged) {
    let uci = from + to;
    const man = this.list.get(from);
    if (dragged) {
      man.classList.add("still");
      this.place(man, to);
      man.offsetWidth;
      man.classList.remove("still");
    }
    this.picked = null;
    if (this.pos.promotes(from, to)) {
      const p = await this.choose(to);
      if (!p) {
        this.place(man, from);
        return this.paint();
      }
      uci += p;
    }
    this.paint();
    this.on.move(uci);
  }
  choose(to) {
    return new Promise(done => {
      const [x, y] = this.xy(to), box = div("promo"), c = this.pos.turn;
      box.style.left = x * 12.5 + "%";
      box.classList.toggle("up", y === 7);
      for (const k of "qnrb") {
        const b = document.createElement("button");
        b.style.backgroundImage = `url(${file(`pieces/${this.set}/${c}${k.toUpperCase()}.svg`)})`;
        b.setAttribute("aria-label", { q: "Queen", n: "Knight", r: "Rook", b: "Bishop" }[k]);
        b.onclick = () => this.close_promo(k);
        box.append(b);
      }
      const veil = div("veil");
      veil.onpointerdown = e => { e.stopPropagation(); this.close_promo(null); };
      this.el.append(veil, box);
      this.close_promo = v => {
        veil.remove();
        box.remove();
        this.close_promo = () => {};
        done(v ?? null);
      };
    });
  }
  close_promo() {}
  draw(e, from) {
    const end = v => {
      const to = this.under_pointer(v);
      if (!to) return;
      const k = this.drawn.findIndex(a => a.from === from && a.to === to);
      if (k >= 0) this.drawn.splice(k, 1);
      else this.drawn.push({ from, to, kind: "mine" });
      this.paint();
    };
    addEventListener("pointerup", end, { once: true });
  }
}
