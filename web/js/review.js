// One game: board, explanation, moves. Also trying things out, and finding the better move.
import { Board } from "./board.js";
import { Position } from "./chess.js";
import { file, follow, depth as dflt } from "./backend.js";
import { h, api, cap, plural, icon, icons, CLASS, badge, rich, evaluation, tempo, when, clock, spent, area, prefs, sound } from "./ui.js";

const arrow = (uci, kind = "hint") => ({ from: uci.slice(0, 2), to: uci.slice(2, 4), kind });
const number = ply => `${(ply >> 1) + 1}${ply % 2 ? "…" : "."}`;
const FOUND = ["brilliant", "great", "tricky", "best"];
const ORDER = ["brilliant", "great", "tricky", "best", "excellent", "good", "book", "forced", "inaccuracy", "mistake", "miss", "blunder"];
const BAD = ["inaccuracy", "mistake", "miss", "blunder"];
const VALUE = { q: 9, r: 5, b: 3, n: 3, p: 1 };

export class Review {
  constructor(host, go) {
    this.host = host;
    this.go = go;
    this.seen = new Map();
    this.root = h("div.review");
    this.bar = h("div.bar", h("div.fill"), h("span"));
    this.upper = h("div.player");
    this.lower = h("div.player");
    this.cloth = h("div.cloth");
    this.graph = h("div.graph");
    this.card = h("section.card");
    this.moves = h("div.moves");
    this.tools = h("div.tools");
    this.root.append(
      h("div.stage", this.upper, h("div.table", this.bar, this.cloth), this.lower),
      h("aside.side", this.graph, this.card, this.moves, this.tools),
    );
    host.replaceChildren(this.root);
    this.board = new Board(this.cloth, { move: u => this.played(u) });
    this.look();
    this.key = e => this.keys(e);
    addEventListener("keydown", this.key);
    this.graph.addEventListener("pointerdown", e => this.scrub(e));
  }
  look() {
    this.board.pieces(prefs.get("pieces", "cburnett"));
    this.root.dataset.board = prefs.get("board", "sage");
    this.root.classList.toggle("nobar", !prefs.get("bar", true));
  }
  close() {
    this.hush();
    this.feed?.();
    this.dead = true;
    removeEventListener("keydown", this.key);
  }

  // ---- loading

  async open(id, at, quiz) {
    const d = await api("game/" + id);
    if (this.dead) return;
    this.id = id;
    this.take(d);
    this.quiz = quiz || null;
    this.board.turn_round(this.g.you === "b");
    this.at = Math.min(at || 0, this.n);
    if (quiz) this.retry(quiz.ply, true);
    else this.render(true);
    if (!d.review) this.start();
  }
  take(d) {
    this.d = d;
    this.g = d.game;
    this.n = d.moves.length;
    this.pos = [new Position(d.start), ...d.moves.map(m => new Position(m.fen))];
    this.notes = d.review?.notes || [];
    this.lines = d.review?.lines || [];
    this.sum = d.review?.summary || null;
    this.root.classList.toggle("bare", false);
  }
  /** A position without a game. */
  free(fen) {
    this.id = null;
    this.g = { you: "", white: "White", black: "Black", result: "", opening: "" };
    this.d = { start: fen, moves: [], clocks: [], spent: [], elo: 1500 };
    this.n = 0;
    this.pos = [new Position(fen)];
    this.notes = [];
    this.lines = [];
    this.at = 0;
    this.root.classList.add("bare");
    this.board.turn_round(this.pos[0].turn === "b");
    this.try = { start: fen, moves: [], base: 0, at: 0, back: null };
    this.render(true);
    this.ask();
  }
  async start(depth) {
    try {
      await api(`game/${this.id}/review`, { depth: depth || prefs.get("depth", dflt) });
    } catch (e) {
      this.trouble = e.message;
      return this.render();
    }
    this.job = { done: 0, total: this.n + 1 };
    this.listen();
    this.render();
  }
  listen() {
    this.feed?.();
    const off = (this.feed = follow(this.id, async m => {
      if (m.t === "progress") {
        this.job = { done: m.done, total: m.total };
        if (m.notes) {
          this.notes.splice(m.from, m.notes.length, ...m.notes);
          this.lines.splice(m.lines_from, m.lines.length, ...m.lines);
          this.draw_graph();
          this.draw_moves();
          if (!this.show && !this.quest && this.at <= this.notes.length && !this.settled) this.draw_card();
          if (this.notes.length > this.at) this.settled = this.at > 0;
        }
        this.draw_progress();
      } else {
        off();
        this.job = null;
        if (m.t === "error") this.trouble = cap(m.error) + ".";
        else if (m.t === "done") {
          this.notes = m.review.notes;
          this.lines = m.review.lines;
          this.sum = m.review.summary;
        } else if (m.t === "reload") {
          const d = await api("game/" + this.id);
          if (this.dead) return;
          this.take(d);
        }
        if (this.show || this.quest || this.try) {
          this.draw_graph();
          this.draw_moves();
        } else this.render();
      }
    }));
  }

  // ---- where we are

