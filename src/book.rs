//! Opening names by position, so transpositions are recognised.

use crate::{board::*, game::parse_pgn};
use shakmaty::Chess;
use std::{collections::HashMap, sync::OnceLock};

static TSV: &str = include_str!("../data/openings.tsv");

/// Position -> name, empty when the position is only on the way to a named line.
fn map() -> &'static HashMap<String, (String, String)> {
    static M: OnceLock<HashMap<String, (String, String)>> = OnceLock::new();
    M.get_or_init(|| {
        let mut m: HashMap<String, (String, String)> = HashMap::new();
        for l in TSV.lines().skip(1) {
            let f: Vec<&str> = l.split('\t').collect();
            let Some(g) = f.get(2).and_then(|x| parse_pgn(x).ok()) else { continue };
            let line = g.line();
            for p in &line.pos[1..line.pos.len() - 1] {
                m.entry(epd(p)).or_default();
            }
            m.insert(epd(line.last()), (f[0].to_string(), f[1].to_string()));
        }
        m
    })
}

pub fn name(p: &Chess) -> Option<&'static (String, String)> {
    map().get(&epd(p))
}

/// For each move: the latest opening name while the game is still in known theory.
pub fn follow(l: &Line) -> Vec<Option<String>> {
    let mut last = String::new();
    let mut out = vec![];
    let mut inside = fen(&l.pos[0]).starts_with("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w");
    for p in &l.pos[1..] {
        match name(p).filter(|_| inside) {
            Some(n) => {
                if !n.1.is_empty() {
                    last = n.1.clone();
                }
                out.push(Some(last.clone()));
            }
            None => {
                inside = false;
                out.push(None);
            }
        }
    }
    out
}

/// The most specific name reached.
pub fn opening(l: &Line) -> Option<(String, String)> {
    l.pos[1..].iter().take(40).filter_map(name).filter(|n| !n.1.is_empty()).last().cloned()
}
