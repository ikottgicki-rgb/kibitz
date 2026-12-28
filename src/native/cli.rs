//! The command line.

use super::{bench, corpus, server, setup, wait, Maia, Pool, Store};
use crate::{app, board, engine, review};
use std::path::PathBuf;

fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("KIBITZ_DATA") {
        return d.into();
    }
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    base.join("kibitz")
}

/// Our own copy first, then whatever the system has.
fn find_engine() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("KIBITZ_ENGINE") {
        return Some(p.into());
    }
    let own = data_dir().join(if cfg!(windows) { "bin/stockfish.exe" } else { "bin/stockfish" });
    if own.exists() {
        return Some(own);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join("stockfish")).chain(["/usr/games/stockfish".into()]).find(|p| p.exists())
}

fn workers() -> usize {
    if let Some(n) = std::env::var("KIBITZ_WORKERS").ok().and_then(|x| x.parse().ok()) {
        return n;
    }
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    (n / 3).clamp(1, 6)
}

pub fn main() {
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let pool = || Pool::new(find_engine().unwrap_or_else(|| "stockfish".into()), workers());
    let maia = || Maia::new(data_dir().join("maia3.onnx"));
    match a.first().map(|s| s.as_str()) {
        Some("puzzles") => bench::puzzles(&a[1], a[2].parse().unwrap(), a.get(3).map(|s| s.as_str())),
        Some("corpus") => corpus::build(&a[1], &a[2], a[3].parse().unwrap(), &pool(), maia()),
        Some("extras") => corpus::extras(&a[1], &pool(), maia()),
        Some("audit") => corpus::audit(&a[1], a.get(2).map(|s| s.as_str())),
        // kibitz probe "FEN" [moves...]: the engine's view, for checking a claim by hand
        Some("probe") => {
            use shakmaty::Position;
            let p = board::parse_fen(&a[1]).expect("bad position");
            let mut l = board::Line::new(p);
            for x in a[2..].iter().flat_map(|x| x.split_whitespace()) {
                let m = board::from_uci(l.last(), x).or_else(|| x.parse::<shakmaty::san::San>().ok().and_then(|s| s.to_move(l.last()).ok()));
                l.push(m.unwrap_or_else(|| panic!("{x} is not a legal move there")));
            }
            let q = l.last().clone();
            let (tx, rx) = std::sync::mpsc::channel();
            pool().submit(1, move |w| {
                let _ = tx.send(wait(w.search(&board::fen(&q), &engine::Limits { nodes: 1_500_000, multipv: 4, only: vec![] })));
            });
            let q = l.last();
            println!("{}  ({} to move)", board::fen(q), q.turn());
            for x in rx.recv().unwrap().unwrap() {
                let li = board::Line::from_uci(q, &x.pv);
                let s: Vec<String> = (0..li.len().min(14)).map(|k| board::san(&li.pos[k], li.mv[k])).collect();
                let sc = if q.turn().is_white() { x.score } else { x.score.flip() };
                println!("  {:?} for White, White wins {:.0}%: {}", sc, sc.win(), s.join(" "));
            }
        }
        Some("read") => {
            let (g, d) = corpus::load(&a[1]);
            let l = g.line();
            let d: Vec<_> = d.into_iter().map(Some).collect();
            if a.get(2).is_some_and(|x| x == "json") {
                let you = match a.get(3).map(|x| x.as_str()) { Some("w") => Some(shakmaty::Color::White), Some("b") => Some(shakmaty::Color::Black), _ => None };
                let n = review::notes(&g, &l, &d, &corpus::load_extra(&a[1]), you, &|_| None);
                println!("{}", serde_json::json!({ "elo": [g.tag("WhiteElo"), g.tag("BlackElo")], "fens": l.pos.iter().map(board::fen).collect::<Vec<_>>(), "notes": n }));
                return;
            }
            println!("== {} {} vs {} ({} / {})", g.tag("Event"), g.tag("White"), g.tag("Black"), g.tag("WhiteElo"), g.tag("BlackElo"));
            let n = review::notes(&g, &l, &d, &corpus::load_extra(&a[1]), None, &|_| None);
            review::print(&l, &n, a.get(2).is_some_and(|x| x == "marked"));
        }
        None | Some("serve") => {
            let mut addr = "127.0.0.1:8642".to_string();
            let mut web = None;
            let mut i = 1;
            while i + 1 < a.len() {
                match a[i].as_str() {
                    "--listen" => addr = a[i + 1].clone(),
                    "--web" => web = Some(PathBuf::from(&a[i + 1])),
                    _ => {}
                }
                i += 2;
            }
            let store = Store::open(&data_dir().join("games.db")).expect("opening the database");
            let app = app::App::new(store, pool(), maia(), find_engine().is_some());
            if find_engine().is_none() {
                eprintln!("Stockfish is missing. Run: kibitz setup");
            }
            if let Err(e) = server::serve(app, web, &addr) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Some("setup") => {
            if let Err(e) = setup::run(&data_dir()) {
                eprintln!("{e:#}");
                std::process::exit(1);
            }
        }
        Some("--version") => println!("kibitz {}", env!("CARGO_PKG_VERSION")),
        _ => {
            println!(
                "kibitz                      start, then open http://127.0.0.1:8642
kibitz setup                fetch Stockfish and Maia (130 MB), needed once
kibitz serve --listen A:P   listen somewhere else, such as 0.0.0.0:8642 for the whole network

Games are kept in {}",
                data_dir().display()
            )
        }
    }
}
