// The app inside this page: a worker does here what the local program does otherwise.
// This file starts the workers, brings them together and passes on what the page asks.

const files = globalThis.kibitz_files;

/** Where a file of the page is: next to it, or inside it when everything is one file. */
export const file = path => files?.[path] ?? new URL("../" + path, import.meta.url).href;

/** Phones have slower engines. */
export const depth = matchMedia("(pointer: coarse)").matches ? "quick" : "normal";

/** A program for a worker. A page opened from disk may read its own parts, its workers may not. */
const program = path => (files ? fetch(files[path]).then(r => r.arrayBuffer()) : file(path));
const PROGRAMS = { brain: "js/kibitz.wasm", engine: "engine/stockfish.wasm", maia: "engine/ort.wasm" };

const waits = new Map(), helpers = new Map();
let brain = null, count = 0;

/** Every worker is told once what it needs: its program, and a direct line to the app. */
async function start(kind, w, port) {
  try {
    w.postMessage({ port, wasm: await program(PROGRAMS[kind]), near: files ? null : file("engine/maia3.onnx") }, port ? [port] : []);
  } catch (e) {
    w.onerror(e);
  }
}

function app() {
  if (brain) return brain;
  brain = new Worker(file("js/brain.js"));
  brain.onmessage = ({ data: m }) => {
    if (m.start) {
      const w = new Worker(file(`js/${m.start}.js`));
      helpers.set(m.id, w);
      w.onmessage = ({ data }) => "load" in data && fetching(data.load);
      w.onerror = e => brain?.postMessage({ died: m.id, why: e.message || "no reason given" });
      return start(m.start, w, m.port);
    }
    if (m.stop) {
      helpers.get(m.stop)?.terminate();
      return helpers.delete(m.stop);
    }
    if (m.broke) return broke(m.broke);
    const w = waits.get(m.n);
    if (!w) return;
    if (m.event) return w.say(JSON.parse(m.event));
    waits.delete(m.n);
    if (m.error != null) w.no?.(new Error(m.error));
    else w.yes?.(m.text ? JSON.parse(m.text) : null);
  };
  brain.onerror = e => broke(e.message || "the worker did not start");
  start("brain", brain);
  return brain;
}

/** Whoever waits is told, and the next request starts afresh. What was kept is still there. */
function broke(why) {
  console.error(why);
  for (const w of [brain, ...helpers.values()]) w?.terminate();
  helpers.clear();
  brain = null;
  fetching(null);
  const all = [...waits.values()];
  waits.clear();
  for (const w of all) {
    if (w.say) w.say({ t: "error", error: "something broke while working on that" });
    else w.no(new Error("something broke while working on that"));
  }
}

export function call(path, body, method) {
  return new Promise((yes, no) => {
    waits.set(++count, { yes, no });
    app().postMessage({ n: count, path, method: method || (body === undefined ? "GET" : "POST"), body: body === undefined ? null : JSON.stringify(body) });
  });
}

export function follow(id, say) {
  const n = ++count;
  waits.set(n, { say });
  app().postMessage({ n, follow: id });
  return () => {
    if (waits.delete(n)) brain?.postMessage({ n, stop: true });
  };
}

// Once visited, the page also opens without a connection.
if (!files && isSecureContext) navigator.serviceWorker?.register(file("sw.js")).catch(e => console.error("not kept for offline use:", e.message));

// ---- the one big download

let box = null;
function fetching(l) {
  if (!l) {
    box?.remove();
    box = null;
    return;
  }
  if (!box) {
    box = document.createElement("div");
    box.className = "fetching";
    box.innerHTML = "<span>Downloading the model of how people play, only this once</span><b></b><i></i>";
    document.body.append(box);
  }
  const mb = x => Math.round(x / 1e6);
  box.children[1].textContent = `${mb(l.done)} of ${mb(l.total)} MB`;
  box.children[2].style.width = (100 * l.done) / l.total + "%";
}
