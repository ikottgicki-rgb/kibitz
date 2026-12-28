//! Checks the tactic names against Lichess puzzles, whose themes are known.
use crate::{board::*, tactics::{self, Motif}};
use shakmaty::Position;
use std::collections::BTreeMap;

fn accepts(m: Motif) -> &'static [&'static str] {
    match m {
        Motif::Hanging | Motif::Cheap | Motif::Outnumbered => &["hangingPiece"],
        Motif::PinnedGuard | Motif::Pin => &["pin"],
        Motif::Fork => &["fork"],
        Motif::Discovered => &["discoveredAttack"],
        Motif::DiscoveredCheck => &["discoveredAttack", "discoveredCheck", "doubleCheck"],
        Motif::DoubleCheck => &["doubleCheck"],
        Motif::Skewer => &["skewer"],
        Motif::Trapped => &["trappedPiece"],
        Motif::RemoveGuard => &["capturingDefender"],
        Motif::Deflection | Motif::Overload => &["deflection"],
        Motif::Attraction => &["attraction"],
        Motif::Promotion => &["promotion", "advancedPawn"],
        Motif::Intermezzo => &["intermezzo"],
        Motif::BackRank => &["backRankMate"],
        Motif::Smothered => &["smotheredMate"],
        Motif::MateThreat => &["quietMove"],
    }
}

pub fn puzzles(path: &str, n: usize, show: Option<&str>) {
    let txt = std::fs::read_to_string(path).unwrap();
    let (mut total, mut none) = (0, 0);
    let mut picked: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    let mut themes: BTreeMap<&str, (u32, u32, u32)> = BTreeMap::new();
    for line in txt.lines().skip(1).step_by(7).take(n) {
        let f: Vec<&str> = line.split(',').collect();
        let tags: Vec<&str> = f[7].split(' ').collect();
        let Some(p0) = parse_fen(f[1]) else { continue };
        let mv: Vec<&str> = f[2].split(' ').collect();
        let l0 = Line::from_uci(&p0, &mv);
        let l = l0.tail(1);
        total += 1;
        let us = l.pos[0].turn();
        let h = haul(&l, us, 20);
        let settle = if l.mates() { l.len() } else { h.ply };
        let mut found = tactics::all(&l, settle);
        found.sort_by_key(|t| -t.score);
        if l.mates() {
            if let (Some(m), text) = tactics::mate_pattern(l.last(), *l.mv.last().unwrap()) {
                found.push(tactics::Tactic { motif: m, ply: 0, targets: vec![], text, score: 0, aside: None });
            }
        }
        if found.is_empty() {
            none += 1;
        }
        let has = |m: Motif| accepts(m).iter().any(|t| tags.contains(t));
        if let Some(t) = found.first() {
            let e = picked.entry(format!("{:?}", t.motif)).or_default();
            e.1 += 1;
            if has(t.motif) { e.0 += 1 }
        }
        for t in ["hangingPiece", "fork", "pin", "skewer", "discoveredAttack", "doubleCheck", "trappedPiece", "capturingDefender", "deflection", "attraction", "promotion", "intermezzo", "backRankMate", "smotheredMate"] {
            if tags.contains(&t) {
                let e = themes.entry(t).or_default();
                e.2 += 1;
                if found.iter().any(|x| accepts(x.motif).contains(&t)) { e.0 += 1 }
                if !found.is_empty() { e.1 += 1 }
            }
        }
        if let Some(s) = show {
            let first = found.first().map(|t| format!("{:?}", t.motif)).unwrap_or("None".into());
            let miss = s.strip_prefix("miss:").is_some_and(|t| tags.contains(&t) && !found.iter().any(|x| accepts(x.motif).contains(&t)));
            let fp = s.strip_prefix("wrong:").is_some_and(|t| first == t && !found.first().is_some_and(|x| has(x.motif)));
            let none = s == "none" && found.is_empty();
            let any = s == first;
            if miss || fp || none || any {
                let mut sans = vec![];
                for k in 0..l.len() { sans.push(san(&l.pos[k], l.mv[k])) }
                println!("{} {}\n   {}  net {} @{}  [{}]", f[0], fen(&l.pos[0]), sans.join(" "), h.net, h.ply, f[7]);
                for t in found.iter().take(3) { println!("   {:?} {} : {}", t.motif, t.score, t.text) }
            }
        }
    }
    if show.is_none() {
        println!("{total} puzzles, {none} with no tactic named");
        println!("top pick agrees with the puzzle's own theme:");
        for (k, (a, b)) in picked { println!("  {k:<16} {a:>5}/{b:<5} {:.0}%", 100.0 * a as f64 / b as f64) }
        println!("theme found anywhere / something named / puzzles with it:");
        for (k, (a, s, b)) in themes { println!("  {k:<18} {a:>5} {s:>5} {b:>5} {:.0}%", 100.0 * a as f64 / b as f64) }
    }
}
