import { Position } from "../../web/js/chess.js";
import { readFileSync } from "node:fs";
const perft = (p, d) => d === 0 ? 1 : p.moves().reduce((n, m) => n + perft(p.move(m), d - 1), 0);
const cases = [
  ["rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", 3, 8902],
  ["r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1", 2, 2039],
  ["8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 4, 43238],
  ["r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1", 3, 9467],
  ["rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8", 3, 62379],
];
let bad = 0;
for (const [f, d, n] of cases) {
  const got = perft(new Position(f), d);
  if (got !== n) { bad++; console.log("perft", f, d, got, "expected", n); }
}
// Names of moves against ones the server wrote: pass a file of a game from /api/game/ID.
for (const file of process.argv.slice(2)) {
  const g = JSON.parse(readFileSync(file));
  let p = new Position(g.start);
  for (const m of g.moves) {
    if (p.san(m.uci) !== m.san || !p.legal(m.uci)) { bad++; console.log(file, m.san, p.san(m.uci)); }
    p = p.move(m.uci);
    if (p.fen.split(" ").slice(0, 3).join(" ") !== m.fen.split(" ").slice(0, 3).join(" ")) { bad++; console.log(file, p.fen, m.fen); }
  }
}
console.log(bad ? `${bad} wrong` : "all right");
process.exit(bad ? 1 : 0);
