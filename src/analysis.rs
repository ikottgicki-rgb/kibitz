//! What the engine and Maia say about one position. Everything the explanations use is in here,
//! so reviews can be written again without running the engine.

use crate::{
    board::*,
    engine::{Limits, PvLine, Score},
    os::{Maia, Worker},
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Position};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PosData {
    /// Best moves, from the side to move.
    pub lines: Vec<PvLine>,
    /// What the other side would do if the side to move passed. From the other side.
    pub threat: Option<PvLine>,
    /// What people of this rating play here, most likely first.
    pub human: Vec<(String, f32)>,
    /// The engine's view of likely human moves that are not among the best.
    pub natural: Vec<PvLine>,
}

#[derive(Clone, Copy, Debug)]
pub struct Depth {
    pub main: u64,
    pub threat: u64,
    pub natural: u64,
}

impl Depth {
    pub const QUICK: Depth = Depth { main: 120_000, threat: 40_000, natural: 25_000 };
    pub const NORMAL: Depth = Depth { main: 700_000, threat: 160_000, natural: 60_000 };
    pub const DEEP: Depth = Depth { main: 3_000_000, threat: 600_000, natural: 200_000 };
}

impl PosData {
    pub fn score(&self) -> Option<Score> {
        self.lines.first().map(|l| l.score)
    }
    /// The engine's line for a given first move, if it looked at it.
    pub fn line_for(&self, uci: &str) -> Option<&PvLine> {
        self.lines.iter().chain(&self.natural).find(|l| l.pv.first().is_some_and(|m| m == uci))
    }
    pub fn chance(&self, uci: &str) -> Option<f32> {
        if self.human.is_empty() {
            return None;
        }
        Some(self.human.iter().find(|h| h.0 == uci).map_or(0.0, |h| h.1))
    }
}

/// Look at one position.
pub async fn look(w: &mut Worker, maia: Option<&Maia>, p: &Chess, d: Depth, elo: u32) -> Result<PosData> {
    if p.legal_moves().is_empty() || p.is_insufficient_material() {
        return Ok(PosData::default());
    }
    let f = fen(p);
    let lines = w.search(&f, &Limits { nodes: d.main, multipv: 3, only: vec![] }).await?;
    let mut out = PosData { lines, ..Default::default() };
    if let Some(m) = maia {
        let all = m.moves(p, elo).await?;
        out.human = all.iter().take(8).filter(|x| x.1 >= 0.01).map(|(m, c)| (uci(*m), (c * 1000.0).round() / 1000.0)).collect();
        let only: Vec<String> = out.human.iter().filter(|h| h.1 >= 0.08).map(|h| h.0.clone()).filter(|u| out.lines.iter().all(|l| l.pv.first() != Some(u))).take(4).collect();
        if !only.is_empty() {
            out.natural = w.search(&f, &Limits { nodes: d.natural * only.len() as u64, multipv: only.len(), only }).await?;
        }
    }
    if let Some(q) = pass(p) {
        if !q.legal_moves().is_empty() {
            out.threat = w.search(&fen(&q), &Limits { nodes: d.threat, multipv: 1, only: vec![] }).await?.into_iter().next();
        }
    }
    for l in out.lines.iter_mut().chain(&mut out.natural).chain(&mut out.threat) {
        l.pv.truncate(16);
    }
    Ok(out)
}
