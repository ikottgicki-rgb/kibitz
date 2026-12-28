// Just enough chess for the page: read a position, make moves, list legal ones, write them down.
// The server has the last word; this is here so the board can answer at once.

export const FILES = "abcdefgh";
const N = [[1, 2], [2, 1], [2, -1], [1, -2], [-1, -2], [-2, -1], [-2, 1], [-1, 2]];
const D = [[1, 1], [1, -1], [-1, -1], [-1, 1]];
const O = [[1, 0], [-1, 0], [0, 1], [0, -1]];
const RAYS = { b: D, r: O, q: [...D, ...O] };

export const name = i => FILES[i & 7] + ((i >> 3) + 1);
export const index = s => FILES.indexOf(s[0]) + (s.charCodeAt(1) - 49) * 8;
const step = (i, [dx, dy]) => {
  const x = (i & 7) + dx, y = (i >> 3) + dy;
  return x < 0 || x > 7 || y < 0 || y > 7 ? -1 : y * 8 + x;
};

export class Position {
  constructor(fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1") {
    const [b, t, c, e, h, n] = fen.split(/\s+/);
    this.at = Array(64).fill("");
    b.split("/").forEach((row, r) => {
      let f = 0;
      for (const ch of row) {
        if (ch >= "1" && ch <= "8") f += +ch;
        else this.at[(7 - r) * 8 + f++] = (ch < "a" ? "w" : "b") + ch.toLowerCase();
      }
    });
    this.turn = t || "w";
    this.rights = c && c !== "-" ? c : "";
    this.ep = e && e !== "-" ? index(e) : -1;
    this.half = +h || 0;
    this.no = +n || 1;
  }
  copy() {
    const p = Object.create(Position.prototype);
    Object.assign(p, this);
    p.at = this.at.slice();
    return p;
  }
  king(c) {
    return this.at.indexOf(c + "k");
  }
  hit(i, by) {
    const up = by === "w" ? -1 : 1;
    for (const dx of [-1, 1]) {
      const s = step(i, [dx, up]);
      if (s >= 0 && this.at[s] === by + "p") return true;
    }
    if (N.some(d => { const s = step(i, d); return s >= 0 && this.at[s] === by + "n"; })) return true;
    for (const d of RAYS.q) {
      let s = step(i, d), first = true;
      while (s >= 0) {
        const p = this.at[s];
        if (p) {
          if (p[0] === by && (RAYS[p[1]]?.includes(d) || (first && p[1] === "k"))) return true;
          break;
        }
        s = step(s, d);
        first = false;
      }
    }
    return false;
  }
  get check() {
    const k = this.king(this.turn);
    return k >= 0 && this.hit(k, this.turn === "w" ? "b" : "w");
  }
  *rough(i) {
    const p = this.at[i];
    if (!p || p[0] !== this.turn) return;
    const me = this.turn, k = p[1];
    if (k === "p") {
      const up = me === "w" ? 1 : -1, y = i >> 3;
      const one = step(i, [0, up]);
      if (one >= 0 && !this.at[one]) {
        yield one;
        const two = step(one, [0, up]);
        if (y === (me === "w" ? 1 : 6) && !this.at[two]) yield two;
      }
      for (const dx of [-1, 1]) {
        const s = step(i, [dx, up]);
        if (s >= 0 && ((this.at[s] && this.at[s][0] !== me) || s === this.ep)) yield s;
      }
    } else if (k === "n" || k === "k") {
      for (const d of k === "n" ? N : RAYS.q) {
        const s = step(i, d);
        if (s >= 0 && this.at[s][0] !== me) yield s;
      }
      if (k === "k") {
        const them = me === "w" ? "b" : "w", home = me === "w" ? 4 : 60;
        if (i === home && !this.hit(i, them)) {
          const has = c => this.rights.includes(me === "w" ? c : c.toLowerCase());
          if (has("K") && !this.at[i + 1] && !this.at[i + 2] && !this.hit(i + 1, them)) yield i + 2;
          if (has("Q") && !this.at[i - 1] && !this.at[i - 2] && !this.at[i - 3] && !this.hit(i - 1, them)) yield i - 2;
        }
      }
    } else {
      for (const d of RAYS[k]) {
        let s = step(i, d);
        while (s >= 0) {
          if (this.at[s][0] === me) break;
          yield s;
          if (this.at[s]) break;
          s = step(s, d);
        }
      }
    }
  }
  /** Squares a piece can legally go to. */
  dests(sq) {
    const i = index(sq), me = this.turn, them = me === "w" ? "b" : "w", out = [];
    for (const s of this.rough(i)) {
      const q = this.move(name(i) + name(s) + (this.promotes(name(i), name(s)) ? "q" : ""));
      if (!q.hit(q.king(me), them)) out.push(name(s));
    }
    return out;
  }
  promotes(from, to) {
    return this.at[index(from)][1] === "p" && (to[1] === "8" || to[1] === "1");
  }
  legal(uci) {
    return this.dests(uci.slice(0, 2)).includes(uci.slice(2, 4)) && this.promotes(uci.slice(0, 2), uci.slice(2, 4)) === uci.length > 4;
  }
  moves() {
    const out = [];
    for (let i = 0; i < 64; i++) {
      if (this.at[i][0] !== this.turn) continue;
      const f = name(i);
      for (const t of this.dests(f)) out.push(...(this.promotes(f, t) ? ["q", "r", "b", "n"].map(x => f + t + x) : [f + t]));
    }
    return out;
  }
  /** The position after a move; does not check that it is legal. */
  move(uci) {
    const p = this.copy();
    const a = index(uci), b = index(uci.slice(2)), pc = p.at[a], me = this.turn;
    const took = p.at[b] || (pc[1] === "p" && b === this.ep);
    p.at[a] = "";
    p.at[b] = uci[4] ? me + uci[4] : pc;
    p.ep = -1;
    if (pc[1] === "p") {
      if (b === this.ep) p.at[b + (me === "w" ? -8 : 8)] = "";
      if (Math.abs(a - b) === 16) p.ep = (a + b) / 2;
    }
    if (pc[1] === "k" && Math.abs(a - b) === 2) {
      const [r, t] = b > a ? [a + 3, a + 1] : [a - 4, a - 1];
      p.at[t] = p.at[r];
      p.at[r] = "";
    }
    const gone = { 0: "Q", 7: "K", 4: "KQ", 56: "q", 63: "k", 60: "kq" };
    for (const s of [a, b]) for (const c of gone[s] || "") p.rights = p.rights.replace(c, "");
    p.turn = me === "w" ? "b" : "w";
    p.half = took || pc[1] === "p" ? 0 : this.half + 1;
    if (me === "b") p.no++;
    return p;
  }
  san(uci) {
    const a = uci.slice(0, 2), b = uci.slice(2, 4), pc = this.at[index(a)], k = pc[1];
    const took = this.at[index(b)] || (k === "p" && index(b) === this.ep);
    let s;
    if (k === "k" && Math.abs(index(a) - index(b)) === 2) s = b[0] === "g" ? "O-O" : "O-O-O";
    else if (k === "p") s = (took ? a[0] + "x" : "") + b + (uci[4] ? "=" + uci[4].toUpperCase() : "");
    else {
      const rivals = [];
      for (let i = 0; i < 64; i++) if (this.at[i] === pc && name(i) !== a && this.dests(name(i)).includes(b)) rivals.push(name(i));
      let who = "";
      if (rivals.length) who = rivals.every(r => r[0] !== a[0]) ? a[0] : rivals.every(r => r[1] !== a[1]) ? a[1] : a;
      s = k.toUpperCase() + who + (took ? "x" : "") + b;
    }
    const q = this.move(uci);
    if (q.check) s += q.moves().length ? "+" : "#";
    return s;
  }
  get fen() {
    let s = "";
    for (let r = 7; r >= 0; r--) {
      let e = 0;
      for (let f = 0; f < 8; f++) {
        const p = this.at[r * 8 + f];
        if (!p) { e++; continue; }
        if (e) s += e;
        e = 0;
        s += p[0] === "w" ? p[1].toUpperCase() : p[1];
      }
      if (e) s += e;
      if (r) s += "/";
    }
    return `${s} ${this.turn} ${this.rights || "-"} ${this.ep < 0 ? "-" : name(this.ep)} ${this.half} ${this.no}`;
  }
}
