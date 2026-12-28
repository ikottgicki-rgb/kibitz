// Gives Stockfish its program and a direct line to the app. After this comes the engine as its makers built it.
{
  const web = self.fetch;
  let give;
  const program = new Promise(done => (give = done));
  self.fetch = async () => {
    const p = await program;
    return typeof p === "string" ? web(p) : new Response(p, { headers: { "Content-Type": "application/wasm" } });
  };
  addEventListener("message", function first(e) {
    e.stopImmediatePropagation();
    removeEventListener("message", first);
    const { port, wasm } = e.data;
    self.postMessage = x => port.postMessage(x);
    port.onmessage = x => self.onmessage(x);
    give(wasm);
  });
}