  /** The line being looked at, as moves from a start. */
  get here() {
    if (this.try) return { start: this.try.start, moves: this.try.moves.slice(0, this.try.at) };
    return { start: this.d.start, moves: this.d.moves.slice(0, this.at).map(m => m.uci) };
  }
  position() {
    if (this.show) return this.show.pos[this.show.at];
    if (this.quest) return this.quest.pos || this.pos[this.quest.ply];
    if (this.try) return this.try.moves.slice(0, this.try.at).reduce((p, m) => p.move(m), new Position(this.try.start));
    return this.pos[this.at];
  }
  last_move() {
    if (this.show) return this.show.at ? this.show.steps[this.show.at - 1].uci : this.show.last;
    if (this.quest) return this.quest.uci || (this.quest.ply ? this.d.moves[this.quest.ply - 1].uci : null);
    const m = this.here.moves;
    return m.at(-1) || null;
  }
  note() {
    if (this.try) return this.seen.get(this.sign(this.here))?.note || null;
    return this.at ? this.notes[this.at - 1] || null : null;
  }
  engine() {
    if (this.try) return this.seen.get(this.sign(this.here))?.lines || null;
    return this.lines[this.at] || null;
  }
  /** The best move in the position on the board, when it may be shown. */
  best() {
    if (this.show || this.quest || this.try?.them || (!this.at && !this.try)) return null;
    const l = this.engine()?.lines?.[0];
    return l?.uci?.length ? { uci: l.uci[0], san: l.san[0] } : null;
  }
  sign(l) {
    return l.start + "|" + l.moves.join(" ");
  }
  async ask(line = this.here) {
    const k = this.sign(line);
    if (!this.seen.has(k)) {
      const r = await api("explore", { start: line.start, moves: line.moves, you: this.g.you, elo: this.d.elo }).catch(e => ({ error: e.message }));
      if (r.error) return r;
      this.seen.set(k, r);
    }
    const v = this.seen.get(k);
    if (this.try && this.sign(this.here) === k && !this.show && !this.dead) {
      this.draw_card();
      this.draw_bar();
      this.draw_board();
    }
    return v;
  }

  // ---- moving about

  to(ply, slow) {
    this.hush();
    this.show = this.quest = this.try = null;
    const was = this.at;
    this.at = Math.max(0, Math.min(this.n, ply));
    this.settled = this.notes.length >= this.at;
    if (slow && this.at > 0) {
      // Show the position first, then the move, so it is clear what happened.
      const end = this.at;
      this.at = end - 1;
      this.board.show(this.position(), this.last_move());
      this.board.mark();
      this.at = end;
      clearTimeout(this.wait);
      this.wait = setTimeout(() => !this.dead && this.at === end && !this.show && !this.quest && !this.try && this.render(false, true), Math.abs(was - end) > 1 ? 480 : 60);
      this.draw_card();
      this.draw_moves();
      this.draw_graph();
      this.draw_tools();
    } else this.render(Math.abs(was - this.at) > 1, this.at === was + 1);
    if (this.id) history.replaceState(null, "", `#/game/${this.id}${this.at ? "/" + this.at : ""}`);
  }
  by(d) {
    if (this.show) return this.step(this.show.at + d);
    if (this.quest) return;
    if (this.try) {
      const t = this.try, k = t.at + d;
      if (k < t.base || (k === t.base && t.back != null)) return t.back != null ? this.to(t.back) : null;
      if (k > t.moves.length) return;
      t.at = k;
      this.render(false, d > 0);
      return this.ask();
    }
    this.to(this.at + d);
  }
  keys(e) {
    if (e.target.matches("input, textarea, select") || e.ctrlKey || e.metaKey || e.altKey || document.querySelector("dialog[open]")) return;
    const k = e.key;
    const f = {
      ArrowLeft: () => this.by(-1),
      ArrowRight: () => this.by(1),
      ArrowUp: () => this.show ? this.step(0) : this.to(0),
      ArrowDown: () => this.show ? this.step(99) : this.to(this.n),
      Escape: () => this.show ? this.leave() : this.quest || this.try ? this.out() : null,
      " ": () => this.show ? this.pause() : this.card.querySelector(".shows button")?.click(),
      f: () => this.flip(),
      n: () => this.next_moment(),
    }[k];
    if (!f) return;
    e.preventDefault();
    f();
  }
  flip() {
    this.board.turn_round(!this.board.flip);
    this.render();
  }
  scrub(e) {
    if (!this.n) return;
    const go = v => {
      const r = this.graph.getBoundingClientRect();
      const p = Math.round(((v.clientX - r.left) / r.width) * this.n);
      if (p !== this.at || this.show || this.quest || this.try) this.to(p);
    };
    go(e);
    const end = () => { removeEventListener("pointermove", go); removeEventListener("pointerup", end); };
    addEventListener("pointermove", go);
    addEventListener("pointerup", end);
  }
  moments() {
    return this.sum?.moments || [];
  }
  next_moment() {
    const m = this.moments().find(p => p + 1 > this.at);
    if (m == null) return this.to(0);
    this.to(m + 1, true);
  }

  // ---- a move made by hand

