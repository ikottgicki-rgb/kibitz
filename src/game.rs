//! Reading games: PGN in, positions and clocks out.

use crate::board::*;
use serde::{Deserialize, Serialize};
use shakmaty::{san::San, Chess, Position};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Game {
    pub tags: BTreeMap<String, String>,
    /// Starting position when it is not the usual one.
    pub fen: Option<String>,
    pub moves: Vec<String>,
    /// Time left after each move in seconds, when the source has it.
    pub clocks: Vec<Option<f32>>,
}

impl Game {
    pub fn tag(&self, k: &str) -> &str {
        self.tags.get(k).map_or("", |s| s.as_str())
    }
    pub fn elo(&self, white: bool) -> Option<u32> {
        self.tag(if white { "WhiteElo" } else { "BlackElo" }).parse().ok().filter(|&e| e > 0)
    }
    pub fn start(&self) -> Chess {
        self.fen.as_deref().and_then(parse_fen).unwrap_or_default()
    }
    pub fn line(&self) -> Line {
        Line::from_uci(&self.start(), &self.moves)
    }
}

/// Split a file with several games in it.
pub fn split_pgn(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut in_moves = false;
    for l in s.lines() {
        let head = l.trim_start().starts_with('[') && l.contains('"');
        if head && in_moves {
            out.push(std::mem::take(&mut cur));
            in_moves = false;
        }
        if !head && !l.trim().is_empty() {
            in_moves = true;
        }
        cur.push_str(l);
        cur.push('\n');
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

fn clock(comment: &str) -> Option<f32> {
    let i = comment.find("%clk")? + 4;
    let t: String = comment[i..].trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == ':' || *c == '.').collect();
    let mut s = 0.0;
    for part in t.split(':') {
        s = s * 60.0 + part.parse::<f32>().ok()?;
    }
    Some(s)
}

/// Read one game. Comments and side lines are skipped; clock comments are kept.
pub fn parse_pgn(s: &str) -> Result<Game, String> {
    let mut g = Game::default();
    let mut body = String::new();
    for l in s.lines() {
        let t = l.trim();
        if body.is_empty() && t.starts_with('[') && t.ends_with(']') {
            if let (Some(a), Some(b)) = (t.find('"'), t.rfind('"')) {
                if b > a {
                    g.tags.insert(t[1..a].trim().to_string(), t[a + 1..b].to_string());
                    continue;
                }
            }
        }
        if t.starts_with('%') {
            continue;
        }
        body.push_str(l);
        body.push('\n');
    }
    if let Some(v) = g.tags.get("Variant") {
        let v = v.to_lowercase();
        if v != "standard" && v != "from position" && !v.is_empty() && v != "chess" {
            return Err(format!("{v} games are not supported"));
        }
    }
    if let Some(f) = g.tags.get("FEN").cloned() {
        if parse_fen(&f).is_none() {
            return Err("the starting position is not valid".into());
        }
        g.fen = Some(f);
    }
    let mut p = g.start();
    let c: Vec<char> = body.chars().collect();
    let mut i = 0;
    let mut depth = 0;
    while i < c.len() {
        match c[i] {
            '{' => {
                let j = c[i..].iter().position(|&x| x == '}').map_or(c.len(), |k| i + k);
                if depth == 0 && !g.moves.is_empty() {
                    let com: String = c[i + 1..j].iter().collect();
                    if let Some(t) = clock(&com) {
                        g.clocks.resize(g.moves.len(), None);
                        *g.clocks.last_mut().unwrap() = Some(t);
                    }
                }
                i = j + 1;
            }
            ';' => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '(' => {
                depth += 1;
                i += 1;
            }
            ')' => {
                depth -= 1;
                i += 1;
            }
            '$' => {
                i += 1;
                while i < c.len() && c[i].is_ascii_digit() {
                    i += 1;
                }
            }
            x if x.is_whitespace() || x == '.' => i += 1,
            _ => {
                let a = i;
                while i < c.len() && !c[i].is_whitespace() && !"{}();$".contains(c[i]) && !(c[i] == '.' && i > a) {
                    i += 1;
                }
                if i == a {
                    i += 1;
                    continue;
                }
                if depth > 0 {
                    continue;
                }
                let mut tok: String = c[a..i].iter().collect();
                if tok.chars().all(|x| x.is_ascii_digit()) {
                    continue;
                }
                if matches!(tok.as_str(), "1-0" | "0-1" | "1/2-1/2" | "*") {
                    break;
                }
                tok = tok.trim_start_matches(|x: char| x.is_ascii_digit() && x != '0').to_string();
                let clean = tok.trim_end_matches(['!', '?', '+', '#']).replace("0-0-0", "O-O-O").replace("0-0", "O-O").replace("e.p", "");
                if clean.is_empty() {
                    continue;
                }
                let m = San::from_ascii(clean.as_bytes()).ok().and_then(|x| x.to_move(&p).ok()).or_else(|| from_uci(&p, &clean.to_lowercase()));
                let Some(m) = m else {
                    if g.moves.is_empty() {
                        return Err("no moves found in that text".into());
                    }
                    return Err(format!("could not read the move {tok} (move {})", p.fullmoves()));
                };
                g.moves.push(uci(m));
                p.play_unchecked(m);
            }
        }
    }
    if g.moves.is_empty() {
        return Err("no moves found in that text".into());
    }
    if g.clocks.iter().any(|x| x.is_some()) {
        g.clocks.resize(g.moves.len(), None);
    } else {
        g.clocks.clear();
    }
    Ok(g)
}

/// Seconds spent on each move, from the clocks and the time control ("600+5").
pub fn spent(g: &Game) -> Vec<Option<f32>> {
    if g.clocks.is_empty() {
        return vec![];
    }
    let tc = g.tag("TimeControl");
    if tc.contains('/') {
        return vec![];
    }
    let (base, inc) = tc.split_once('+').unwrap_or((tc, "0"));
    let (base, inc) = (base.parse::<f32>().unwrap_or(0.0), inc.parse::<f32>().unwrap_or(0.0));
    (0..g.clocks.len())
        .map(|i| {
            let before = if i >= 2 { g.clocks[i - 2]? } else if base > 0.0 { base } else { return None };
            let s = before + inc - g.clocks[i]?;
            Some(if i < 2 { s.max(0.0).min(base) } else { s.max(0.0) })
        })
        .collect()
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
const TCN: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!?{~}(^)[_]@#$,./&-*++=";

/// chess.com's compact move list.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn decode_tcn(s: &str) -> Vec<String> {
    let sq = |i: usize| format!("{}{}", (b'a' + (i % 8) as u8) as char, i / 8 + 1);
    let mut v = vec![];
    for c in s.as_bytes().chunks_exact(2) {
        let Some(a) = TCN.iter().position(|x| *x == c[0]) else { break };
        let Some(b) = TCN.iter().position(|x| *x == c[1]) else { break };
        if a > 63 {
            break;
        }
        if b > 63 {
            let k = (b - 64) / 3;
            let promo = ["q", "n", "r", "b"].get(k).copied().unwrap_or("q");
            let d = (b - 64) % 3;
            let to = (if a < 16 { a - 8 } else { a + 8 }) + d - 1;
            v.push(format!("{}{}{promo}", sq(a), sq(to)));
        } else {
            v.push(format!("{}{}", sq(a), sq(b)));
        }
    }
    v
}

/// A game as the list shows it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Row {
    pub id: i64,
    pub source: String,
    pub url: String,
    pub white: String,
    pub black: String,
    pub white_elo: Option<u32>,
    pub black_elo: Option<u32>,
    pub result: String,
    pub ending: String,
    pub tc: String,
    pub played: i64,
    pub eco: String,
    pub opening: String,
    pub plies: usize,
    /// "w", "b" or empty.
    pub you: String,
    pub reviewed: bool,
    pub summary: serde_json::Value,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pgn() {
        let g = parse_pgn("[White \"A\"]\n[TimeControl \"60+1\"]\n\n1. e4 {[%clk 0:00:59.5]} e5 {[%clk 0:00:58]} 2.Nf3 (2. f4 exf4 {x}) 2... Nc6 $1 3. Bb5 a6 4.Ba4 Nf6 5.0-0! Nxe4 1-0").unwrap();
        assert_eq!(g.moves.len(), 10);
        assert_eq!(g.moves[8], "e1g1");
        assert_eq!(g.clocks[0], Some(59.5));
        assert_eq!(spent(&g)[0], Some(1.5));
    }
    #[test]
    fn tcn() {
        let m = decode_tcn("mC5Qgv!Tbs0SlB9zcl8!iqzs");
        let l = Line::from_uci(&Chess::default(), &m);
        assert_eq!(l.len(), 12, "{m:?}");
    }
}
