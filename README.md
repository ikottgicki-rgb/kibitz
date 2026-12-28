# kibitz

Reviews your chess games and says why a move was good or bad, with the moves that prove it.

**[Open it in your browser](https://ikottgicki-rgb.github.io/kibitz/)**: free, nothing to install, no account.

![A review: a queen sacrifice and why it works](browser/card.png)

It can also run as a program on your own computer, with the full Stockfish next to it. That is stronger and faster, and it can be used from other devices on your network.

## Start

```
cargo build --release
./target/release/kibitz setup     # fetches Stockfish 19 and Maia 3 once, about 130 MB
./target/release/kibitz           # then open http://127.0.0.1:8642
```

Enter your chess.com or Lichess username, or paste a game link, a PGN or a position. `http://127.0.0.1:8642/#/add/LINK` opens a game directly.

`kibitz serve --listen 0.0.0.0:8642` makes it reachable for other devices on the network. There is no password, so only do that on a network you trust. It answers to addresses and local names (`pc`, `pc.local`, `pc.….ts.net`), not to public domain names.

## In the browser

The same app also runs inside a web page, with no program or server behind it. The games stay in that browser, and the page talks to nobody but chess.com, Lichess and, once, GitHub for Maia (45 MB).

```
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131
python3 browser/build.py
```

That makes two things:

- `dist/kibitz.html`: everything in one file of 8 MB. Open it with a double click.
- `dist/site/`: a folder for any host of plain files, such as GitHub Pages. It works offline after the first visit. `--maia FILE` puts Maia in it too, so that nothing comes from GitHub, and `--url ADDRESS` adds what search engines and link previews show.

Differences from the program: it uses the small Stockfish network, so an evaluation can be slightly off. Phones start with a quick look, because their engines are slower. chess.com does not let web pages open a single game by its link: enter your username, or paste the PGN. Games are not shared between the program, the file and the site.

## What it does

- Mistakes get a concrete reason: what is lost, how, and what made that possible. "Show" plays the line on the board with a caption for each move. When no reason holds up, mostly for quiet positional moves, it only names the better move and shows both lines.
- The board shows what to play: a blue arrow for the best move now, and after a mistake a green one with a star for what should have been played. The arrows can be turned off in the settings.
- Try any move at any time, from any position, and get the same explanation for it. "Play on from here" lets you finish the position against someone of about the same rating.
- "Find the better move" lets you try again before seeing the answer. Moves you missed come back on the Practice page after a day, three days, a week and so on.
- Brilliant: a real sacrifice that works. Great: the only move, and not an obvious one. Tricky: a move that sets a trap people of that rating often fall for.
- Habits shows what your mistakes have in common, over all reviewed games.

## How it works

The app is in `app.rs`, the same for both; `native/` has what a computer does differently (web server, SQLite, Stockfish as a process) and `browser/` what a page does (IndexedDB, Stockfish and Maia in workers).

Stockfish looks at each position four ways: the best moves, what the other side threatens, the moves people would likely play there, and the better move that was missed. It also looks at the same reply after both moves. Maia 3 supplies how likely a player of a given rating is to play each move. That is stored once per game.

The explanations are computed from it by rules, no language model: `duel.rs` tries the same reply after the move played and after the better one and says what makes the difference, `tactics.rs` names what a line does, `ideas.rs` what a move is for, `contrast.rs` compares where two lines end up, and `explain.rs` puts it together. `plain.rs` has the last word: it says whose piece is meant and turns the rules' phrases into plain sentences. Changing a rule changes old reviews too, without running the engine again.

A tactic is only named when the line cashes it in, and material is only counted once the captures are over.

## Settings by environment

| | |
|---|---|
| `KIBITZ_DATA` | where games and the engine are kept (`~/.local/share/kibitz`) |
| `KIBITZ_ENGINE` | another UCI engine to use |
| `KIBITZ_WORKERS` | positions looked at in parallel (a third of the cores) |

## Checking changes

```
cargo test                                      # reviews hold together: legal lines, promises kept, grammar
node tests/web/chess.test.mjs                   # the page's own chess rules
kibitz puzzles puzzles.csv 40000 [filter]       # agreement with the themes of Lichess puzzles
kibitz corpus games.pgn DIR 48 && kibitz extras DIR && kibitz audit DIR [filter]
kibitz read DIR/012.json marked                 # one review as text
kibitz probe "FEN" [moves]                      # the engine's view of a position
```

## Licence

AGPL-3.0. Pieces: Classic by Colin M.L. Burnett (GPLv2+), Merida by Armando Hernandez Marroquin (GPLv2+), Celtic by Maurizio Monge (MIT), Bold by Maxime Chupin (GPLv3+). Opening names from lichess-org/chess-openings (CC0). Sounds cut from recordings of real pieces, all CC0 on Freesound: Soft and Click from [569788](https://freesound.org/people/taure/sounds/569788/) and [555190](https://freesound.org/people/taure/sounds/555190/) by taure, Wood from [733927](https://freesound.org/people/JJTaynos/sounds/733927/) by JJTaynos. Font: Schibsted Grotesk (OFL). Stockfish (GPLv3) and Maia 3 (CSSLab, University of Toronto) are downloaded separately. The browser build contains [Stockfish.js](https://github.com/nmrugg/stockfish.js) (GPLv3) and [ONNX Runtime](https://github.com/microsoft/onnxruntime) (MIT).