  played(uci) {
    const p = this.position();
    sound(this.noise(p, uci));
    if (this.quest) return this.guess(uci);
    let t;
    if (this.show) {
      const s = this.show;
      t = { start: s.fen, moves: s.steps.slice(0, s.at).map(x => x.uci), base: s.at, back: this.try ? this.try.back : this.at };
      this.hush();
      this.show = null;
    } else if (this.try) {
      t = this.try;
      t.moves = t.moves.slice(0, t.at);
    } else {
      // The move from the game is just a step forward.
      if (this.at < this.n && this.d.moves[this.at].uci === uci) return this.to(this.at + 1);
      t = { start: this.d.start, moves: this.d.moves.slice(0, this.at).map(m => m.uci), base: this.at, back: this.at };
    }
    t.moves.push(uci);
    t.at = t.moves.length;
    this.try = t;
    this.render();
    this.ask();
    if (t.them) this.answer(t);
  }
  /** Play the position out against someone as strong as the players in this game. */
  play_on() {
    const l = this.here, p = this.position();
    this.try = { start: l.start, moves: l.moves, base: this.try ? this.try.base : l.moves.length, at: l.moves.length, back: this.try ? this.try.back : this.at, them: p.turn === "w" ? "b" : "w" };
    if (this.g.you && p.turn !== this.g.you) {
      this.try.them = p.turn;
      this.answer(this.try);
    }
    this.render();
  }
  async answer(t) {
    const line = { start: t.start, moves: t.moves.slice(), elo: this.d.elo }, n = t.moves.length;
    if (!this.position().moves().length) return;
    const [r] = await Promise.all([api("reply", line).catch(() => null), new Promise(f => setTimeout(f, 700))]);
    if (!r || this.dead || this.try !== t || t.moves.length !== n || t.at !== n) return;
    t.moves.push(r.uci);
    t.at = t.moves.length;
    this.render(false, true);
    this.ask();
  }
  /** What a move sounds like. */
  noise(p, uci) {
    if (!p.legal(uci)) return "move";
    const san = p.san(uci), q = p.move(uci);
    return !q.moves().length ? "end" : q.check ? "check" : san.includes("x") ? "capture" : san[0] === "O" ? "castle" : "move";
  }
  /** Pressing a move in the text plays it, from this position or the one before. */
  press(uci) {
    const p = this.position();
    if (p.at["abcdefgh".indexOf(uci[0]) + (uci[1] - 1) * 8]?.[0] === p.turn && p.legal(uci)) return this.played(uci);
    if (this.try && this.try.at > this.try.base) this.try.at--;
    else if (!this.try && this.at > 0) this.at--;
    else return;
    const q = this.position();
    if (q.legal(uci)) {
      this.board.show(q, this.last_move());
      setTimeout(() => this.played(uci), 260);
    } else this.render();
  }
  out() {
    const back = this.quest ? this.quest.ply + 1 : this.try?.back;
    if (back == null) return;
    this.to(back);
  }

  // ---- playing a line through

  play(show) {
    this.hush();
    let p = new Position(show.fen);
    const pos = [p];
    for (const s of show.steps) pos.push((p = p.move(s.uci)));
    const before = this.position().fen.split(" ")[0] === pos[0].fen.split(" ")[0] ? this.last_move() : null;
    this.show = { ...show, pos, at: 0, last: before, on: true };
    this.render();
    this.timer = setTimeout(() => this.tick(), 550);
  }
  tick() {
    const s = this.show;
    if (!s?.on) return;
    if (s.at >= s.steps.length) {
      s.on = false;
      return this.draw_card();
    }
    this.step(s.at + 1, true);
    const say = s.steps[s.at - 1].say;
    this.timer = setTimeout(() => this.tick(), s.at >= s.steps.length ? 10 : Math.min(3400, 950 + say.replace(/[«|{}»]/g, "").length * 27));
  }
  step(k, auto) {
    const s = this.show;
    if (!auto) {
      this.hush();
      s.on = false;
    }
    const was = s.at;
    s.at = Math.max(0, Math.min(s.steps.length, k));
    this.render(Math.abs(was - s.at) > 1, s.at === was + 1);
  }
  pause() {
    const s = this.show;
    this.hush();
    if (s.on) {
      s.on = false;
      return this.draw_card();
    }
    if (s.at >= s.steps.length) return this.play(s);
    s.on = true;
    this.tick();
    this.draw_card();
  }
  leave() {
    this.hush();
    this.show = null;
    this.render(true);
  }
  hush() {
    clearTimeout(this.timer);
    clearTimeout(this.wait);
  }

  // ---- finding the better move

  retry(ply, jump) {
    this.hush();
    this.show = this.try = null;
    this.quest = { ply, state: "try", tries: 0 };
    this.at = ply + 1;
    this.render(jump);
  }
  async guess(uci) {
    const q = this.quest;
    q.pos = this.pos[q.ply].move(uci);
    q.uci = uci;
    q.state = "wait";
    this.render();
    const line = { start: this.d.start, moves: [...this.d.moves.slice(0, q.ply).map(m => m.uci), uci] };
    const r = await this.ask(line);
    if (this.quest !== q || q.uci !== uci) return;
    if (r.error) {
      q.state = "error";
      q.error = r.error;
      return this.draw_card();
    }
    const n = (q.note = r.note);
    q.state = FOUND.includes(n.class) || n.loss < 2 || (n.class === "book" && n.loss < 3) ? "right" : n.loss < 6 ? "near" : "wrong";
    if (q.state === "wrong") q.tries++;
    if (this.quiz && !this.quiz.told && q.state !== "near") {
      this.quiz.told = true;
      this.quiz.done(q.state === "right" && !q.helped);
    }
    this.render();
  }
  again() {
    Object.assign(this.quest, { state: "try", pos: null, uci: null, note: null });
    this.render();
  }
  reveal() {
    const q = this.quest, n = this.notes[q.ply];
    if (this.quiz && !this.quiz.told) {
      this.quiz.told = true;
      this.quiz.done(false);
    }
    q.helped = true;
    q.pos = null;
    q.uci = null;
    q.state = "shown";
    this.board.show(this.pos[q.ply], q.ply ? this.d.moves[q.ply - 1].uci : null);
    this.timer = setTimeout(() => {
      if (this.quest !== q) return;
      q.uci = n.best_uci;
      q.pos = this.pos[q.ply].move(n.best_uci);
      sound(this.noise(this.pos[q.ply], n.best_uci));
      this.render();
    }, 350);
  }

  // ---- drawing

