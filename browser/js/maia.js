// Maia in a worker of its own, so that nothing else waits for it. Before this comes ONNX Runtime, as `ort`.
{
  const SIZE = 45683801, SHA = "47172964fecdc8ee8018e15059dc679baef550766bc7adacec227ada1288624b";
  const MAKERS = "https://raw.githubusercontent.com/CSSLab/maia-platform-frontend/f096dbbae217993153566b64b79b0cdcd6c36540/public/maia3/maia3_simplified.onnx";

  const done = r => new Promise((yes, no) => { r.onsuccess = () => yes(r.result); r.onerror = () => no(r.error); });
  const table = async mode => {
    const r = indexedDB.open("kibitz-maia", 1);
    r.onupgradeneeded = () => r.result.createObjectStore("files");
    return (await done(r)).transaction("files", mode).objectStore("files");
  };

  async function download(url) {
    const r = await fetch(url);
    if (!r.ok || /text\/html/.test(r.headers.get("content-type"))) return null;
    const out = new Uint8Array(SIZE), from = r.body.getReader();
    let n = 0, said = 0;
    for (let x; !(x = await from.read()).done; n += x.value.length) {
      if (n + x.value.length > SIZE) return null;
      out.set(x.value, n);
      if (n - said > 5e5) postMessage({ load: { done: (said = n), total: SIZE } });
    }
    if (n !== SIZE) return null;
    // Browsers compute checksums only for pages from https or this computer.
    if (crypto.subtle) {
      const h = [...new Uint8Array(await crypto.subtle.digest("SHA-256", out))].map(b => b.toString(16).padStart(2, "0")).join("");
      if (h !== SHA) return null;
    }
    return out;
  }

  /** The network's file: from the last time, from next to the page when it was put there, or from its makers. */
  async function weights(near) {
    const have = await table("readonly").then(t => done(t.get("maia3"))).catch(() => null);
    if (have) return have;
    for (const u of [near, MAKERS]) {
      const b = u && (await download(u).catch(() => null));
      postMessage({ load: null });
      if (b) {
        await table("readwrite").then(t => done(t.put(b, "maia3"))).catch(e => console.error("Maia could not be kept:", e?.message));
        return b;
      }
    }
    throw new Error("it could not be downloaded");
  }

  async function load({ wasm, near }) {
    const b = await weights(near);
    // More threads would need a page set apart from all others, and one is enough.
    ort.env.wasm.numThreads = 1;
    ort.env.wasm.wasmBinary = typeof wasm === "string" ? await (await fetch(wasm)).arrayBuffer() : wasm;
    return ort.InferenceSession.create(b, { executionProviders: ["wasm"] });
  }

  addEventListener("message", async ({ data }) => {
    const { port } = data;
    const net = await load(data).catch(e => { console.error("Reviews go on without Maia:", e?.message || e); return null; });
    let last = Promise.resolve();
    port.onmessage = ({ data: m }) => {
      last = last.then(async () => {
        const elo = () => new ort.Tensor("float32", new Float32Array([m.elo]), [1]);
        const r = await net.run({ tokens: new ort.Tensor("float32", m.board, [1, 64, 12]), elo_self: elo(), elo_oppo: elo() }, ["logits_move"]);
        port.postMessage({ n: m.n, out: r.logits_move.data });
      }).catch(e => { console.error(e); port.postMessage({ n: m.n }); });
    };
    port.postMessage({ ready: !!net });
  }, { once: true });
}
