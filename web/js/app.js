import { h, api, icon, prefs } from "./ui.js";
import { Review } from "./review.js";
import { Home, Habits, Practice, settings } from "./pages.js";

const page = document.getElementById("page"), top = document.getElementById("top");
let view = null;

const go = to => {
  if (location.hash === to) route();
  else location.hash = to;
};

function bar(at) {
  const tab = (to, name) => h("a", { href: "#/" + to, class: at === to ? "on" : "" }, name);
  top.replaceChildren(h("nav", tab("", "Games"), tab("practice", "Practice"), tab("habits", "Habits")),
    h("button.round", { title: "Settings", "aria-label": "Settings", onclick: () => settings(closed => { view?.look?.(); if (view instanceof Review) view.render?.(); else if (closed && view instanceof Home) route(); }) }, icon("gear")));
}

async function route() {
  const [, kind = "", a, b] = location.hash.split("/");
  // Stepping through a game changes the address; that is not a new page.
  if (kind === "game" && view instanceof Review && view.id === +a && !view.quiz) return view.to(+b || 0);
  view?.close();
  view = null;
  bar(["game", "position", "add"].includes(kind) ? "" : kind);
  document.body.dataset.page = kind || "home";
  if (kind === "game") {
    view = new Review(page, go);
    await view.open(+a, +b || 0).catch(e => page.replaceChildren(h("div.page", h("div.empty", h("h2", "That game is not here"), h("p", e.message), h("a.main", { href: "#/" }, "Games")))));
  } else if (kind === "position") {
    view = new Review(page, go);
    view.free(decodeURIComponent(location.hash.slice("#/position/".length)));
  } else if (kind === "add") {
    // #/add/<link>: open a game straight from its address, for bookmarks and other programs.
    const r = await api("add", { text: decodeURIComponent(location.hash.slice("#/add/".length)) }).catch(e => ({ error: e.message }));
    if (r.error) page.replaceChildren(h("div.page", h("div.empty", h("h2", "That did not open"), h("p", r.error), h("a.main", { href: "#/" }, "Games"))));
    else location.replace(r.fen ? "#/position/" + encodeURIComponent(r.fen) : r.ids.length === 1 ? "#/game/" + r.ids[0] : "#/");
  } else if (kind === "practice") view = new Practice(page, go);
  else if (kind === "habits") view = new Habits(page, go);
  else view = new Home(page, go);
}

const s = await api("status").catch(e => { page.replaceChildren(h("div.page", h("p.trouble", e.message))); return null; });
if (s) {
  prefs.v = s.prefs;
  addEventListener("hashchange", route);
  await route();
}