  render(jump, noisy) {
    this.draw_board(jump);
    if (noisy) {
      const m = this.last_move();
      if (m && this.came) sound(this.noise(this.came, m));
    }
    this.draw_players();
    this.draw_bar();
    this.draw_graph();
    this.draw_card();
    this.draw_moves();
    this.draw_tools();
  }
  draw_board(jump) {
    const p = this.position(), m = this.last_move(), b = this.board;
    if (b.pos.fen !== p.fen || b.last !== m || !b.list.size) {
      this.came = b.pos;
      b.show(p, m, jump);
    }
    b.free = this.quest ? this.quest.state === "try" : !(this.try?.them && this.try.at === this.try.moves.length && p.turn === this.try.them);
    const o = {};
    if (this.show) {
      const s = this.show, st = s.at && s.steps[s.at - 1], next = s.steps[s.at];
      if (st) o.glow = st.hot;
      if (next) o.arrows = [arrow(next.uci, "line")];
    } else if (this.quest) {
      const q = this.quest;
      if (q.state === "try") {
        o.glow = q.hint ? [this.notes[q.ply]?.best_uci?.slice(0, 2)] : [];
      } else if (q.note && q.uci) {
        this.stamp(o, q.note);
        // Why the guess fails, without giving the answer away.
        if (q.state === "wrong") o.arrows = q.note.arrows.filter(x => x.kind === "bad").map(x => ({ ...x, kind: "next" }));
      }
    } else {
      const n = this.note(), next = this.best(), on = prefs.get("arrows", true);
      o.arrows = [];
      if (n) {
        this.stamp(o, n);
        o.glow = n.hot;
        // What should have been played, with the star that a best move gets.
        if (on && BAD.includes(n.class) && n.best_uci && !this.try?.them) {
          o.arrows.push(arrow(n.best_uci, "good"));
          const sq = n.best_uci.slice(2, 4);
          if (sq !== n.uci.slice(2, 4)) o.badges.push({ sq, html: CLASS.best.html, colour: CLASS.best.colour, arrow: true });
        }
      }
      if (on && next) o.arrows.push(arrow(next.uci, "next"));
    }
    b.mark(o);
  }
  stamp(o, n) {
    const c = CLASS[n.class];
    o.badges = [{ sq: n.uci.slice(2, 4), html: c.html, colour: c.colour }];
    if (c.loud) o.tint = c.colour;
  }
  draw_players() {
    const g = this.g, top = this.board.flip ? "white" : "black", p = this.position();
    const have = { w: {}, b: {} };
    for (const x of p.at) if (x) have[x[0]][x[1]] = (have[x[0]][x[1]] || 0) + 1;
    let ahead = 0;
    for (const k in VALUE) ahead += VALUE[k] * ((have.w[k] || 0) - (have.b[k] || 0));
    for (const [el, c] of [[this.upper, top], [this.lower, top === "white" ? "black" : "white"]]) {
      const w = c === "white", me = w ? "w" : "b", them = w ? "b" : "w";
      const extra = [];
      for (const k in VALUE) for (let i = (have[me][k] || 0) - (have[them][k] || 0); i > 0; i--) extra.push(h("i.man", { style: { "background-image": `url(${file(`pieces/${this.board.set}/w${k.toUpperCase()}.svg`)})` } }));
      const lead = w ? ahead : -ahead;
      let time = null;
      for (let i = this.at - 1; i >= 0; i--) if ((i % 2 === 0) === w && this.d.clocks[i] != null) { time = this.d.clocks[i]; break; }
      const won = g.result === (w ? "1-0" : "0-1");
      el.replaceChildren(
        h("span.side-dot." + c),
        h("span.name", g[c]),
        g[c + "_elo"] ? h("span.elo", g[c + "_elo"]) : "",
        won && this.at === this.n && !this.show && !this.try && !this.quest ? h("span.won", "Won") : "",
        h("span.extra", extra, lead > 0 ? h("b", "+" + lead) : ""),
        time != null ? h("span.clock", clock(time)) : "",
      );
    }
  }
  score() {
    if (this.show) return this.show.score;
    if (this.quest) {
      const q = this.quest, before = q.ply ? this.notes[q.ply - 1] : null;
      const n = q.note && q.uci ? q.note : before;
      return n ? { cp: n.cp, mate: n.mate, win: n.win } : null;
    }
    const n = this.note();
    if (n) return { cp: n.cp, mate: n.mate, win: n.win };
    const l = this.engine()?.lines?.[0];
    if (!l) return null;
    return { cp: l.cp, mate: l.mate, win: l.mate != null ? (l.mate > 0 ? 100 : 0) : 100 / (1 + Math.exp(-0.00368208 * l.cp)) };
  }
  draw_bar() {
    const s = this.score() || (this.job ? null : this.shown);
    this.bar.classList.toggle("wait", !s);
    if (!s) return;
    this.shown = s;
    let win = s.win;
    const p = this.position();
    if (s.mate != null) win = s.mate > 0 || (s.mate === 0 && p.turn === "b") ? 100 : 0;
    this.bar.classList.toggle("flip", this.board.flip);
    this.bar.style.setProperty("--win", Math.max(3, Math.min(97, win)) + "%");
    const t = this.bar.lastChild, white = win >= 50;
    t.textContent = evaluation(s.cp, s.mate).replace(/^[+−]/, "");
    t.className = white === this.board.flip ? "high" : "low";
    t.classList.add(white ? "on-white" : "on-black");
  }
  draw_graph() {
    if (!this.n) return this.graph.replaceChildren();
    const n = this.n, pts = [this.notes.length ? 53 : null, ...this.notes.map(x => x.win)];
    const dots = this.notes.filter(x => CLASS[x.class].loud && (x.class !== "inaccuracy")).map(x => h("i", { style: { left: ((x.ply + 1) / n) * 100 + "%", top: 100 - x.win + "%", "--c": CLASS[x.class].colour } }));
    const at = this.quest ? this.quest.ply : this.at;
    const frag = h("div.plot", { html: `<svg viewBox="0 0 ${n} 100" preserveAspectRatio="none"><path d="${area(pts, n)}"/><line x1="0" x2="${n}" y1="50" y2="50"/></svg>` }, h("div.dots", dots), h("div.now", { style: { left: (at / n) * 100 + "%" } }));
    this.progress = h("div.progress", h("div"));
    this.graph.replaceChildren(frag, this.progress);
    this.draw_progress();
  }
  draw_progress() {
    if (!this.progress) return;
    const j = this.job;
    this.progress.classList.toggle("on", !!j);
    if (j) this.progress.firstChild.style.width = (100 * j.done) / Math.max(1, j.total) + "%";
  }
  draw_moves() {
    const box = this.moves;
    const home = !this.at && !this.try && !this.show && !this.quest;
    this.root.classList.toggle("home", home && !!this.sum);
    if (!this.n) return box.replaceChildren();
    const sig = `${this.notes.length}|${this.sum ? 1 : 0}|${this.id}`;
    if (this.move_sig !== sig) {
      this.move_sig = sig;
      const first = this.pos[0].turn === "b" ? 1 : 0, no = this.pos[0].no;
      const rows = [];
      for (let i = -first; i < this.n; i += 2) {
        const cell = k => {
          if (k < 0 || k >= this.n) return h("span");
          const m = this.d.moves[k], x = this.notes[k], loud = x && CLASS[x.class].loud;
          return h("button.move", { "data-ply": k + 1, onclick: () => this.to(k + 1), class: loud ? "loud" : "" , style: loud ? { "--c": CLASS[x.class].colour } : null }, h("span", m.san), loud ? badge(x.class, "small") : "");
        };
        rows.push(h("div.row", h("span.no", no + (i + first) / 2), cell(i), cell(i + 1)));
      }
      box.replaceChildren(...rows);
    }
    const at = this.quest ? this.quest.ply : this.try ? this.try.back ?? -1 : this.at;
    box.querySelector(".at")?.classList.remove("at");
    const c = box.querySelector(`[data-ply="${at}"]`);
    c?.classList.add("at");
    if (c && !home) {
      const r = c.closest(".row");
      if (getComputedStyle(box).display === "flex") box.scrollTo({ left: c.offsetLeft - box.clientWidth / 2 + c.offsetWidth / 2, behavior: "smooth" });
      else if (r.offsetTop < box.scrollTop + 30 || r.offsetTop > box.scrollTop + box.clientHeight - 60) box.scrollTop = r.offsetTop - box.clientHeight / 2;
    }
  }
  draw_tools() {
    const b = (i, label, f, off) => h("button.round", { onclick: f, title: label, "aria-label": label, disabled: off }, icon(i));
    const start = !this.at && !this.try;
    const m = this.moments(), next = m.find(p => p + 1 > this.at);
    let main = "";
    if (this.quest || this.try || this.show) main = "";
    else if (this.sum && m.length) main = h("button.main", { onclick: () => this.next_moment() }, next == null ? "Summary" : start ? "Show key moments" : "Next key moment");
    this.tools.replaceChildren(
      b("first", "Start", () => (this.show ? this.step(0) : this.to(0)), start && !this.show),
      b("prev", "Back", () => this.by(-1), start && !this.show),
      main || h("span.gap"),
      b("next", "Forward", () => this.by(1), !this.show && !this.try && this.at >= this.n),
      b("last", "End", () => (this.show ? this.step(99) : this.to(this.n)), !this.show && this.at >= this.n),
      b("flip", "Turn the board", () => this.flip()),
    );
  }

