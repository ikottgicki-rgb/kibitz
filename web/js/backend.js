// How the page reaches the app: here it asks the program that served it.
// The browser build has its own file in this place, browser/js/backend.js.

/** One request. Throws with the reason when it was refused. */
export async function call(path, body, method) {
  const r = await fetch("api/" + path, body === undefined && !method ? {} : { method: method || "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body ?? {}) }).catch(() => null);
  if (!r) throw new Error("the review server is not running");
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(v.error || `error ${r.status}`);
  return v;
}

/** Tells `say` how a running review goes. Gives back a way to stop listening. */
export function follow(id, say) {
  const f = new EventSource(`api/game/${id}/events`);
  f.onmessage = e => say(JSON.parse(e.data));
  return () => f.close();
}

/** Where a file of the page is. */
export const file = path => path;

/** How long to look when nobody has said. */
export const depth = "normal";
