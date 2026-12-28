// Runs the app in a worker of the page, and gets it what it asks for: engines, Maia, the games kept in this browser,
// other sites. Before this comes the app itself, as `wasm_bindgen`.
{
  // ---- what is kept, in the browser's own database

  const TABLES = ["settings", "games", "practice", "analyses"];
  const db = new Promise(done => {
    const r = indexedDB.open("kibitz", 1);
    r.onupgradeneeded = () => TABLES.forEach(t => r.result.createObjectStore(t));
    r.onsuccess = () => done(r.result);
    // Without a database everything works until the page is closed.
    r.onerror = () => { console.error("nothing can be kept in this browser:", r.error?.message); done(null); };
  });
  const ask = r => new Promise((yes, no) => { r.onsuccess = () => yes(r.result); r.onerror = () => no(r.error); });
  const unkept = new Map(), others = new BroadcastChannel("kibitz");

  async function read(table, key) {
    const d = await db;
    return d ? ask(d.transaction(table).objectStore(table).get(key)) : unkept.get(table + key);
  }
  async function write(table, key, value) {
    const d = await db;
    if (!d) return unkept.set(table + key, value);
    const t = d.transaction(table, "readwrite"), s = t.objectStore(table);
    t.onabort = () => console.error("could not be kept:", table, key, t.error?.message);
    if (value == null) s.delete(key);
    else s.put(value, key);
  }
  /** Everything but the analyses, which are big and read when needed. */
  async function kept() {
    const d = await db, out = [];
    for (const t of d ? TABLES.slice(0, 3) : []) {
      const s = d.transaction(t).objectStore(t);
      const [k, v] = await Promise.all([ask(s.getAllKeys()), ask(s.getAll())]);
      k.forEach((x, i) => out.push([t, x, v[i]]));
    }
    return JSON.stringify(out);
  }

  // ---- helpers: workers the page starts for us, each on a direct line, stopped when nobody has asked for a minute

  const REST = 60000, running = new Map();
  let ids = 0;

  class Helper {
    constructor(kind, hear, died) {
      const { port1, port2 } = new MessageChannel();
      this.id = ++ids;
      this.port = port1;
      port1.onmessage = e => hear(e.data);
      this.died = died;
      running.set(this.id, this);
      postMessage({ start: kind, id: this.id, port: port2 }, [port2]);
    }
    say(m, give) {
      this.port.postMessage(m, give || []);
    }
    stop() {
      clearTimeout(this.timer);
      if (running.delete(this.id)) postMessage({ stop: this.id });
      this.port.close();
    }
    rest(then) {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => { this.stop(); then(); }, REST);
    }
  }

  class Engine {
    busy = Promise.resolve();
    start() {
      this.multipv = 1;
      this.w = new Helper("engine", l => this.hear(String(l)), why => { this.w = null; this.no?.(new Error("the engine stopped: " + why)); });
      return this.until("readyok", ["uci", "setoption name Hash value 32", "isready"]);
    }
    hear(l) {
      if (this.end && l.startsWith(this.end)) {
        this.end = null;
        this.yes(Object.values(this.info).join("\n"));
      } else if (l.startsWith("info") && l.includes(" pv ") && !l.includes("bound")) this.info[/ multipv (\d+)/.exec(l)?.[1] || 1] = l;
    }
    until(end, say) {
      this.info = {};
      return new Promise((yes, no) => {
        Object.assign(this, { yes, no, end });
        for (const s of say) this.w.say(s);
      });
    }
    /** One search after the other, also when somebody no longer waits for the last one. */
    search(fen, go, multipv) {
      return (this.busy = this.busy.catch(() => {}).then(async () => {
        if (!this.w) await this.start();
        clearTimeout(this.w.timer);
        const set = multipv === this.multipv ? [] : ["setoption name MultiPV value " + multipv];
        this.multipv = multipv;
        const r = await this.until("bestmove", [...set, "position fen " + fen, go]);
        this.w?.rest(() => (this.w = null));
        return r;
      }));
    }
  }

  const engines = Array.from({ length: Math.max(2, Math.min(6, Math.floor((navigator.hardwareConcurrency || 4) / 3))) }, () => new Engine());

  let maia = null, asked = 0;
  const answers = new Map();
  /** Resolves to nothing when Maia cannot be had. The next page load tries again. */
  const network = () => (maia ??= new Promise(done => {
    const off = why => {
      if (why) console.error("Maia stopped:", why);
      for (const a of answers.values()) a(null);
      answers.clear();
      done(null);
    };
    const w = new Helper("maia", m => {
      if (m.ready != null) return m.ready ? done(w) : (w.stop(), off());
      answers.get(m.n)?.(m.out || null);
      answers.delete(m.n);
      if (!answers.size) w.rest(() => (maia = null));
    }, off);
  }));

  // ---- what the app asks for

  globalThis.host = {
    search: (slot, fen, go, multipv) => engines[slot].search(fen, go, multipv),
    async maia(board, elo) {
      const w = await network();
      if (!w) return null;
      clearTimeout(w.timer);
      return new Promise(done => {
        answers.set(++asked, done);
        w.say({ n: asked, board, elo }, [board.buffer]);
      });
    },
    async fetch(url, accept) {
      // A page is not told why another site did not answer.
      const r = await fetch(url, { headers: { Accept: accept }, signal: AbortSignal.timeout(25000) }).catch(() => { throw new Error(navigator.onLine ? "the site did not answer, or does not have that" : "no connection"); });
      return { status: r.status, text: await r.text() };
    },
    read,
    write(table, key, value) {
      write(table, key, value).catch(e => console.error("could not be kept:", table, key, e?.message));
      if (table !== "analyses") others.postMessage([table, key, value]);
    },
    broke: why => postMessage({ broke: why }),
  };

  let ready;
  const app = new Promise(done => (ready = done)), gone = new Set();

  addEventListener("message", async ({ data: m }) => {
    if ("wasm" in m) {
      await wasm_bindgen({ module_or_path: m.wasm });
      const b = new wasm_bindgen.Brain(await kept(), engines.length);
      others.onmessage = e => b.heard(...e.data);
      return ready(b);
    }
    if (m.died) {
      const w = running.get(m.died);
      running.delete(m.died);
      return w?.died(m.why);
    }
    if (m.stop) return gone.add(m.n);
    try {
      const b = await app;
      if (m.follow != null) {
        await b.listen(m.follow, s => { if (!gone.has(m.n)) postMessage({ n: m.n, event: s }); return !gone.has(m.n); });
        gone.delete(m.n);
        return postMessage({ n: m.n });
      }
      // Whoever gets games will want them reviewed.
      if (/^(sync|add|explore)$|review$/.test(m.path)) network();
      if (m.path.endsWith("review")) navigator.storage?.persist?.();
      postMessage({ n: m.n, text: await b.call(m.method, m.path, m.body ?? undefined) });
    } catch (e) {
      postMessage({ n: m.n, error: typeof e === "string" ? e : e?.message || "something broke while working on that" });
    }
  });
}