  // ---- the card

  hooks(prev, n) {
    const next = prev ? null : this.best()?.uci;
    return {
      tint: u => (n && BAD.includes(n.class) && u === n.best_uci ? "good" : u === next ? "next" : ""),
      square: s => this.board.point(s ? { sq: s } : null),
      arrow: (u, ply) => this.board.point(u && ply == null ? { arrow: arrow(u, "hint") } : null),
      ply: p => this.to(p + 1, true),
      link: prev ? null : this.thread(),
      way: prev || !this.here.moves.length ? null : w => this.walk(w),
    };
  }
  /** Leads to the end of some moves, counted from before the last move played. */
  walk(way) {
    const now = this.here, back = this.try ? this.try.back : this.at;
    const same = way[0] === now.moves.at(-1), moves = same ? now.moves : now.moves.slice(0, -1), line = same ? way.slice(1) : way;
    const go = () => line.length && this.wander(now.start, moves, line, back);
    go.uci = way.at(-1);
    return go;
  }
  wander(start, moves, line, back) {
    this.hush();
    this.show = null;
    this.try = { start, moves: [...moves, ...line], base: this.try ? Math.min(this.try.base, moves.length) : moves.length, at: moves.length + line.length, back };
    const p = line.slice(0, -1).reduce((x, m) => x.move(m), moves.reduce((x, m) => x.move(m), new Position(start)));
    sound(this.noise(p, line.at(-1)));
    this.render();
    this.ask();
  }
  /** Follows the moves named in a sentence, so pressing any of them shows the position it leads to. */
  thread() {
    const bare = s => s.replace(/[+#]/g, ""), now = this.here;
    const back = this.try ? this.try.back : this.at;
    const bases = [now, ...(now.moves.length ? [{ start: now.start, moves: now.moves.slice(0, -1) }] : [])].map(l => ({ ...l, pos: l.moves.reduce((p, m) => p.move(m), new Position(l.start)), line: [] }));
    let cur = null;
    return (uci, san) => {
      const fits = b => { const p = b.pos; return uci ? p.legal(uci) && (!san || bare(p.san(uci)) === bare(san)) && uci : p.moves().find(u => bare(p.san(u)) === bare(san)); };
      for (const b of [cur, ...bases]) {
        const u = b && fits(b);
        if (!u) continue;
        cur = { start: b.start, moves: b.moves, pos: b.pos.move(u), line: [...b.line, u] };
        const { start, moves, line } = cur, own = now.moves.length > moves.length && line.length === 1 && u === now.moves.at(-1);
        const go = () => own || this.wander(start, moves, line, back);
        go.uci = u;
        return go;
      }
      return null;
    };
  }
  draw_card() {
    this.board.hover && this.board.point(null);
    const c = this.card;
    let kids;
    if (this.show) kids = this.show_card();
    else if (this.quest) kids = this.quest_card();
    else if (this.try) kids = this.try_card();
    else if (!this.at) kids = this.home_card();
    else kids = this.note_card(this.note(), this.d.moves[this.at - 1]);
    c.replaceChildren(...kids.flat(9).filter(x => x));
    c.scrollTop = 0;
  }
  waiting(text) {
    return h("p.waiting", h("i"), text);
  }
  title(n, more) {
    const c = CLASS[n.class];
    return h("div.title", badge(n.class), h("span", h("b", `${number(n.ply)} ${n.san}`), " ", h("span.verdict", { style: { "--c": c.colour } }, c.name)), more, n.cp != null || n.mate != null ? h("span.score", evaluation(n.cp, n.mate)) : "");
  }
  shows(n) {
    const list = n.shows.map(s => h("button.show", { onclick: () => this.play({ ...s, score: this.score_for(n, s) }) }, icon("play"), s.label));
    const t = this.engine()?.threat;
    if (t && t.steps.length && !n.shows.some(s => s.kind === "threat") && !this.quest) {
      const who = t.fen.split(" ")[1] === "w" ? "White" : "Black", mine = this.g.you && this.g.you === t.fen.split(" ")[1];
      list.push(h("button.show.quiet", { onclick: () => this.play({ ...t, kind: "threat", label: "", score: this.score() }) }, icon("play"), mine ? "Show your threat" : `Show ${who}'s threat`));
    }
    return list;
  }
  score_for(n, s) {
    if (s.kind === "better" || s.kind === "alternative") {
      const l = this.lines[n.ply]?.lines?.[0];
      if (l && !this.try) return { cp: l.cp, mate: l.mate, win: l.mate != null ? (l.mate > 0 ? 100 : 0) : 100 / (1 + Math.exp(-0.00368208 * l.cp)) };
    }
    return { cp: n.cp, mate: n.mate, win: n.win };
  }
  note_card(n, m) {
    if (!n) {
      if (this.trouble) return [h("p.trouble", this.trouble), h("div.shows", h("button.show", { onclick: () => { this.trouble = null; this.start(); } }, icon("again"), "Try again"))];
      return [h("div.title", h("span", h("b", `${number(this.at - 1)} ${m.san}`))), this.waiting("Looking at this move")];
    }
    const mine = !this.g.you || (n.ply % 2 === 0) === (this.g.you === "w");
    const bad = BAD.includes(n.class), next = this.best(), over = !this.position().moves().length;
    const s = this.shows(n), say = t => rich(t, this.hooks(false, n));
    if (!over && !this.quest) s.push(h("button.show.quiet", { onclick: () => this.play_on() }, "Play on from here"));
    if (bad && mine && !this.try && n.best_uci) s.push(h("button.show", { onclick: () => this.retry(n.ply) }, icon("again"), "Find the better move"));
    return [
      this.title(n, n.spent != null ? h("span.took", spent(n.spent)) : ""),
      n.head ? h("h2", say(n.head)) : "",
      n.text.map(t => h("p", say(t))),
      n.better ? h("div.point", badge("best", "small"), h("p", say(n.better))) : "",
      next ? h("div.point", h("span.dart", { html: icons.dart }), h("p", this.whose(), say(`«${next.san}|${next.uci}»`), ".")) : "",
      n.aside.length ? h("p.aside", say(n.aside.join(" "))) : "",
      s.length ? h("div.shows", s) : "",
      this.engine_lines(),
    ];
  }
  whose() {
    const w = this.position().turn, only = this.position().moves().length === 1;
    const who = !this.g.you ? (w === "w" ? "White's" : "Black's") : w === this.g.you ? "Your" : w === "w" ? "White's" : "Black's";
    return only ? `${who} only legal move is ` : `${who} best move now is `;
  }
  try_card() {
    const t = this.try, l = [];
    let p = new Position(t.start);
    for (let i = 0; i < t.moves.length; i++) {
      if (i >= t.base) l.push(h("button.mv", { class: i + 1 === t.at ? "at" : "", onclick: () => { t.at = i + 1; this.render(); this.ask(); } }, (i === t.base || p.turn === "w" ? `${p.no}${p.turn === "w" ? "." : "…"} ` : "") + p.san(t.moves[i])));
      p = p.move(t.moves[i]);
    }
    const strip = h("div.trying", l.length ? h("span.path", l) : h("span.path", t.them ? "" : "Any move can be tried on the board."), t.back != null ? h("button.link", { onclick: () => this.out() }, "Back to the game") : "");
    if (t.them) return [strip, ...this.playing_card(t)];
    const seen = this.seen.get(this.sign(this.here));
    if (!seen) {
      this.ask().then(r => r.error && this.try === t && this.card.append(h("p.trouble", r.error)));
      return [strip, this.waiting("Looking at this move")];
    }
    if (!seen.note) {
      const th = seen.lines.threat;
      const next = this.best();
      return [strip, h("h2", this.position().turn === "w" ? "White to move" : "Black to move"), next ? h("div.point", h("span.dart", { html: icons.dart }), h("p", this.whose(), rich(`«${next.san}|${next.uci}»`, this.hooks()), ".")) : "", th ? h("div.shows", h("button.show", { onclick: () => this.play({ ...th, kind: "threat", label: "", score: this.score() }) }, icon("play"), `Show ${th.fen.split(" ")[1] === "w" ? "White" : "Black"}'s threat`), h("button.show.quiet", { onclick: () => this.play_on() }, "Play on from here")) : h("div.shows", h("button.show.quiet", { onclick: () => this.play_on() }, "Play on from here")), this.engine_lines(true)];
    }
    return [strip, ...this.note_card(seen.note)];
  }
  /** While playing on, the card stays with your own last move. */
  playing_card(t) {
    const p = this.position(), mine = p.turn !== t.them, over = !p.moves().length;
    const k = t.at - (mine ? 1 : 0);
    const head = over ? (p.check ? "Checkmate" : "Stalemate") : mine ? "Your move" : "Their move";
    const stop = h("div.shows", h("button.show.quiet", { onclick: () => { delete t.them; this.render(); this.ask(); } }, "Stop playing"));
    if (k <= t.base) return [h("h2", head), h("p", `The other side plays like someone rated about ${Math.round((this.d.elo || 1500) / 100) * 100}.`), stop];
    const line = { start: t.start, moves: t.moves.slice(0, k) }, seen = this.seen.get(this.sign(line));
    if (!seen) {
      this.ask(line).then(() => this.try === t && !this.show && !this.dead && this.draw_card());
      return [h("h2", head), this.waiting("Looking at your move"), stop];
    }
    const n = seen.note;
    return [h("h2", head), this.title(n), n.head ? h("p", h("b", rich(n.head, this.hooks(true)))) : "", n.text.map(x => h("p", rich(x, this.hooks(true)))),
      n.better ? h("div.point", badge("best", "small"), h("p", rich(n.better, this.hooks(true)))) : "",
      h("div.shows", n.shows.map(s => h("button.show", { onclick: () => this.play({ ...s, score: { cp: n.cp, mate: n.mate, win: n.win } }) }, icon("play"), s.label)), stop.firstChild)];
  }
  show_card() {
    const s = this.show;
    const first = s.pos[0];
    const steps = s.steps.map((x, i) => {
      const p = s.pos[i];
      return h("button.step", { class: i + 1 === s.at ? "at" : i + 1 > s.at ? "later" : "", onclick: () => this.step(i + 1) }, h("span.no", p.turn === "w" ? `${p.no}.` : i === 0 ? `${p.no}…` : ""), h("b", x.san), h("span.say", rich(x.say)));
    });
    const c = [
      h("div.title.playing", h("span", h("b", cap((s.label || (s.kind === "threat" ? `${first.turn === "w" ? "White" : "Black"}'s threat` : "")).replace(/^Show /, "").replace(/^how it/, "How it")))),
        h("span.controls", h("button.round", { onclick: () => this.pause(), "aria-label": s.on ? "Pause" : "Play", title: s.on ? "Pause" : s.at >= s.steps.length ? "Play again" : "Play" }, icon(s.on ? "pause" : s.at >= s.steps.length ? "again" : "play")), h("button.round", { onclick: () => this.leave(), "aria-label": "Close", title: "Close" }, icon("close")))),
      s.kind === "threat" ? h("p.small", `If ${first.turn === "w" ? "Black" : "White"} did nothing:`) : "",
      h("div.steps", steps),
      s.end && s.at >= s.steps.length ? h("p.end", s.end) : "",
      s.at >= s.steps.length ? h("div.shows", h("button.show.quiet", { onclick: () => this.leave() }, icon("back"), "Back to the move")) : "",
    ];
    requestAnimationFrame(() => this.card.querySelector(".step.at")?.scrollIntoView({ block: "nearest" }));
    return c;
  }
  quest_card() {
    const q = this.quest, n = this.notes[q.ply], who = this.pos[q.ply].turn === "w" ? "White" : "Black";
    const z = this.quiz;
    const strip = z ? h("div.trying", h("span.path", z.where), h("button.link", { onclick: () => this.go(`#/game/${this.id}/${q.ply + 1}`) }, "Open the game")) : h("div.trying", h("span.path", ""), h("button.link", { onclick: () => this.out() }, "Back to the game"));
    const nx = z && z.next ? h("button.show.strong", { onclick: z.next }, "Next position") : "";
    const later = z && !z.next && (q.state === "right" || q.state === "shown") ? h("p", "That was the last one for now.") : "";
    if (q.state === "try" || q.state === "error") {
      const mine = this.g.you && (this.g.you === "w") === (who === "White");
      return [strip, h("h2", mine ? "Find a better move" : `Find a better move for ${who}`), h("p", `${mine ? "You" : this.g[who.toLowerCase()]} played `, h("b", n ? n.san : this.d.moves[q.ply].san), " here. Make a move on the board."),
        q.error ? h("p.trouble", q.error) : "",
        h("div.shows", q.hint ? "" : h("button.show", { onclick: () => { q.hint = true; this.render(); } }, "Which piece?"), n ? h("button.show", { onclick: () => this.reveal() }, "Show the answer") : "")];
    }
    if (q.state === "wait") return [strip, h("div.title", h("span", h("b", `${number(q.ply)} ${this.pos[q.ply].san(q.uci)}`))), this.waiting("Checking")];
    if (q.state === "shown") {
      const better = n.shows.find(s => s.kind === "better");
      const why = n.better?.replace(/^«[^»]*» was [a-z ]+\.\s*/, "");
      return [strip, h("h2", `The move was ${n.best}`), why ? h("p", rich(why, this.hooks(true))) : "", later,
        h("div.shows", better ? h("button.show", { onclick: () => this.play({ ...better, score: this.score_for(n, better) }) }, icon("play"), better.label) : "", nx || h("button.show.quiet", { onclick: () => this.out() }, icon("back"), "Back to the game"))];
    }
    const x = q.note;
    // Do not give the answer away while they are still looking.
    const text = x.text.filter(t => q.state === "right" || !(x.best_uci && (t.includes(`|${x.best_uci}»`) || t.includes(`|${x.best_uci}|`))));
    const list = x.shows.filter(s => q.state === "right" || (s.kind !== "better" && s.kind !== "alternative"));
    const head = q.state === "right" ? (q.helped || q.hint ? "That is the move" : "Correct") : q.state === "near" ? "Good, but there is something stronger" : !x.head || x.head.startsWith("«") ? "There is something better" : x.head;
    return [
      strip,
      this.title(x),
      h("h2", rich(head, this.hooks(true))),
      text.map(t => h("p", rich(t, this.hooks(true)))),
      q.state === "right" ? later : "",
      h("div.shows", list.map(s => h("button.show", { onclick: () => this.play({ ...s, score: { cp: x.cp, mate: x.mate, win: x.win } }) }, icon("play"), s.label)),
        q.state !== "right" ? [h("button.show", { onclick: () => this.again() }, icon("again"), "Try again"), h("button.show", { onclick: () => this.reveal() }, "Show the answer")] : nx || h("button.show.quiet", { onclick: () => this.out() }, icon("back"), "Back to the game")),
    ];
  }
  engine_lines(open) {
    const e = this.engine();
    if (!e || !e.lines?.length) return "";
    if (!open && !prefs.get("lines", false)) return h("button.link.lines-toggle", { onclick: () => { prefs.set({ lines: true }); this.draw_card(); } }, "Best continuations");
    const p = this.position(), no = i => (p.turn === "w") === (i % 2 === 0) ? `${p.no + ((i + (p.turn === "w" ? 0 : 1)) >> 1)}.` : i === 0 ? `${p.no}…` : "";
    const row = l => h("div.line", h("span.ev", { class: l.mate != null ? (l.mate > 0 ? "w" : "b") : l.cp >= 0 ? "w" : "b" }, evaluation(l.cp, l.mate)), h("span.pv", l.san.map((s, i) => {
      const u = l.uci[i];
      return i ? h("span", { onmouseenter: () => this.board.point({ arrow: arrow(u) }), onmouseleave: () => this.board.point(null) }, no(i) + s + " ") : h("button.mv", { onmouseenter: () => this.board.point({ arrow: arrow(u) }), onmouseleave: () => this.board.point(null), onclick: () => this.press(u) }, no(i) + s);
    })));
    const people = e.human?.filter(x => x.p >= 0.05).slice(0, 4);
    return h("div.engine", h("div.engine-head", h("span", "Best continuations"), open ? "" : h("button.link", { onclick: () => { prefs.set({ lines: false }); this.draw_card(); } }, "Hide")), e.lines.map(row),
      people?.length ? h("div.people", h("span", `What players around ${Math.round((this.d.elo || 1500) / 100) * 100} play`), people.map(x => h("button.person", { onclick: () => this.press(x.uci), onmouseenter: () => this.board.point({ arrow: arrow(x.uci) }), onmouseleave: () => this.board.point(null) }, h("b", x.san), ` ${Math.round(x.p * 100)}%`))) : "");
  }
  home_card() {
    const g = this.g, s = this.sum;
    const meta = [g.opening, tempo(g.tc) && cap(tempo(g.tc)), when(g.played)].filter(Boolean);
    const res = g.result === "1/2-1/2" ? "Draw" : g.result === "1-0" || g.result === "0-1" ? (g.you ? ((g.result === "1-0") === (g.you === "w") ? "You won" : "You lost") : `${g.result === "1-0" ? g.white : g.black} won`) : "Unfinished";
    const by = { checkmate: "by checkmate", resignation: "by resignation", time: "on time", abandoned: "because the game was abandoned", stalemate: "by stalemate", repetition: "by repetition", "not enough material": "with not enough material left", agreement: "by agreement", "50-move rule": "by the 50-move rule" }[g.ending];
    const out = [h("h2", res + (by ? " " + by : "")), h("p.meta", meta.join(" · "), g.url ? h("a", { href: g.url, target: "_blank", rel: "noopener", title: "Open the original game", "aria-label": "Open the original game" }, icon("link")) : "")];
    if (this.trouble) return [...out, h("p.trouble", this.trouble), h("div.shows", h("button.show", { onclick: () => { this.trouble = null; this.start(); } }, icon("again"), "Try again"))];
    if (!s) {
      out.push(this.waiting(this.job && this.job.done ? `${this.job.done} of ${this.job.total} positions` : "Starting the engine"));
      return out;
    }
    const lines = s.story.map(t => h("p", rich(t, this.hooks())));
    const cell = (v, c) => h("td", { class: v ? "" : "none", style: { "--c": CLASS[c].colour } }, v || 0);
    const rows = ORDER.filter(c => s.white.counts[c] || s.black.counts[c]).map(c => h("tr", cell(s.white.counts[c], c), h("th", badge(c, "small"), CLASS[c].name), cell(s.black.counts[c], c)));
    const acc = v => h("span.acc", v == null ? "–" : v.toFixed(1));
    out.push(...lines,
      h("table.counts", h("thead", h("tr", h("td", h("span.who", g.white), acc(s.white.accuracy)), h("th", "Accuracy"), h("td", h("span.who", g.black), acc(s.black.accuracy)))), h("tbody", rows)));
    if (s.moments.length) out.push(h("div.moments", h("h3", "Key moments"), s.moments.map(p => {
      const n = this.notes[p];
      return h("button.moment", { onclick: () => this.to(p + 1, true) }, badge(n.class, "small"), h("b", `${number(p)} ${n.san}`), h("span", rich(n.head)));
    })));
    if (!g.you) out.push(h("p.meta.ask", "Were you one of the players? ", h("button.link", { onclick: () => this.be("w") }, g.white), " ", h("button.link", { onclick: () => this.be("b") }, g.black)));
    return out;
  }
  async be(c) {
    await api(`game/${this.id}/you`, { you: c });
    this.take(await api("game/" + this.id));
    this.seen.clear();
    this.board.turn_round(c === "b");
    this.move_sig = null;
    this.render(true);
  }
}
