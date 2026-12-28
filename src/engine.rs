//! What a chess engine is asked and what it answers, the same for every engine.

use serde::{Deserialize, Serialize};

/// Score from the point of view of the side to move.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Score {
    Cp(i32),
    Mate(i32),
}

impl Score {
    /// Winning chances in percent, 0 to 100 (the Lichess fit over human games).
    pub fn win(self) -> f64 {
        match self {
            Score::Cp(c) => 50.0 + 50.0 * (2.0 / (1.0 + (-0.00368208 * c as f64).exp()) - 1.0),
            Score::Mate(m) if m > 0 => 100.0,
            Score::Mate(_) => 0.0,
        }
    }
    pub fn flip(self) -> Score {
        match self {
            Score::Cp(c) => Score::Cp(-c),
            Score::Mate(m) => Score::Mate(-m),
        }
    }
    pub fn mate(self) -> Option<i32> {
        match self {
            Score::Mate(m) => Some(m),
            _ => None,
        }
    }
    /// Centipawns, with mates far outside the normal range.
    pub fn cp(self) -> i32 {
        match self {
            Score::Cp(c) => c,
            Score::Mate(m) if m > 0 => 20000 - m,
            Score::Mate(m) => -20000 - m,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PvLine {
    pub score: Score,
    pub depth: u32,
    pub pv: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Limits {
    pub nodes: u64,
    pub multipv: usize,
    pub only: Vec<String>,
}

impl Limits {
    /// The engine's own words for this search.
    pub fn go(&self) -> String {
        let mut s = format!("go nodes {}", self.nodes);
        if !self.only.is_empty() {
            s += &format!(" searchmoves {}", self.only.join(" "));
        }
        s
    }
}

/// Collects the lines of one search from what the engine prints.
pub struct Reader(Vec<Option<PvLine>>);

impl Reader {
    pub fn new(multipv: usize) -> Reader {
        Reader(vec![None; multipv.max(1)])
    }
    pub fn feed(&mut self, s: &str) {
        if let Some((i, p)) = parse_info(s) {
            if let Some(x) = self.0.get_mut(i) {
                *x = Some(p);
            }
        }
    }
    /// Best first.
    pub fn done(self) -> Vec<PvLine> {
        let mut v: Vec<PvLine> = self.0.into_iter().flatten().collect();
        v.sort_by_key(|p| -p.score.cp());
        v
    }
}

fn parse_info(s: &str) -> Option<(usize, PvLine)> {
    if !s.starts_with("info") || s.contains("bound") || !s.contains(" pv ") {
        return None;
    }
    let mut it = s.split_whitespace();
    let (mut mpv, mut depth, mut score) = (1usize, 0u32, None);
    while let Some(t) = it.next() {
        match t {
            "multipv" => mpv = it.next()?.parse().ok()?,
            "depth" => depth = it.next()?.parse().ok()?,
            "score" => {
                score = match it.next()? {
                    "cp" => Some(Score::Cp(it.next()?.parse().ok()?)),
                    "mate" => Some(Score::Mate(it.next()?.parse().ok()?)),
                    _ => None,
                }
            }
            "pv" => break,
            _ => {}
        }
    }
    let pv = it.map(|x| x.to_string()).collect();
    Some((mpv - 1, PvLine { score: score?, depth, pv }))
}
