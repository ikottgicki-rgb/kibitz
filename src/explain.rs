//! Turns engine output into a verdict, a reason and the lines that prove it.

use crate::{
    analysis::PosData,
    board::*,
    contrast,
    engine::{PvLine, Score},
    ideas::{self, believable, first_prize, holds, ideas, phrase, sq, undeveloped, Try},
    tactics::{self, list, the, Motif, Tactic},
};
use serde::{Deserialize, Serialize};
use shakmaty::{attacks, Chess, Color, Move, Position, Role, Square};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Class {
    Brilliant,
    Great,
    Tricky,
    Best,
    Excellent,
    Good,
    Book,
    Forced,
    Inaccuracy,
    Mistake,
    Miss,
    Blunder,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Extra {
    /// The position after the move that should have been played.
    pub best: Option<PosData>,
    /// Captures that look possible but fail, or that a sacrifice invites.
    #[serde(default)]
    pub why: Vec<WhyNot>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WhyNot {
    /// Moves from the position before the move, ending with the tempting capture.
    pub moves: Vec<String>,
    /// Best play after it, from the side that answers.
    pub line: PvLine,
    /// The next best tries.
    #[serde(default)]
    pub more: Vec<PvLine>,
    /// What the last of the moves threatens.
    #[serde(default)]
    pub threat: Option<PvLine>,
}

impl WhyNot {
    pub fn threat_of(&self) -> Option<&PvLine> {
        self.threat.as_ref()
    }
}

impl Extra {
    /// Files an answer away under the moves that led to it.
    pub fn put(&mut self, path: Vec<String>, d: PosData) {
        if path.len() == 1 {
            self.best = Some(d);
        } else {
            let (mut l, threat) = (d.lines.into_iter(), d.threat);
            if let Some(line) = l.next() {
                self.why.push(WhyNot { moves: path, line, more: l.collect(), threat });
            }
        }
    }
    fn after(&self, path: &[String]) -> Option<&WhyNot> {
        self.why.iter().find(|w| w.moves.len() == path.len() + 1 && w.moves.starts_with(path))
    }
}

/// A capture on `a` that wins material at first sight.
pub fn tempting(z: &Chess, a: Square) -> Option<Move> {
    z.legal_moves().iter().copied().filter(|x| x.is_capture() && x.to() == a).map(|x| (capture_gain(z, x), -val(x.role()), x)).filter(|x| x.0 >= 2).max_by_key(|x| (x.0, x.1)).map(|x| x.2)
}

#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub uci: String,
    pub san: String,
    pub say: String,
    /// Squares to light up after the move.
    pub hot: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Show {
    pub kind: &'static str,
    pub label: String,
    pub fen: String,
    pub steps: Vec<Step>,
    /// What it comes to.
    pub end: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Arrow {
    pub from: String,
    pub to: String,
    pub kind: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct Note {
    pub ply: usize,
    pub uci: String,
    pub san: String,
    pub class: Class,
    pub head: String,
    /// What happens, and why.
    pub text: Vec<String>,
    /// What the better move does.
    pub better: Option<String>,
    /// How many play it, how long it took.
    pub aside: Vec<String>,
    pub shows: Vec<Show>,
    pub arrows: Vec<Arrow>,
    pub hot: Vec<String>,
    pub tags: Vec<String>,
    /// After the move, for White.
    pub cp: i32,
    pub mate: Option<i32>,
    pub win: f64,
    pub loss: f64,
    pub best: Option<String>,
    pub best_uci: Option<String>,
    pub chance: Option<f32>,
    pub spent: Option<f32>,
}

pub struct Input<'a> {
    pub line: &'a Line,
    pub i: usize,
    /// Data for the position two back, one back (before the opponent's move), here and after.
    pub before: Option<&'a PosData>,
    pub dp: &'a PosData,
    pub dq: &'a PosData,
    pub extra: &'a Extra,
    pub you: Option<Color>,
    pub elo: u32,
    pub book: Option<&'a str>,
    pub spent: Option<f32>,
    pub clock: Option<f32>,
}

/// "you" for the person whose game it is, the colour for the other side.
pub struct Voice {
    pub you: Option<Color>,
}

impl Voice {
    pub fn me(&self, c: Color) -> bool {
        self.you == Some(c)
    }
    pub fn who(&self, c: Color) -> &'static str {
        if self.me(c) { "you" } else { c.fold_wb("White", "Black") }
    }
    pub fn cap(&self, c: Color) -> &'static str {
        if self.me(c) { "You" } else { c.fold_wb("White", "Black") }
    }
    pub fn whose(&self, c: Color) -> &'static str {
        if self.me(c) { "your" } else { c.fold_wb("White's", "Black's") }
    }
    pub fn verb(&self, c: Color, plain: &str, third: &str) -> String {
        format!("{} {}", self.who(c), if self.me(c) { plain } else { third })
    }
    pub fn verb_cap(&self, c: Color, plain: &str, third: &str) -> String {
        format!("{} {}", self.cap(c), if self.me(c) { plain } else { third })
    }
}

pub fn upper(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(x) => x.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn state(w: f64) -> &'static str {
    match w {
        x if x >= 88.0 => "winning",
        x if x >= 70.0 => "clearly better",
        x if x >= 57.0 => "slightly better",
        x if x > 43.0 => "about even",
        x if x > 30.0 => "slightly worse",
        x if x > 12.0 => "clearly worse",
        _ => "losing",
    }
}

/// "You were clearly better. Now it's about even."
fn shift(wb: f64, wa: f64, us: Color, v: &Voice) -> String {
    let (a, b) = (state(wa), state(wb));
    if b != "about even" && a != "about even" && (wb > 50.0) == (wa > 50.0) {
        let is = if v.me(us) { "are" } else { "is" };
        return if b == "winning" && a == "clearly better" { format!("{} {is} still clearly better, but no longer winning.", v.cap(us)) } else { format!("{} {b} and {is} now {}{a}.", v.verb_cap(us, "were", "was"), if wa > 50.0 { "only " } else { "" }) };
    }
    if b != "about even" && a != "about even" {
        return format!("{} {b} but {} now {a}.", v.verb_cap(us, "were", "was"), if v.me(us) { "are" } else { "is" });
    }
    let before = if state(wb) == "about even" { "It was about even".to_string() } else { format!("{} {}", v.verb_cap(us, "were", "was"), state(wb)) };
    let after = if state(wa) == "about even" { "it's about even".to_string() } else { format!("{} {}", v.verb(us, "are", "is"), state(wa)).replace("you are", "you're") };
    format!("{before}, but now {after}.")
}

/// "Qxg7# is mate, and the pawn on {h6} protects the queen."
fn is_mate(first: &str, how: &str) -> String {
    match how.strip_prefix("mate with the ") {
        Some(r) => match r.split_once(", protected by ") {
            Some((what, by)) => format!("{first} is mate, and {by} protects the {}.", what.split(' ').next().unwrap_or("piece")),
            None => format!("{first} is mate."),
        },
        None => format!("{first} is {how}."),
    }
}

/// "Black's rook gets the open c-file" as something still to come.
fn soon(t: &str) -> String {
    for (a, b) in [("gets", "get"), ("keep", ""), ("keeps", ""), ("get", "get"), ("has", "have"), ("have", "have"), ("is", "be"), ("are", "be")] {
        if let Some((x, y)) = t.split_once(&format!(" {a} ")).filter(|x| x.0.len() < 60) {
            return if b.is_empty() { t.to_string() } else { format!("{x} will soon {b} {y}") };
        }
    }
    format!("soon {t}")
}

fn forces(first: &str, how: &str) -> String {
    if how.starts_with("mate") { format!("{first} forces mate, and {}.", mate_end(how)) } else { format!("{first} forces a {how}.") }
}

/// How a longer mate ends: "the queen finishes it on {g7}".
fn mate_end(how: &str) -> String {
    match how.strip_prefix("mate with the ") {
        Some(r) => {
            let r = r.split(", protected by ").next().unwrap_or(r);
            let (what, at) = r.split_once(" on ").unwrap_or((r, ""));
            if at.is_empty() { format!("the {what} finishes it") } else { format!("the {what} finishes it on {at}") }
        }
        None => format!("it ends in {}{how}", if how.starts_with("mate") { "" } else { "a " }),
    }
}

/// "Misses a chance to win a bishop", without what it would have cost.
fn misses(prize: &str) -> String {
    format!("Misses a chance to win {}", prize.split(" for ").next().unwrap_or(prize))
}

fn invert(h: &Haul) -> Haul {
    Haul { ply: h.ply, net: -h.net, won: h.lost.clone(), lost: h.won.clone(), promoted: h.promoted_opp, promoted_opp: h.promoted }
}

/// Moves joined for a sentence: "«Qd5+» «Kf8»".
fn moves(l: &Line, a: usize, b: usize) -> String {
    (a..b.min(l.len())).map(|k| mv(&l.pos[k], l.mv[k])).collect::<Vec<_>>().join(" ")
}

pub struct Sac {
    pub sq: Square,
    pub role: Role,
    pub take: Move,
    pub cost: i32,
}

/// Does the move leave a piece to be taken for real?
pub fn sacrifice(p: &Chess, m: Move, q: &Chess) -> Option<Sac> {
    let us = p.turn();
    let gave = m.capture().map_or(0, val);
    let mut best: Option<Sac> = None;
    for x in q.legal_moves() {
        let Some(r) = x.capture() else { continue };
        if val(r) < 3 {
            continue;
        }
        let s = victim_sq(x).unwrap();
        let cost = capture_gain(q, x) - gave;
        if cost >= 2 && best.as_ref().is_none_or(|b| cost > b.cost || (cost == b.cost && val(x.role()) < val(q.board().role_at(orig(b.take)).unwrap()))) {
            best = Some(Sac { sq: s, role: r, take: x, cost });
        }
    }
    let b = best?;
    // It hung already, and the check left no time for it.
    if p.is_check() && b.sq != dest(m) && p.board().attacks_from(orig(b.take)).contains(b.sq) {
        return None;
    }
    // Not a choice if everything lost the piece anyway.
    if b.sq != dest(m) && en_prise(p, us).iter().any(|x| x.0 == b.sq) {
        let avoidable = p.legal_moves().iter().any(|&x| {
            let z = play(p, x);
            z.legal_moves().iter().filter(|y| y.is_capture()).all(|&y| capture_gain(&z, y) <= b.cost - 2)
        });
        if !avoidable {
            return None;
        }
    }
    Some(b)
}

pub struct Trap {
    pub reply: Move,
    pub chance: f32,
    /// Winning chances gained if the other side falls for it.
    pub gain: f64,
    pub line: Line,
    pub mate: Option<i32>,
    pub haul: Haul,
    pub bait: bool,
}

/// A natural reply that goes wrong because of this move.
pub fn trap(p: &Chess, m: Move, q: &Chess, dq: &PosData, us_now: f64) -> Option<Trap> {
    if q.legal_moves().len() < 4 || q.is_check() && q.legal_moves().len() < 5 {
        return None;
    }
    let us = p.turn();
    let mut best: Option<Trap> = None;
    for (u, chance) in &dq.human {
        if *chance < 0.14 {
            continue;
        }
        let Some(l) = dq.line_for(u) else { continue };
        let after = 100.0 - l.score.win();
        let gain = after - us_now;
        if gain < 14.0 || after < 52.0 {
            continue;
        }
        let line = Line::from_uci(q, &l.pv);
        if line.len() < 2 {
            continue;
        }
        let r = line.mv[0];
        // The point has to come from the move played, not from a weakness that was there already.
        let bait = r.is_capture() && (r.to() == dest(m) || !p.legal_moves().is_empty() && {
            let could_before = pass(p).is_some_and(|z| z.legal_moves().iter().any(|&x| uci(x) == uci(r) && capture_gain(&z, x) >= capture_gain(q, r)));
            !could_before
        });
        let punish = line.mv[1];
        let hidden = dq.threat.as_ref().is_some_and(|t| t.pv.first() == Some(&uci(punish))) && (orig(punish) == dest(m) || !p.legal_moves().iter().any(|&x| uci(x) == uci(punish)));
        if !bait && !hidden {
            continue;
        }
        let mate = l.score.mate().map(|n| -n).filter(|&n| n > 0);
        let mut h = haul(&unforced(&line, !us, false), us, 9);
        if h.net < 1 {
            h = haul(&line, us, 9);
        }
        if mate.is_none() && h.net < 1 {
            continue;
        }
        let t = Trap { reply: r, chance: *chance, gain, line, mate, haul: h, bait };
        if best.as_ref().is_none_or(|b| t.chance as f64 * t.gain > b.chance as f64 * b.gain) {
            best = Some(t);
        }
    }
    best.filter(|t| t.chance as f64 * t.gain >= 5.0)
}

pub fn one_in(c: f32) -> String {
    let c = c as f64;
    match c {
        x if x >= 0.6 => "most players".into(),
        x if x >= 0.42 => "about half the players".into(),
        x if x >= 0.29 => "about 1 in 3 players".into(),
        x if x >= 0.22 => "about 1 in 4 players".into(),
        x if x >= 0.01 => format!("about 1 in {} players", (1.0 / x).round()),
        _ => "fewer than 1 in 100 players".into(),
    }
}

/// Words for a line, move by move.
pub fn steps(l: &Line, t: Option<&Tactic>, v: &Voice, before: Option<&Chess>) -> Vec<Step> {
    // Where the move before this line took something, so taking there is taking back.
    let just_took = before.and_then(|p| {
        let (w, z) = (p.turn(), &l.pos[0]);
        (p.board().by_color(!w) & z.board().by_color(w)).into_iter().next().filter(|_| z.turn() != w)
    });
    let mut out: Vec<Step> = vec![];
    let gain = balance(l.last(), l.pos[0].turn()) - balance(&l.pos[0], l.pos[0].turn());
    for k in 0..l.len() {
        let (p, q, m) = (&l.pos[k], &l.pos[k + 1], l.mv[k]);
        let (pb, qb) = (p.board(), q.board());
        let us = p.turn();
        let a = dest(m);
        let mut hot = vec![];
        let only = p.legal_moves().len() == 1;
        let say = if q.is_checkmate() {
            hot.push(qb.king_of(!us).unwrap());
            upper(&tactics::mate_pattern(q, m).1)
        } else if let Some(t) = t.filter(|t| t.ply == k) {
            hot.extend(t.targets.iter().copied().filter(|&s| s != a && qb.piece_at(s).is_some()));
            upper(&t.text)
        } else if let Some(r) = m.capture() {
            let back = if k > 0 { l.mv[k - 1].is_capture() && dest(l.mv[k - 1]) == m.to() } else { just_took == Some(m.to()) };
            let what = role_name(r);
            if only {
                format!("Forced: {} to take the {what}", v.verb(us, "have", "has"))
            } else if matches!(m, Move::EnPassant { .. }) {
                "Takes the pawn en passant".into()
            } else if back {
                format!("Takes back on {}", sq(m.to()))
            } else {
                let ahead = if k % 2 == 0 { gain } else { -gain };
                let kept = k + 1 >= l.len() || !(l.mv[k + 1].is_capture() && dest(l.mv[k + 1]) == m.to());
                let free = kept && capture_gain(p, m) >= val(r) && val(r) >= 3 && ahead > 0;
                let ck = if q.is_check() { " with check" } else { "" };
                format!("{} the {what}{ck}", if free { "Wins" } else { "Takes" })
            }
        } else if m.is_promotion() {
            format!("Promotes to a {}", role_name(m.promotion().unwrap()))
        } else if m.is_castle() {
            "Castles".into()
        } else if only && p.is_check() {
            "The only legal move".into()
        } else if p.is_check() {
            if m.role() == Role::King { "The king has to move".into() } else { format!("Blocks with the {}", role_name(m.role())) }
        } else {
            let hits: Vec<Square> = (qb.attacks_from(a) & qb.by_color(!us) & !pb.attacks_from(orig(m)))
                .into_iter()
                .filter(|&s| qb.role_at(s).is_some_and(|r| r != Role::King && (val(r) > val(m.role()) || val(r) >= 3 && attackers(qb, s, !us).is_empty())))
                .collect();
            let mate1 = pass(q).is_some_and(|z| z.legal_moves().iter().any(|&x| play(&z, x).is_checkmate()));
            hot.extend(&hits);
            let names = list(&hits.iter().map(|&s| the(qb, s)).collect::<Vec<_>>());
            match (q.is_check(), hits.is_empty(), mate1) {
                (true, true, _) => "Check".into(),
                (true, false, _) => format!("Check, and it attacks {names}"),
                (false, false, true) => format!("Attacks {names} and threatens mate"),
                (false, true, true) => "Threatens mate".into(),
                (false, false, false) => format!("Attacks {names}"),
                _ => {
                    let was_hit = k > 0 && !attackers(pb, orig(m), !us).is_empty() && exchange_against(p, orig(m)) > 0;
                    if was_hit {
                        format!("The {} has to move", role_name(m.role()))
                    } else if m.role() == Role::Pawn && is_passed(qb, a, us) && rel_rank(a, us) >= 5 {
                        "The passed pawn runs".into()
                    } else {
                        String::new()
                    }
                }
            }
        };
        hot.retain(|&s| s != a);
        out.push(Step { uci: uci(m), san: san(p, m), say, hot: hot.iter().map(|s| s.to_string()).collect() });
    }
    out
}

fn exchange_against(p: &Chess, s: Square) -> i32 {
    pass(p).map_or(0, |z| exchange(&z, s))
}

/// Everything taken between a position and the end of a line, for the side to move in the line.
fn swap(l: &Line, start: &Chess) -> Haul {
    let q = l.last();
    let w = l.pos[0].turn();
    let d = balance(q, w) - balance(start, w);
    let mut full = Haul { ply: l.len(), net: d, ..Default::default() };
    // What the move leading here took counts too.
    for r in [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen] {
        let n = |p: &Chess, c: Color| (p.board().by_color(c) & p.board().by_role(r)).count();
        for (c, list) in [(w, &mut full.lost), (!w, &mut full.won)] {
            for _ in n(&l.pos[0], c)..n(start, c) {
                list.push(r);
            }
        }
    }
    tally(l, l.len(), w, &mut full);
    full
}

/// How far a side is ahead: by name when it is plain, in points when it is mixed.
fn edge(p: &Chess, c: Color) -> String {
    let b = p.board();
    let n = |c: Color, r: Role| (b.by_color(c) & b.by_role(r)).count() as i32;
    let d: Vec<(Role, i32)> = [Role::Queen, Role::Rook, Role::Bishop, Role::Knight, Role::Pawn].iter().map(|&r| (r, n(c, r) - n(!c, r))).collect();
    let more: Vec<Role> = d.iter().flat_map(|&(r, k)| vec![r; k.max(0) as usize]).collect();
    if d.iter().all(|x| x.1 >= 0) && more.len() <= 3 && !more.is_empty() { name_pieces(&more, false) } else { format!("{} point{}", balance(p, c), if balance(p, c) == 1 { "" } else { "s" }) }
}

/// The result of a line in one sentence.
/// `fair` is White's winning chance, so that a material gain in a lost position is not sold as a success.
pub fn outcome(l: &Line, v: &Voice, from: Option<&Chess>, fair: Option<f64>) -> String {
    let q = l.last();
    if q.is_checkmate() {
        let w = !q.turn();
        return format!("Checkmate. {} {}.", v.cap(w), if v.me(w) { "win" } else { "wins" });
    }
    if q.is_stalemate() {
        return "Stalemate: a draw.".into();
    }
    // Something is still hanging, so there is nothing to add up yet.
    if !q.is_check() && !quiet(q) {
        return String::new();
    }
    let w = l.pos[0].turn();
    let full = swap(l, from.unwrap_or(&l.pos[0]));
    let d = full.net;
    let (side, h) = if d >= 0 { (w, full) } else { (!w, invert(&full)) };
    if d == 0 {
        return if l.mv.iter().any(|m| m.is_capture()) { "The trades come out even.".into() } else { String::new() };
    }
    let total = balance(q, side);
    let tail = if total == h.net { String::new() } else if total > 0 { format!(" and {} now {} ahead", if v.me(side) { "are" } else { "is" }, edge(q, side)) } else if total == 0 { ", and the material is even again".into() } else { format!(" but {} still {} behind", if v.me(side) { "are" } else { "is" }, edge(q, !side)) };
    let but = match fair.map(|x| side.fold_wb(x, 100.0 - x)) {
        Some(x) if (42.0..60.0).contains(&x) && total >= 3 => " The position is still about even.".into(),
        Some(x) if x < 42.0 && total > 0 => format!(" The position still favours {}.", v.who(!side)),
        _ => String::new(),
    };
    format!("{} {}{tail}.{but}", v.verb_cap(side, "win", "wins"), name_haul(&h))
}

fn show(kind: &'static str, label: String, l: &Line, t: Option<&Tactic>, v: &Voice, from: Option<&Chess>) -> Option<Show> {
    if l.is_empty() {
        return None;
    }
    Some(Show { kind, label, fen: fen(&l.pos[0]), steps: steps(l, t, v, from), end: outcome(l, v, from, None) })
}

/// How a losing move made the punishment possible.
fn cause(p: &Chess, m: Move, q: &Chess, dp: &PosData, l: &Line, settle: usize, t: Option<&Tactic>, best: Option<(Move, &Chess)>, v: &Voice) -> Option<(&'static str, String)> {
    let us = p.turn();
    let them = !us;
    let (pb, qb) = (p.board(), q.board());
    let (o, a) = (orig(m), dest(m));
    let piece = role_name(m.role());
    let r = *l.mv.first()?;
    let prize = first_prize(l, settle.max(1));
    // It was already on the board before the move.
    if let Some(z) = pass(p) {
        if let Some(th) = &dp.threat {
            let tl = Line::from_uci(&z, &th.pv);
            let sharp = r.is_capture() || r.is_promotion() || play(q, r).is_check() || t.is_some_and(|t| t.ply == 0) || r.role() == Role::Pawn && rel_rank(dest(r), them) >= 6;
            // A quiet check that only pays off later, and that is still there after the better move.
            let slow = !t.is_some_and(|t| t.ply == 0) && !r.is_capture() && r.role() != Role::Pawn && settle > 4 && !th.score.mate().is_some_and(|n| n > 0) && best.is_some_and(|(_, bq)| bq.legal_moves().iter().any(|&x| uci(x) == uci(r)));
            if sharp && !slow && tl.mv.first().is_some_and(|x| uci(*x) == uci(r) && san(&z, *x) == san(q, r)) && (haul(&tl, them, 8).net >= 1 || th.score.mate().is_some_and(|n| n > 0)) {
                return Some(("ignored_threat", format!("{} threatening {}, and this doesn't stop it", v.verb(them, "were", "was"), mv(q, r))));
            }
        }
    }
    // Would the better move leave this square, or this piece, just as unguarded?
    let same_hole = |s: Square| best.is_some_and(|(b, bq)| !bq.board().attacks_from(dest(b)).contains(s) && dest(b) != s && attackers(bq.board(), s, us).count() <= attackers(qb, s, us).count());
    let first_hit = victim_sq(r).filter(|_| capture_gain(q, r) > 0);
    if first_hit == Some(a) {
        let by = the(qb, orig(r));
        if m.capture().is_some_and(|got| val(got) >= val(m.role())) {
            // an even swap: the point lies elsewhere
        } else if let Some(got) = m.capture() {
            let d = attackers(pb, m.to(), them);
            if !d.is_empty() {
                return Some(("bad_capture", format!("that {} was protected by {by}, so taking it costs the {piece}", role_name(got))));
            }
        }
        if m.capture().is_none_or(|got| val(got) < val(m.role())) {
            let check = l.pos[1].is_check();
            // The one behind counts as well: a queen that looks through her own bishop.
            let through = qb.attacks_to(a, them, qb.occupied() & !shakmaty::Bitboard::from_square(orig(r)));
            let (n, d) = ((through | shakmaty::Bitboard::from_square(orig(r))).count(), attackers(qb, a, us).count());
            let tail = if check { " with check".to_string() } else if d > 0 && n > d && val(r.role()) >= val(m.role()) { format!(", which is attacked {} but protected only {}", tactics::times(n), tactics::times(d)) } else { String::new() };
            return Some(("en_prise", format!("{by} can {}take {}{tail}", if check || d > 0 { "" } else { "just " }, the(qb, a))));
        }
    }
    let loose = || {
        let was = en_prise(p, us);
        en_prise(q, us).into_iter().map(|x| x.0).find(|&s| s != a && !was.iter().any(|w| w.0 == s))
    };
    if let Some(x) = prize.or(first_hit).or_else(loose) {
        // A pawn takes no matter how well the piece is protected.
        let by_pawn = l.mv.iter().step_by(2).take(3).find(|y| victim_sq(**y) == Some(x)).is_some_and(|y| y.role() == Role::Pawn);
        if x != a && !by_pawn && !same_hole(x) && pb.role_at(x) == qb.role_at(x) && pb.color_at(x) == Some(us) {
            let was = pb.attacks_from(o).contains(x);
            let is = qb.attacks_from(a).contains(x);
            let fled = m.role() != Role::Pawn && attackers(pb, o, them).into_iter().any(|s| val(pb.role_at(s).unwrap()) < val(m.role())) && !best.is_some_and(|(b, _)| orig(b) == o);
            if was && !is && !fled && m.role() != Role::King {
                let alone = attackers(pb, x, us).count() == 1;
                return Some(("left_guard", if alone { format!("{} was the only thing protecting {}", the(pb, o), the(pb, x)) } else { format!("{} was needed to protect {}", the(pb, o), the(pb, x)) }));
            }
            // Own piece now stands between the guard and what it guarded.
            for g in pb.by_color(us) & pb.sliders() {
                if g != o && pb.attacks_from(g).contains(x) && !qb.attacks_from(g).contains(x) && attacks::between(g, x).contains(a) {
                    return Some(("blocked_guard", format!("the {piece} is now in the way, so {} no longer protects {}", the(qb, g), the(qb, x))));
                }
            }
        }
        // The move opened a line for one of their pieces.
        for s in qb.by_color(them) & qb.sliders() {
            if qb.attacks_from(s).contains(x) && !pb.attacks_from(s).contains(x) && attacks::between(s, x).contains(o) && x != a {
                return Some(("opened_line", format!("with the {piece} gone, {} can reach {}", the(qb, s), the(qb, x))));
            }
        }
    }
    // A piece under attack had to go anyway.
    let fled = m.role() != Role::Pawn && attackers(pb, o, them).into_iter().any(|s| val(pb.role_at(s).unwrap()) < val(m.role())) && !best.is_some_and(|(b, _)| orig(b) == o);
    // Nothing falls yet, but the reply goes straight for what was left behind.
    let ra = dest(r);
    let after = &l.pos[1];
    for x in after.board().attacks_from(ra) & after.board().by_color(us) & !after.board().kings() {
        if x != a && !(after.is_check() && val(after.board().role_at(x).unwrap()) < 3) && !fled && pb.attacks_from(o).contains(x) && !qb.attacks_from(a).contains(x) && attackers(pb, x, us).count() == 1 && attackers(qb, x, us).is_empty() && !qb.attacks_from(orig(r)).contains(x) && !same_hole(x) {
            return Some(("left_guard", format!("{} was the only thing protecting {}, and now {} goes after the {}", the(pb, o), the(pb, x), mv(q, r), role_name(pb.role_at(x).unwrap()))));
        }
    }
    // The move blocks a pin of its own.
    if let Some(z) = pins(pb, them).into_iter().find(|z| z.pinner != o && z.pinned == orig(r) && attacks::between(z.pinner, z.pinned).contains(a)) {
        return Some(("released_pin", format!("the {piece} blocks the pin on {}, so {} can now play {}", the(qb, z.pinned), v.who(q.turn()), mv(q, r))));
    }
    // The move let go of a pin.
    if let Some(z) = pins(pb, them).into_iter().find(|z| z.pinner == o && z.pinned == orig(r) && !pins(qb, them).iter().any(|y| y.pinned == z.pinned)) {
        if best.is_none_or(|(_, bq)| pins(bq.board(), them).iter().any(|y| y.pinned == z.pinned)) {
            return Some(("released_pin", format!("the {piece} was pinning {} to {}, and without the pin {} can play {}", the(pb, z.pinned), the(pb, z.behind), v.who(q.turn()), mv(q, r))));
        }
    }
    // Pinned or uncovered king.
    if let Some(k) = qb.king_of(us) {
        for s in qb.by_color(them) & qb.sliders() {
            if attacks::between(s, k).contains(o) && !attacks::between(s, k).contains(a) && s != a && (qb.attacks_from(s) & !pb.attacks_from(s) & attacks::ray(s, k)).any() {
                return Some(("opened_king", format!("with the {piece} gone, {} has a clear line to the king", the(qb, s))));
            }
        }
    }
    // Could they have gone there already?
    let free = |y: Move| pass(p).is_some_and(|z| z.legal_moves().iter().any(|&x| uci(x) == uci(y) && exchange(&play(&z, x), dest(x)) <= 0));
    // The square they needed was covered.
    let rd = dest(r);
    if pb.attacks_from(o).contains(rd) && !qb.attacks_from(a).contains(rd) && rd != o && rd != a && m.role() != Role::King && !fled && !same_hole(rd) && !free(r) && {
        let z = &l.pos[1];
        z.is_check() || (z.board().attacks_from(rd) & z.board().by_color(us)).into_iter().any(|s| val(z.board().role_at(s).unwrap()) > val(r.role()) || attackers(z.board(), s, us).is_empty())
    } {
        let whose = if v.me(them) { "your".to_string() } else { format!("{}'s", v.who(them)) };
        return Some(("left_square", format!("{} was keeping {whose} {} out of {}", the(pb, o), role_name(r.role()), sq(rd))));
    }
    for k in (2..l.len().min(5)).step_by(2) {
        let (y, z) = (l.mv[k], &l.pos[k + 1]);
        let t = dest(y);
        let sharp = z.is_check() || (z.board().attacks_from(t) & z.board().by_color(us)).into_iter().any(|s| val(z.board().role_at(s).unwrap()) > val(y.role()));
        if sharp && !y.is_capture() && m.role() != Role::King && t != o && t != a && pb.attacks_from(o).contains(t) && !qb.attacks_from(a).contains(t) && attackers(qb, t, us).is_empty() && !same_hole(t) && !free(y) {
            return Some(("left_square", format!("{} was guarding {}, and now nothing stops {}", the(pb, o), sq(t), mv(&l.pos[k], y))));
        }
    }
    if rd == o && !r.is_capture() {
        return Some(("vacated", format!("the {piece} leaves {}, which is exactly where the {} wants to go", sq(o), role_name(r.role()))));
    }
    if let Some(t) = t {
        if t.motif == Motif::Trapped {
            let x = t.targets[0];
            if x != a && qb.color_at(x) == Some(us) && pb.attacks_from(x).contains(a) {
                return Some(("shut_in", format!("the {piece} takes the last escape square from {}", the(qb, x))));
            }
            if x == a {
                return Some(("walked_in", format!("the {piece} gets stuck on {}", sq(a))));
            }
        }
        if matches!(t.motif, Motif::Fork | Motif::Skewer | Motif::Pin | Motif::Discovered) && t.ply == 0 && t.targets.contains(&a) {
            let other: Vec<String> = t.targets.iter().filter(|&&s| s != a).map(|&s| the(qb, s)).collect();
            if !other.is_empty() {
                let k = match t.motif {
                    Motif::Fork => format!("one {} move now hits", role_name(r.role())),
                    _ => String::new(),
                };
                let all = list(&[vec![the(qb, a)], other].concat());
                return Some(("lined_up", if t.motif == Motif::Fork { format!("{k} {all}") } else { format!("{all} are now on the same line") }));
            }
        }
    }
    if m.role() == Role::King && first_hit.is_none() && r.is_capture() {
        return None;
    }
    None
}

/// The capture in a line that brings in the biggest part of the prize.
fn falls(l: &Line, settle: usize, prize: &str) -> Option<usize> {
    let won = prize.split(" for ").next().unwrap_or(prize);
    (0..l.len().min(settle)).step_by(2).filter(|&k| l.mv[k].capture().is_some_and(|r| won.contains(role_name(r)))).max_by_key(|&k| val(l.mv[k].capture().unwrap()))
}

/// The tactic told as a sentence about the reply that carries it out.
fn story(l: &Line, t: Option<&Tactic>, settle: usize, prize: &str, who: Color, said: bool, v: &Voice) -> String {
    // Taking back in the middle of a trade is not the point of a line.
    let back = |t: &Tactic| t.ply > 0 && l.mv[t.ply].is_capture() && l.mv[t.ply - 1].is_capture() && l.mv[t.ply].to() == dest(l.mv[t.ply - 1]) && matches!(t.motif, Motif::Hanging | Motif::Outnumbered | Motif::Cheap);
    match t.filter(|t| !back(t) || t.ply == 2 && l.mv[1].capture().is_some_and(|r| val(r) < val(l.mv[1].role()))) {
        Some(t) if t.ply == 0 => {
            let m = mv(&l.pos[0], l.mv[0]);
            let first = l.mv[0].capture().map(role_name);
            match t.motif {
                Motif::Hanging | Motif::Cheap | Motif::Outnumbered | Motif::PinnedGuard => match first {
                    // A bishop is taken, but in the end it comes to a pawn.
                    Some(r) if settle > 2 && !prize.contains(r) && !prize.contains(" for ") => {
                        format!("{m} {}. When the trades are over, {} won {prize}.", t.text, v.verb(who, "have", "has"))
                    }
                    _ => format!("{m} {}.", t.text),
                },
                _ if said => format!("{m} {}.", t.text),
                _ => format!("{m} {}, and that wins {prize}.", t.text),
            }
        }
        // The attacked piece has nowhere to go and sells itself.
        Some(t) if t.ply == 2 && l.len() > 2 && !l.mv[0].is_capture() && l.mv[1].role() != Role::King && l.mv[1].capture().is_some_and(|r| val(r) < val(l.mv[1].role())) && l.mv[1].is_capture() && l.mv[2].capture().is_some_and(|r| val(r) >= 3) && dest(l.mv[2]) == dest(l.mv[1]) && l.pos[1].board().attacks_from(dest(l.mv[0])).contains(orig(l.mv[1])) => {
            format!(
                "{} attacks {}, which has nowhere good to go. The best it can do is take {} with {}.",
                mv(&l.pos[0], l.mv[0]),
                the(l.pos[1].board(), orig(l.mv[1])),
                if val(l.mv[1].capture().unwrap()) >= 3 { format!("a {}", role_name(l.mv[1].capture().unwrap())) } else { "a pawn".into() },
                mv(&l.pos[1], l.mv[1])
            )
        }
        Some(t) => {
            if t.ply > 2 {
                return format!("{} with {}, and a few moves later {} {}.", v.verb_cap(who, "start", "starts"), mv(&l.pos[0], l.mv[0]), mv(&l.pos[t.ply], l.mv[t.ply]), t.text);
            }
            let lead = moves(l, 0, t.ply);
            format!("After {lead}, {} {}.", mv(&l.pos[t.ply], l.mv[t.ply]), t.text)
        }
        None => {
            // Where it falls says more than that it falls.
            if let Some(k) = falls(l, settle, prize).filter(|&k| k > 0 || settle > 1) {
                let y = mv(&l.pos[k], l.mv[k]);
                let what = the(l.pos[k].board(), victim_sq(l.mv[k]).unwrap());
                return match k {
                    0 => format!("{y} takes {what}. When the trades are over, {} won {prize}.", v.verb(who, "have", "has")),
                    2 => format!("After {}, {y} takes {what}.", moves(l, 0, 2)),
                    _ => format!("{} with {}, and a few moves later {y} takes {what}.", v.verb_cap(who, "start", "starts"), mv(&l.pos[0], l.mv[0])),
                };
            }
            if settle <= 5 {
                format!("{}.", ideas::wins(&mv(&l.pos[0], l.mv[0]), prize, settle))
            } else {
                format!("{} with {} and, within {} moves, {} {prize}.", v.verb_cap(who, "start", "starts"), mv(&l.pos[0], l.mv[0]), ideas::small(settle.div_ceil(2)), if v.me(who) { "win" } else { "wins" })
            }
        }
    }
}

struct Fault {
    w: i32,
    tag: &'static str,
    head: &'static str,
    text: String,
    hot: Vec<Square>,
}

/// What is wrong with a move that does not lose anything at once.
fn faults(p: &Chess, m: Move, q: &Chess, l: &Line, best: Option<&Chess>, v: &Voice) -> Vec<Fault> {
    let us = p.turn();
    let them = !us;
    let (pb, qb) = (p.board(), q.board());
    let (o, a) = (orig(m), dest(m));
    let piece = role_name(m.role());
    let ph = phase(p);
    let mut f: Vec<Fault> = vec![];
    let mut add = |w, tag, head, text: String, hot: Vec<Square>| f.push(Fault { w, tag, head, text, hot });
    let r = l.mv.first().copied();
    let q2 = l.pos.get(1);
    let queens = !(qb.queens() & qb.by_color(them)).is_empty();
    // Where things stand once the dust settles.
    let end = &l.pos[l.len().min(7)];
    let eb = end.board();

    let rights = |z: &Chess| z.castles().has(us, shakmaty::CastlingSide::KingSide) || z.castles().has(us, shakmaty::CastlingSide::QueenSide);
    if best.is_some_and(|b| !rights(b)) {
        // the better move gives it up as well
    } else if rights(p) && !rights(q) && !m.is_castle() && queens && ph <= 1 {
        add(80, "lost_castling", "Gives up castling", "After this the king can't castle any more".to_string(), vec![a]);
    } else if rights(q) && !rights(end) && queens && ph <= 1 && !l.mv[..l.len().min(6)].iter().any(|x| x.is_castle()) {
        let k = l.pos[..=l.len().min(7)].iter().position(|z| !rights(z)).unwrap_or(1);
        if k >= 1 && l.pos[k - 1].turn() == us && l.mv[k - 1].role() == Role::King && (l.pos[k - 1].is_check() || k == 2) {
            add(66, "lost_castling", "Loses the right to castle", format!("After {}, {} has to move and can't castle any more", moves(l, 0, k - 1), the(p.board(), p.board().king_of(us).unwrap())), vec![]);
        }
    }
    if let (Some(r), Some(q2)) = (r, q2) {
        let b2 = q2.board();
        let ra = dest(r);
        let rr = b2.role_at(ra).unwrap();
        // They gain a move by hitting something.
        let hits: Vec<Square> = (b2.attacks_from(ra) & b2.by_color(us))
            .into_iter()
            .filter(|&s| val(b2.role_at(s).unwrap()) > val(rr) && !is_king(b2, s) && val(b2.role_at(s).unwrap()) >= 3)
            .collect();
        if let Some(&s) = hits.iter().max_by_key(|&&s| val(b2.role_at(s).unwrap())) {
            // Only if it really has to run.
            let runs = l.mv.get(1).is_some_and(|x| orig(*x) == s && !x.is_capture());
            if runs && !r.is_capture() && capture_gain(q, r) >= 0 && exchange(q2, ra) == 0 {
                let own = if s == a { "it" } else { "" };
                let what = if own.is_empty() { the(b2, s) } else { format!("the {piece}") };
                add(
                    if s == a { 72 } else { 58 },
                    "loses_time",
                    "Loses time",
                    format!("{} attacks {what}, and moving it away costs a move", mv(q, r)),
                    vec![s],
                );
            }
        }
        if rr == Role::Knight && !r.is_capture() && rel_rank(ra, them) >= 4 && pawn_safe_forever(b2, ra, them) && !(attackers(b2, ra, them) & b2.pawns()).is_empty() {
            add(68, "gives_outpost", "Gives up a strong square", format!("{} a knight to {}, where no pawn can chase it away", v.verb(them, "get", "gets"), sq(ra)), vec![ra]);
        }
        if rr == Role::Rook && ideas::file_open(q2, ra) && ra.file() != orig(r).file() && !r.is_capture() {
            add(54, "gives_file", "Gives up the open file", format!("{} the open {}-file with {}", v.verb(them, "take", "takes"), ra.file().char(), mv(q, r)), vec![ra]);
        }
    }
    // Their new passed pawn.
    for s in pawns(eb, them) {
        if is_passed(eb, s, them) && rel_rank(s, them) >= 4 && !pawns(pb, them).into_iter().any(|x| is_passed(pb, x, them)) && l.pos[..l.len().min(7)].iter().all(|z| quiet(z) || !z.board().pawns().contains(s)) && ph >= 1 && is_passed(l.pos[l.len().min(3)].board(), s, them) {
            add(63, "gives_passer", "Allows a passed pawn", format!("{} soon {} a passed pawn on {}", v.who(them), if v.me(them) { "get" } else { "gets" }, sq(s)), vec![]);
            break;
        }
    }
    if m.is_castle() || m.role() == Role::King {
        // nothing about shields
    } else if let (Role::Pawn, Some(k)) = (m.role(), pb.king_of(us)) {
        if ph <= 1 && queens && rel_rank(k, us) <= 2 && k.file().to_u32().abs_diff(4) >= 1 && !rights(p) && o.file().distance(k.file()) <= 1 && rel_rank(o, us) <= 3 && !m.is_capture() && !(matches!(o.file().to_u32(), 0 | 7) && rel_rank(a, us) <= 3) {
            add(58, "weak_king", "Weakens the king", format!("The {}-pawn was shielding the king, and pawns can't move back", o.file().char()), vec![k]);
        }
    }
    // Opening manners.
    if ph == 0 {
        let home = undeveloped(p, us);
        if matches!(m.role(), Role::Knight | Role::Bishop | Role::Queen) && !ideas::is_home_square(m.role(), o, us) && home >= 2 && !m.is_capture() && en_prise(p, us).iter().all(|x| x.0 != o) && !q.is_check() {
            add(56, "moved_twice", "Moves the same piece again", format!("The {piece} moves again while {} of {} knights and bishops haven't moved yet", ideas::small(home), v.whose(us)), vec![a]);
        }
        if m.role() == Role::Queen && ideas::is_home_square(Role::Queen, o, us) && home >= 3 && !m.is_capture() && rel_rank(a, us) >= 2 {
            add(52, "early_queen", "Brings the queen out early", "The queen can get chased around this early, while the other pieces are still at home".into(), vec![a]);
        }
        if m.role() == Role::Pawn && matches!(o.file().to_u32(), 0 | 7) && home >= 2 && !m.is_capture() {
            add(42, "slow_pawn", "A slow pawn move", if home == 4 { format!("None of {} knights and bishops has moved yet", v.whose(us)) } else { format!("{} of {} knights and bishops haven't moved yet", upper(&ideas::small(home)), v.whose(us)) }, vec![]);
        }
    }
    // Pieces shut in by an own pawn.
    if m.role() == Role::Pawn {
        for s in qb.by_color(us) & qb.bishops() {
            let (x, y) = (pb.attacks_from(s).count(), qb.attacks_from(s).count());
            if x >= y + 4 && y <= 3 {
                add(53, "shut_in_bishop", "Shuts in the bishop", format!("The pawn on {} blocks {}", sq(a), the(qb, s)), vec![s]);
            }
        }
    }
    // Pawn structure, once the line has run a little.
    let bad = |b: &shakmaty::Board| -> (usize, usize) {
        let mine = pawns(b, us);
        (mine.into_iter().filter(|&s| is_isolated(b, s, us)).count(), mine.into_iter().filter(|&s| is_doubled(b, s, us)).count())
    };
    let retaken = l.mv.len() >= 2 && l.mv[0].is_capture() && l.mv[1].is_capture() && l.mv[1].to() == dest(l.mv[0]);
    let near = &l.pos[if retaken { 2 } else { l.len().min(1) }];
    let (i0, d0) = bad(pb);
    let (i1, d1) = bad(near.board());
    // Not when the better move ends up with them as well.
    let same_pawns = |s: Square, f: &dyn Fn(&shakmaty::Board, Square) -> bool| best.is_some_and(|b| pawns(b.board(), us).into_iter().any(|x| x.file() == s.file() && f(b.board(), x)));
    let opens = m.role() == Role::Pawn && m.is_capture() && queens && ph <= 1 && !rights(p) && pb.king_of(us).is_some_and(|k| rel_rank(k, us) <= 2 && !(3..=4).contains(&k.file().to_u32()) && o.file().distance(k.file()) <= 1) && (pawns(qb, us) & file_bb(o.file())).is_empty() && best.is_none_or(|b| (pawns(b.board(), us) & file_bb(o.file())).any());
    if opens {
        add(59, "opens_king", "Leaves the king exposed", format!("Taking with this pawn opens the {}-file in front of the king", o.file().char()), vec![pb.king_of(us).unwrap()]);
    } else if d1 > d0 {
        if let Some(s) = pawns(near.board(), us).into_iter().find(|&s| pawns(eb, us).contains(s) && is_doubled(eb, s, us) && is_doubled(near.board(), s, us) && !(pawns(pb, us).contains(s) && is_doubled(pb, s, us))).filter(|&s| !same_pawns(s, &|b, x| is_doubled(b, x, us))) {
            add(47, "doubled", "Weakens the pawns", format!("It leaves {} with doubled pawns on the {}-file", v.who(us), s.file().char()), vec![s]);
        }
    } else if i1 > i0 && ph >= 1 {
        if let Some(s) = pawns(near.board(), us).into_iter().find(|&s| pawns(eb, us).contains(s) && is_isolated(eb, s, us) && is_isolated(near.board(), s, us) && !(pawns(pb, us).contains(s) && is_isolated(pb, s, us))).filter(|&s| !same_pawns(s, &|b, x| is_isolated(b, x, us))) {
            add(44, "isolated", "Weakens the pawns", format!("No other pawn can protect the pawn on {} now", sq(s)), vec![s]);
        }
    }
    let trade = m.is_capture() && r.is_some_and(|r| r.is_capture() && r.to() == m.to());
    if trade && matches!(m.capture(), Some(x) if x != Role::Pawn) && balance(p, us) <= -3 && m.role() != Role::Pawn {
        add(57, "trades_behind", "Trades while behind", "When you're behind, every trade makes it harder to come back".into(), vec![]);
    }
    if trade && m.role() == Role::Bishop && (attackers(pb, o, them) & pb.pawns()).is_empty() && m.capture() == Some(Role::Knight) && (pb.bishops() & pb.by_color(us)).count() == 2 && ph <= 1 {
        add(43, "bishop_pair", "Gives up one of the two bishops", format!("It gives up a bishop for a knight for no good reason, and {} still {} both bishops", v.who(them), if v.me(them) { "have" } else { "has" }), vec![]);
        let last = f.pop().unwrap();
        if (qb.bishops() & qb.by_color(them)).count() == 2 {
            f.push(last);
        }
    }
    let mut add = |w, tag, head, text: String, hot: Vec<Square>| f.push(Fault { w, tag, head, text, hot });
    if matches!(m.role(), Role::Knight | Role::Bishop) && !m.is_capture() && ph >= 1 {
        let (x, y) = ((pb.attacks_from(o) & !pb.by_color(us)).count(), (qb.attacks_from(a) & !qb.by_color(us)).count());
        if x >= y + 5 {
            add(46, "passive", "Too passive", format!("The {piece} had {x} squares to go to before, and only {y} from {}", sq(a)), vec![a]);
        } else if m.role() == Role::Knight && matches!(a.file().to_u32(), 0 | 7) && x > y {
            add(38, "rim", "The knight is out of play", format!("From the edge of the board the knight only reaches {} squares", ideas::small(y)), vec![a]);
        }
    }
    if m.role() == Role::King && ph == 2 && !p.is_check() {
        let mid = |s: Square| ideas::center().into_iter().map(|c| c.distance(s)).min().unwrap();
        if mid(a) > mid(o) {
            add(49, "king_away", "The king walks the wrong way", "In an endgame the king should head for the centre, not away from it".into(), vec![a]);
        }
    }
    // Checks along the line mean the king is being chased.
    let checks = (0..l.len().min(9)).step_by(2).filter(|&k| l.pos[k + 1].is_check()).count();
    // A check that is answered by trading queens chases nobody.
    let walks = l.mv.iter().skip(1).step_by(2).take(3).filter(|m| m.role() == Role::King && !m.is_capture()).count();
    if checks >= 3 && walks >= 2 && l.pos[1].is_check() && l.pos[3].is_check() {
        add(62, "king_chased", "The king gets chased", format!("{} can keep giving check, starting with {}{}", v.who(them), mv(q, l.mv[0]), victim_sq(l.mv[0]).filter(|_| capture_gain(q, l.mv[0]) >= 1).map_or(String::new(), |s| format!(", which takes {}", the(qb, s)))), vec![qb.king_of(us).unwrap()]);
    }
    f.sort_by_key(|x| -x.w);
    f
}

/// Cut a line near `k`, but not in the middle of an exchange.
fn calm(l: &Line, k: usize) -> Line {
    let k = k.min(l.len()).max(1);
    let up = (k..=l.len().min(k + 5)).find(|&j| quiet(&l.pos[j]));
    let down = (1..k).rev().find(|&j| quiet(&l.pos[j]));
    l.cut(up.or(down).unwrap_or(k))
}

/// Where the pawn that starts the line promotes, when the line is a pawn race and not an attack.
fn runs_home(l: &Line) -> Option<Square> {
    let m = l.mv.first().filter(|m| m.role() == Role::Pawn && !m.is_promotion() && !l.pos[1].is_check())?;
    let mut at = dest(*m);
    for y in l.mv.iter().skip(2).step_by(2) {
        if orig(*y) == at {
            at = dest(*y);
            if y.is_promotion() {
                return Some(at);
            }
        }
    }
    None
}

/// One check after another, with nothing but king moves in reply.
fn endless(l: &Line) -> bool {
    l.len() >= 4 && [1, 3].iter().all(|&k| l.pos[k].is_check() && !l.mv[k - 1].is_capture() && l.mv[k].role() == Role::King)
        && (4..l.len()).step_by(2).all(|k| l.pos[k + 1].is_check())
}

fn cut_mate(l: &Line, n: i32) -> Line {
    // A stored line can be shorter than the mate itself.
    l.cut(((n.unsigned_abs() as usize) * 2).max(1))
}

/// Why the better move does not run into the same reply.
fn prevents(b: Move, bq: &Chess, reply: Option<Move>, m: Move, q: &Chess, l: &Line, v: &Voice) -> Option<(String, Square)> {
    let us = !q.turn();
    let (qb, bb) = (q.board(), bq.board());
    let (bo, ba, a) = (orig(b), dest(b), dest(m));
    let _ = v;
    let weak: Vec<Square> = en_prise(q, us).into_iter().map(|x| x.0).collect();
    for k in (0..l.len().min(7)).step_by(2) {
        let r = l.mv[k];
        let (ro, rd) = (orig(r), dest(r));
        if k == 0 && victim_sq(r) == Some(a) {
            continue;
        }
        if k == 0 && b.is_capture() && victim_sq(b) == Some(ro) {
            return Some((if victim_sq(r) == Some(bo) { format!("takes the {} first", role_name(r.role())) } else { format!("takes the {} before it can {}", role_name(r.role()), ideas::act(q, r)) }, ro));
        }
        if k == 0 && r.is_capture() && capture_gain(q, r) >= 1 && bq.legal_moves().iter().any(|&z| uci(z) == uci(r) && z.is_capture() && capture_gain(bq, z) < 1) {
            if let Some(s) = (attackers(qb, rd, !us) & qb.sliders()).into_iter().find(|&s| s != ro && attacks::between(s, rd).contains(ba)) {
                return Some((format!("blocks {}, so {} doesn't win anything", the(bb, s), mv(q, r)), rd));
            }
        }
        let Some(x) = victim_sq(r) else {
            // A quiet square they need.
            if k == 0 && ba == rd && exchange(bq, ba) <= 0 {
                if r.role() == Role::Pawn && can_step(bb, ro) {
                    return Some((format!("keeps {} off {}", the(qb, ro), sq(rd)), rd));
                }
                return Some((if r.role() == Role::Pawn { format!("stops {} from advancing", the(qb, ro)) } else { format!("puts a {} on {}, so {} can't go there", role_name(b.role()), sq(rd), the(qb, ro)) }, rd));
            }
            if k == 0 && !reply.is_some_and(|r| victim_sq(r) == Some(ba)) && bb.attacks_from(ba).contains(rd) && attackers(qb, rd, us).is_empty() && !bq.legal_moves().iter().any(|&z| uci(z) == uci(r) && exchange(&play(bq, z), rd) <= 0) {
                return Some((if r.role() == Role::Pawn { format!("guards {}, so {} can't safely go there", sq(rd), the(qb, ro)) } else { format!("guards {}, so {} no longer works", sq(rd), mv(q, r)) }, rd));
            }
            continue;
        };
        // The piece that gets taken has to be one that stood there all along.
        if x == a || qb.color_at(x) != Some(us) || l.pos[k].board().piece_at(x) != qb.piece_at(x) || bb.piece_at(x) != qb.piece_at(x) && bo != x {
            continue;
        }
        if k > 0 && capture_gain(&l.pos[k], r) <= 0 {
            continue;
        }
        if bo == x && (b.is_capture() || capture_gain(&l.pos[k], r) <= 0) {
            continue;
        }
        if bo == x {
            return Some((format!("gets the {} out of danger", role_name(b.role())), x));
        }
        if qb.attacks_from(ro).contains(x) && attacks::between(ro, x).contains(ba) {
            // The piece that moved away was in between itself.
            if attacks::between(ro, x).contains(orig(m)) {
                return Some((format!("keeps {} in place, where it shields {}", the(bb, orig(m)), the(bb, x)), x));
            }
            return Some((format!("stops {} from reaching {}", the(qb, ro), the(bb, x)), x));
        }
        if bb.role_at(x).is_some_and(|y| val(y) > val(r.role())) {
            continue;
        }
        // Nothing looks at it yet, or the better move is about something else.
        if k > 0 && attackers(qb, x, !us).is_empty() || b.is_capture() && exchange(bq, ba) <= 0 {
            continue;
        }
        let (then, now) = (attackers(bb, x, us), attackers(qb, x, us));
        if orig(b) == orig(m) && then.contains(ba) && now.contains(a) || now.any() && !weak.contains(&x) {
            continue;
        }
        if then.contains(ba) && !now.contains(bo) && !reply.is_some_and(|r| victim_sq(r) == Some(x) || victim_sq(r) == Some(ba)) && !bb.piece_at(ba).is_some_and(|z| z.role == Role::King && !attackers(bb, x, !us).is_empty()) {
            return Some((format!("protects {}", the(bb, x)), x));
        }
        if (then & !now).into_iter().any(|g| bb.role_at(g) != Some(Role::King) && !reply.is_some_and(|r| victim_sq(r) == Some(g) || victim_sq(r) == Some(x))) {
            return Some((format!("keeps {} protected", the(bb, x)), x));
        }
    }
    None
}

/// A move early in the line that hits two pieces at once, when no count of the material holds up.
fn strikes(l: &Line, from: usize) -> Option<String> {
    for k in (from..l.len().min(from + 3)).step_by(2) {
        let (z, y, m) = (&l.pos[k], &l.pos[k + 1], l.mv[k]);
        let (us, a, o) = (z.turn(), dest(m), orig(m));
        let b = y.board();
        let role = b.role_at(a)?;
        // Taken at once: nothing was hit.
        if l.mv.get(k + 1).is_some_and(|r| victim_sq(*r) == Some(a)) || exchange(y, a) > 0 {
            continue;
        }
        let mut hits: Vec<Square> = (b.attacks_from(a) & b.by_color(!us) & !z.board().attacks_from(o))
            .into_iter()
            .filter(|&s| !is_king(b, s) && b.role_at(s) != Some(Role::Pawn))
            .filter(|&s| val(b.role_at(s).unwrap()) > val(role) || attackers(b, s, !us).is_empty())
            .collect();
        hits.sort_by_key(|&s| -val(b.role_at(s).unwrap()));
        // A line it opens for the piece behind.
        let behind = (b.by_color(us) & b.sliders()).into_iter().filter(|&s| s != a).find_map(|s| {
            let new = b.attacks_from(s) & !z.board().attacks_from(s) & b.by_color(!us) & attacks::ray(s, o);
            new.into_iter().filter(|&t| !is_king(b, t) && val(b.role_at(t).unwrap()) > val(b.role_at(s).unwrap()) && Some(&t) != hits.first()).max_by_key(|&t| val(b.role_at(t).unwrap())).map(|t| (s, t))
        });
        if let (Some((s, t)), Some(&h)) = (behind, hits.first()) {
            let lead = if k == 0 { String::new() } else { format!("After {}, ", moves(l, 0, k)) };
            return Some(format!("{lead}{} attacks {} and at the same time opens an attack from {} on {}.", mv(z, m), the(b, h), the(b, s), the(b, t)));
        }
        if hits.len() >= 2 {
            let lead = if k == 0 { String::new() } else { format!("After {}, ", moves(l, 0, k)) };
            return Some(format!("{lead}{} attacks {} and {} at the same time.", mv(z, m), the(b, hits[0]), the(b, hits[1])));
        }
    }
    None
}

/// The tactic a line turns on. True of the line, whatever else could have been played.
struct Glimpse {
    head: String,
    text: String,
    ply: usize,
    t: Tactic,
}

fn glimpse(l: &Line, h: &Haul, miss: bool) -> Option<Glimpse> {
    if h.net < 1 || h.ply > 9 {
        return None;
    }
    let worth = |t: &Tactic| t.targets.iter().filter_map(|&s| l.pos[t.ply + 1].board().role_at(s).or(l.pos[t.ply].board().role_at(s))).filter(|&r| r != Role::King).map(val).max().unwrap_or(0);
    let t = tactics::all(l, h.ply)
        .into_iter()
        .filter(|t| t.ply % 2 == 0 && t.ply <= 4 && worth(t) >= h.net.min(3))
        .filter(|t| {
            let m = l.mv[t.ply];
            let plain = matches!(t.motif, Motif::Hanging | Motif::Cheap | Motif::Outnumbered);
            let back = t.ply > 0 && m.is_capture() && l.mv[t.ply - 1].is_capture() && m.to() == dest(l.mv[t.ply - 1]);
            let bigger = (0..t.ply).step_by(2).any(|k| l.mv[k].capture().is_some_and(|r| val(r) >= worth(t)));
            !(plain && (back || bigger || t.ply == 0 && h.net > worth(t))) && !matches!(t.motif, Motif::Intermezzo | Motif::MateThreat)
        })
        .max_by_key(|t| (!matches!(t.motif, Motif::Hanging | Motif::Cheap | Motif::Outnumbered), t.score))?;
    let y = mv(&l.pos[t.ply], l.mv[t.ply]);
    let text = if t.ply == 0 { format!("{y} {}", t.text) } else { format!("after {}, {y} {}", moves(l, usize::from(miss), t.ply), t.text) };
    let head = match (t.motif, miss) {
        (Motif::Fork, false) => "Allows a fork",
        (Motif::Pin, false) => "Allows a pin",
        (Motif::Skewer, false) => "Allows a skewer",
        (Motif::Discovered | Motif::DiscoveredCheck | Motif::DoubleCheck, false) => "Allows a discovered attack",
        (Motif::Trapped, false) => "Lets a piece get trapped",
        (_, false) => "Allows a tactic",
        (Motif::Fork, true) => "Misses a fork",
        (Motif::Pin, true) => "Misses a pin",
        (Motif::Skewer, true) => "Misses a skewer",
        (Motif::Discovered | Motif::DiscoveredCheck | Motif::DoubleCheck, true) => "Misses a discovered attack",
        (Motif::Trapped, true) => "Misses a chance to trap a piece",
        (_, true) => "Misses a tactic",
    };
    let plain = matches!(t.motif, Motif::Hanging | Motif::Cheap | Motif::Outnumbered);
    let head = match l.mv[t.ply].capture().filter(|_| plain) {
        Some(r) if miss && t.ply == 0 => format!("Misses a chance to take the {}", role_name(r)),
        Some(r) if t.ply == 0 => format!("Leaves the {} hanging", role_name(r)),
        _ => head.to_string(),
    };
    Some(Glimpse { head, text, ply: h.ply, t })
}

/// The first move gives a piece away; what comes after makes it good.
fn comeback(l: &Line, score: Score) -> Option<String> {
    let (b, r) = (*l.mv.first()?, *l.mv.get(1)?);
    // A piece for a pawn or two next to the king is one as well.
    let rush = l.len() >= 3 && r.is_capture() && b.is_capture() && l.mv[2].role() == Role::Queen && l.mv[2].is_capture() && l.mv[2].to() == dest(b) && r.capture().map_or(0, val) - val(b.capture().unwrap()) - l.mv[2].capture().map_or(0, val) >= 1;
    if l.len() < 3 || !r.is_capture() || r.to() != dest(b) || !rush && capture_gain(&l.pos[1], r) - b.capture().map_or(0, val) < 2 {
        return None;
    }
    let z = l.tail(2);
    let point = tactics::find(&z, z.len().min(5)).filter(|t| t.ply == 0).map(|t| t.text).or_else(|| {
        let empty = PosData::default();
        let r2: Vec<String> = z.mv[1..].iter().map(|m| uci(*m)).collect();
        let t = Try { prev: Some((&l.pos[1], r)), p: &z.pos[0], m: z.mv[0], q: &z.pos[1], dp: &empty, dq: None, rest: &r2, score, sound: true };
        phrase(&ideas(&t).into_iter().filter(|i| i.w >= 53 && !matches!(i.tag, "trade" | "recapture" | "check")).collect::<Vec<_>>())
    }).or_else(|| (z.pos[1].is_check() || z.mv[0].is_capture() && z.mv[0].role() == Role::Queen && z.pos[1].board().king_of(z.pos[1].turn()).is_some_and(|k| k.distance(dest(z.mv[0])) <= 2)).then(|| "goes after the king".to_string()))?;
    Some(format!("after {}, {} {point}", mv(&l.pos[1], r), mv(&z.pos[0], z.mv[0])))
}

/// The answer to "why not just take it?".
fn refute(w: &WhyNot, p: &Chess, us: Color, limit: f64, v: &Voice) -> Option<(String, Show)> {
    let all = Line::from_uci(p, &w.moves);
    if all.len() != w.moves.len() {
        return None;
    }
    let (z, c) = (all.last().clone(), *all.mv.last()?);
    let taker = !z.turn();
    // How the taker stands afterwards, against how it stands without taking.
    let after = 100.0 - w.line.score.win();
    if after > limit - 4.0 {
        return None;
    }
    let l = Line::from_uci(&z, &w.line.pv);
    let y = mv(&z, *l.mv.first()?);
    let name = mv(&all.pos[all.len() - 1], c);
    let mate = w.line.score.mate().filter(|&k| k > 0);
    let h = believable(&l, z.turn(), 100.0 - after);
    let (text, settle) = if let Some(k) = mate {
        let l = cut_mate(&l, k);
        (if k == 1 { format!("{y} is mate") } else { format!("{y} forces mate in {k}") }, l.len())
    } else if h.net >= 1 && h.ply <= 9 {
        let t = tactics::find(&l, h.ply);
        match &t {
            Some(t) if t.ply == 0 => (format!("{y} {}", t.text), h.ply),
            _ if h.ply == 1 => (format!("{y} wins {}", name_haul(&h)), h.ply),
            _ => (ideas::wins(&y, &name_haul(&h), h.ply), h.ply),
        }
    } else {
        return None;
    };
    let shown = Line::from_uci(&all.pos[all.len() - 1], &[vec![uci(c)], l.cut(settle).mv.iter().map(|m| uci(*m)).collect()].concat());
    let t = tactics::find(&shown.tail(1), settle).map(|mut t| { t.ply += 1; t });
    let from = &all.pos[all.len() - 2];
    let s = show("aside", format!("Show why not {}", san(&all.pos[all.len() - 1], c)), &shown, t.as_ref(), v, Some(from))?;
    let _ = (us, taker);
    Some((format!("If {name}, {text}."), s))
}

fn write(x: &Input) -> Note {
    let v = Voice { you: x.you };
    let (p, q, m) = (&x.line.pos[x.i], &x.line.pos[x.i + 1], x.line.mv[x.i]);
    let us = p.turn();
    let them = !us;
    let prev = if x.i > 0 { Some((&x.line.pos[x.i - 1], x.line.mv[x.i - 1])) } else { None };
    let u = uci(m);

    // --- the numbers
    let over = q.is_checkmate() || q.is_stalemate() || q.is_insufficient_material();
    let sb = x.dp.score().unwrap_or(Score::Cp(0));
    let reps = x.line.pos[..=x.i].iter().filter(|z| epd(z) == epd(q)).count();
    let sa = if q.is_checkmate() {
        Score::Mate(1)
    } else if over || reps >= 2 {
        Score::Cp(0)
    } else {
        x.dq.score().map_or(sb, |s| s.flip())
    };
    let is_best = x.dp.lines.first().is_some_and(|l| l.pv.first() == Some(&u)) || q.is_checkmate();
    let own = x.dp.lines.iter().find(|l| l.pv.first() == Some(&u));
    let mut wa = sa.win();
    if let Some(l) = own {
        if !over && reps < 2 && l.score.mate().is_none() && sa.mate().is_none() {
            wa = (wa + l.score.win()) / 2.0;
        }
    }
    let wb = sb.win();
    let mut loss = if is_best { 0.0 } else { (wb - wa).max(0.0) };
    if sb.mate().is_some_and(|n| n > 0) && sa.mate().is_some_and(|n| n > 0) {
        loss = 0.0;
    }
    let legal = p.legal_moves().len();
    let chance = x.dp.chance(&u);

    let best_line = x.dp.lines.first().map(|l| Line::from_uci(p, &l.pv)).unwrap_or_else(|| Line::new(p.clone()));
    let best = best_line.mv.first().copied();
    let empty: Vec<String> = vec![];
    let rest: &[String] = x.dq.lines.first().map_or(&empty, |l| &l.pv);
    let mine = Line::with(p, m, rest);
    let theirs = mine.tail(1);
    let mut hb = believable(&best_line, us, wb);
    let mut hp = believable(&mine, us, wa);
    let (mut best_line, mut mine, mut theirs) = (best_line, mine, theirs);
    let (hb0, hp0, best0, theirs0) = (hb.clone(), hp.clone(), best_line.clone(), theirs.clone());
    if let (1.., Some(d), true) = (hb.net, &x.extra.best, sb.mate().is_none() && best_line.len() > 1) {
        let tries: Vec<&PvLine> = d.lines.iter().collect();
        if hb.ply > 1 && !tries.is_empty() {
            match holds(&best_line.cut(1), &tries, us, wb, &hb) {
                Some(l) => {
                    hb = believable(&l, us, wb);
                    best_line = l;
                }
                None => hb = Haul::default(),
            }
        }
    }
    if let (..=-1, Some(r), true) = (hp.net, theirs.mv.first().copied(), sa.mate().is_none()) {
        if let Some(w) = x.extra.why.iter().find(|w| w.moves == [u.clone(), uci(r)]).filter(|_| hp.ply > 2) {
            let tries: Vec<&PvLine> = std::iter::once(&w.line).chain(&w.more).collect();
            match holds(&mine.cut(2), &tries, us, wa, &hp) {
                Some(l) => {
                    hp = believable(&l, us, wa);
                    theirs = l.tail(1);
                    mine = l;
                }
                None => hp = Haul::default(),
            }
        }
    }
    // A claim that does not hold everywhere can still be the point of the main line.
    let strike = if hp0.net <= -2 && hp0.net <= hp.net - 2 && (hp.net == 0 || loss >= 15.0) && hp0.ply >= 2 && sa.mate().is_none() { glimpse(&theirs0, &Haul { ply: hp0.ply - 1, ..invert(&hp0) }, false) } else { None };
    let chance0 = if hb0.net >= 2 && hb0.net >= hb.net + 2 && sb.mate().is_none() { glimpse(&best0, &hb0, true) } else { None };
    let _ = &mine;
    let second = x.dp.lines.iter().find(|l| l.pv.first() != Some(&u));
    let gap = second.map_or(0.0, |l| wa - l.score.win());

    let tr = Try { prev, p, m, q, dp: x.dp, dq: Some(x.dq), rest, score: sa, sound: false };
    let mut why = ideas(&tr);
    let sac = sacrifice(p, m, q);
    let tp = trap(p, m, q, x.dq, wa);
    // The trap the other side set with the previous move.
    let fell = prev.filter(|(pp, _)| pp.legal_moves().len() > 1).and_then(|(pp, pm)| trap(pp, pm, p, x.dp, 100.0 - wb)).filter(|t| uci(t.reply) == u).filter(|_| x.before.and_then(|b| b.score()).is_none_or(|s| wb - (100.0 - s.win()) < 8.0)).filter(|_| !(x.i >= 2 && x.line.mv[x.i - 2].is_capture() && x.line.mv[x.i - 1].is_capture() && dest(x.line.mv[x.i - 2]) == x.line.mv[x.i - 1].to()));

    // --- the verdict
    let opp_loss = match (x.before, prev) {
        (Some(b), Some(_)) => b.score().map_or(0.0, |s| wb - (100.0 - s.win())),
        _ => 0.0,
    };
    let retake = why.first().is_some_and(|i| i.tag == "recapture");
    let trap_worth = tp.as_ref().map_or(0.0, |t| t.chance as f64 * t.gain);
    let mut class = if legal == 1 {
        Class::Forced
    } else if x.book.is_some() && loss < 7.0 {
        Class::Book
    } else if loss < 0.8 && is_best || loss < 0.3 {
        Class::Best
    } else if loss < 2.0 {
        Class::Excellent
    } else if loss < 5.0 {
        Class::Good
    } else if loss < 10.0 {
        Class::Inaccuracy
    } else if loss < 20.0 {
        Class::Mistake
    } else {
        Class::Blunder
    };
    let was = wb - opp_loss;
    if loss >= 8.0 && opp_loss >= 10.0 && wa >= was - 6.0 && hp.net > -2 && !sa.mate().is_some_and(|n| n < 0) && wb > 55.0 {
        class = Class::Miss;
    }
    if matches!(class, Class::Good | Class::Excellent) && sb.mate().is_some_and(|n| (1..=4).contains(&n)) && sa.mate().is_none() && wa < 99.0 {
        class = Class::Miss;
    }
    // Dropping a piece is a mistake even in a position that was already bad.
    if matches!(class, Class::Good | Class::Inaccuracy) && hp.net <= -3 && hb.net - hp.net >= 3 && loss >= 4.0 {
        class = Class::Mistake;
    }
    // Is it a real sacrifice, and does it work?
    let mut accept: Option<(Line, Score)> = None;
    if let Some(s) = &sac {
        let tu = uci(s.take);
        if let Some(l) = x.dq.line_for(&tu) {
            accept = Some((Line::from_uci(q, &l.pv), l.score.flip()));
        } else if let Some(w) = x.extra.why.iter().find(|w| w.moves == [u.clone(), tu.clone()]) {
            accept = Some((Line::from_uci(q, &[vec![tu.clone()], w.line.pv.clone()].concat()), w.line.score));
        }
    }
    let quick_return = accept.as_ref().is_some_and(|(l, _)| l.len() >= 2 && balance(&l.pos[2], us) >= balance(p, us) && !l.pos[2].is_check());
    let other = second.map_or(0.0, |l| l.score.win());
    if matches!(class, Class::Best | Class::Excellent) && loss < 1.8 && !retake {
        let natural = chance.unwrap_or(0.3);
        if sac.is_some() && accept.is_some() && !quick_return && wa >= 42.0 && other < 96.0 && natural <= 0.45 {
            class = Class::Brilliant;
        } else if (gap >= 20.0 && natural <= 0.55 || gap >= 11.0 && natural <= 0.25) && wa >= 22.0 && other <= 88.0 {
            class = Class::Great;
        }
    }
    if matches!(class, Class::Best | Class::Excellent | Class::Good | Class::Inaccuracy) && trap_worth >= 7.0 && trap_worth > loss * 1.3 && tp.as_ref().is_some_and(|t| t.chance >= 0.2) && wa < 96.0 {
        class = Class::Tricky;
    }

    // --- the words
    let mut n = Note {
        ply: x.i,
        uci: u.clone(),
        san: san(p, m),
        class,
        head: String::new(),
        text: vec![],
        better: None,
        aside: vec![],
        shows: vec![],
        arrows: vec![],
        hot: vec![],
        tags: vec![],
        cp: us.fold_wb(1, -1) * sa.cp(),
        mate: sa.mate().map(|n| us.fold_wb(1, -1) * n),
        win: us.fold_wb(wa, 100.0 - wa),
        loss: (loss * 10.0).round() / 10.0,
        best: best.map(|b| san(p, b)),
        best_uci: best.map(uci),
        chance,
        spent: x.spent,
    };
    if q.is_checkmate() {
        n.mate = Some(0);
        n.cp = us.fold_wb(20000, -20000);
        n.win = us.fold_wb(100.0, 0.0);
    }

    // What the better move would have done, leaving out what the move played does as well.
    let shared: Vec<(&'static str, String)> = why.iter().map(|i| (i.tag, i.text.clone())).collect();
    let struck: Vec<Square> = why.iter().filter(|i| matches!(i.tag, "attacks" | "double")).flat_map(|i| i.squares.clone()).collect();
    let best_pos = best.map(|b| play(p, b));
    // Both take the same thing, with different pieces.
    let same_take = best.is_some_and(|b| !is_best && b.is_capture() && m.is_capture() && victim_sq(b) == victim_sq(m));
    let alt = best.zip(best_pos.as_ref()).filter(|_| !is_best);
    // The better move gives something up: then the point is what comes after.
    let offer = match best {
        Some(b) if !is_best && best_pos.is_some() && best_line.len() > 2 && best_line.mv[0].to() == b.to() => comeback(&best_line, sb),
        _ => None,
    };
    let turned = pass(q);
    // What the line played comes to, counted from before the move.
    let full = haul(&Line::with(p, m, rest), us, 10).net;
    // The move played goes for the same piece.
    let hits_too = |s: Square| q.board().piece_at(s) == p.board().piece_at(s) && turned.as_ref().is_some_and(|z| z.legal_moves().iter().any(|&c| c.is_capture() && victim_sq(c) == Some(s) && capture_gain(z, c) >= 1));
    // The better move comes a move later all the same.
    let postponed = best.is_some_and(|b| theirs0.mv.iter().skip(1).step_by(2).take(2).any(|&y| uci(y) == uci(b)));
    // What it takes can still be taken after the reply.
    let waits = best.filter(|b| b.is_capture()).and_then(victim_sq).zip(theirs0.pos.get(1)).is_some_and(|(s, z)| z.board().piece_at(s) == p.board().piece_at(s) && z.legal_moves().iter().any(|&c| c.is_capture() && victim_sq(c) == Some(s) && capture_gain(z, c) >= 1));
    // The move played is part of the better line too, only later.
    let within = m.is_capture() && best0.mv.iter().skip(2).step_by(2).take(2).any(|&y| uci(y) == u);
    // A pawn many moves away, that only falls if the other side plays along, or that has not even got there yet.
    let far = hb.net == 1 && hb.ply > 2 && (best.is_some_and(|b| x.extra.best.as_ref().is_some_and(|d| !crate::duel::steady(d, p, b, us, hb.ply)))
        || falls(&best_line, hb.ply, &name_haul(&hb)).is_some_and(|k| k > 2 && victim_sq(best_line.mv[k]).is_some_and(|s| best_line.pos[k].board().piece_at(s) != p.board().piece_at(s))));
    // The same for what the move played loses: a pawn that is taken on a square it has not even reached.
    let there = |l: &Line, now: &Chess, n: usize| (0..l.len().min(n)).step_by(2).filter(|&k| l.mv[k].is_capture()).any(|k| k <= 2 || victim_sq(l.mv[k]).is_some_and(|s| l.pos[k].board().piece_at(s) == now.board().piece_at(s)));
    let far_loss = hp.net == -1 && hp.ply > 3 && name_haul(&invert(&hp)) == "a pawn" && !there(&theirs, q, hp.ply);
    let missed: Vec<ideas::Idea> = match (best, &best_pos) {
        (Some(b), Some(bq)) if !is_best && uci(b) != u => {
            let brest: Vec<String> = x.dp.lines[0].pv[1..].to_vec();
            let t = Try { prev, p, m: b, q: bq, dp: x.dp, dq: x.extra.best.as_ref(), rest: &brest, score: sb, sound: true };
            let mut id = ideas(&t);
            id.retain(|i| {
                let both = shared.iter().any(|s| s.0 == i.tag && (s.1 == i.text || matches!(i.tag, "develop" | "castle" | "castle_ready" | "center" | "space" | "queen_trade")));
                let runs = i.tag == "defends" && orig(b) == orig(m) && (i.text.starts_with("gets the") || i.text.starts_with("moves the"));
                let king = i.tag == "check" && i.text.starts_with("gets the king");
                let take = same_take && matches!(i.tag, "takes" | "recapture" | "wins" | "check" | "trade");
                let met = i.tag == "defends" && !i.text.contains("mate") && i.line.as_ref().and_then(|l| l.mv.first()).is_some_and(|y| y.is_capture() && !q.legal_moves().iter().any(|&z| uci(z) == uci(*y) && z.is_capture() && capture_gain(q, z) >= 1));
                let sharp = i.text.contains("mate");
                let common = matches!(i.tag, "threatens" | "attacks") && !sharp && !i.squares.is_empty() && i.squares.iter().all(|&s| hits_too(s));
                let stopped = i.tag == "defends" && sharp && i.line.as_ref().is_some_and(|l| l.len() == 1 && l.mates() && !q.legal_moves().iter().any(|&y| uci(y) == uci(l.mv[0]) && play(q, y).is_checkmate()));
                let idle = postponed && !sharp && matches!(i.tag, "trade" | "queen_trade" | "takes" | "wins");
                let gone = |n: usize| best_line.mv.iter().skip(1).step_by(2).take(n).any(|y| victim_sq(*y) == Some(dest(b)));
                let brief = matches!(i.tag, "attacks" | "double" | "threatens") && gone(1) || i.tag == "space" && gone(2) || i.text.contains("out of danger") && gone(3);
                let taken = i.tag == "wins" && within && full >= 3 && hb.net - full < 3;
                if brief || taken || met || common || stopped || idle || far && i.tag == "wins" || waits && matches!(i.tag, "takes" | "wins") {
                    return false;
                }
                let even = i.tag == "attacks" && i.squares.iter().all(|s| struck.contains(s)) || i.tag == "wins" && i.text.starts_with("wins ") && i.line.as_ref().is_some_and(|l| l.len() > 1) && hp.net >= hb.net && hp.net >= 1;
                !both && !runs && !king && !take && !even && !matches!(i.tag, "luft" | "prophylaxis")
            });
            if !id.iter().any(|i| matches!(i.tag, "defends" | "mate" | "checkmate")) {
                // The line that makes the tactic work counts as much as the one that is played.
                let aside = tactics::find(&theirs, theirs.len().min(7)).filter(|t| t.ply == 0).and_then(|t| t.aside).map(|a| a.tail(0));
                let hit = prevents(b, bq, best_line.mv.get(1).copied(), m, q, &theirs, &v).or_else(|| aside.as_ref().and_then(|a| prevents(b, bq, best_line.mv.get(1).copied(), m, q, a, &v)));
                let lost = best_line.mv.iter().skip(1).step_by(2).take(3).any(|y| victim_sq(*y) == Some(dest(b)));
                if let Some((text, s)) = hit.filter(|h| !(lost && h.0.contains("out of danger"))) {
                    let quiet_one = text.starts_with("takes the") && theirs.mv.first().is_some_and(|r| !r.is_capture() && !theirs.pos[1].is_check());
                    id.push(ideas::Idea { w: 103, tag: "prevents", text, short: None, squares: if quiet_one { vec![] } else { vec![s] }, line: None });
                    id.sort_by_key(|i| -i.w);
                }
            }
            // Nothing much by itself: maybe it is there for the next move.
            if id.first().is_none_or(|i| i.w < 55) && best_line.len() > 3 && !best_line.pos[2].is_check() {
                let (z, y) = (&best_line.pos[2], best_line.mv[2]);
                // Playable whatever the answer, and not something that comes after the move played as well.
                let steady = pass(&best_line.pos[1]).is_some_and(|w| w.legal_moves().iter().any(|&x| uci(x) == uci(y) && san(&w, x) == san(z, y) && (x.is_capture() || exchange(&play(&w, x), dest(x)) <= 0))) && !theirs.mv.iter().skip(1).step_by(2).any(|x| uci(*x) == uci(y));
                let new = steady && !turned.as_ref().is_some_and(|w| w.legal_moves().iter().any(|&x| uci(x) == uci(y) && san(w, x) == san(z, y) && (x.is_capture() || exchange(&play(w, x), dest(x)) <= 0))) && !p.legal_moves().iter().any(|&x| uci(x) == uci(y));
                let real = !y.is_capture() || p.board().piece_at(y.to()) == z.board().piece_at(y.to()) && capture_gain(z, y) > 0;
                if new && real && !y.is_castle() {
                    let r2: Vec<String> = best_line.mv[3..].iter().map(|m| uci(*m)).collect();
                    let empty = PosData::default();
                    let t = Try { prev: Some((&best_line.pos[1], best_line.mv[1])), p: z, m: y, q: &best_line.pos[3], dp: &empty, dq: None, rest: &r2, score: sb, sound: true };
                    let next: Vec<_> = ideas(&t).into_iter().filter(|i| i.w >= 53 && !matches!(i.tag, "check" | "recapture" | "trade" | "develop" | "center") && i.squares.iter().all(|s| z.board().piece_at(*s) == p.board().piece_at(*s) || *s == dest(y))).collect();
                    if let Some(s) = phrase(&next) {
                        id.insert(0, ideas::Idea { w: 57, tag: "prepares", text: format!("prepares {}, which {s}", mv(z, y)), short: None, squares: vec![], line: None });
                    }
                }
            }
            id
        }
        _ => vec![],
    };
    // The same reply tried after both moves: the plainest way to say why one is worse.
    let pair = alt.filter(|_| !theirs.is_empty() && !best_line.is_empty()).map(|(b, bq)| crate::duel::Duel { p, m, q, b, bq, theirs: &theirs0, best: &best0, db: x.extra.best.as_ref(), dq: x.dq, extra: x.extra, v: &v, wa, wb });
    let duel = pair.as_ref().and_then(|d| d.judge(class == Class::Miss));
    // The rules above know no reason for the better move.
    let bare = phrase(&missed).is_none() && offer.is_none() && chance0.is_none();
    // Used where they have nothing to say, so what is found has to be clear, or better than nothing at all.
    let weak = offer.is_none() && chance0.is_none() && missed.first().is_some_and(|i| matches!(i.tag, "space" | "half_open" | "open_file" | "trade" | "queen_trade"));
    let side = offer.is_none() && chance0.is_none() && missed.first().is_some_and(|i| i.tag == "covers");
    let clear = |d: &crate::duel::Verdict| bare || weak && d.how >= 30 || side && d.needs && d.how >= 30;
    let sure = |d: &crate::duel::Verdict| d.w >= if d.second.is_some() { 50 } else { 62 };
    let better = |n: &mut Note, lead: &str| {
        let Some(b) = best else { return };
        if is_best || uci(b) == u {
            return;
        }
        let name = mv(p, b);
        n.arrows.push(Arrow { from: orig(b).to_string(), to: dest(b).to_string(), kind: "good" });
        let said = phrase(&missed);
        let ends = (contrast::leaf(&best_line), contrast::leaf(&theirs));
        // Already compared with the move played.
        if !n.text.iter().any(|t| t.starts_with(&name)) {
            let only = lead == "avoids it" && missed.first().is_some_and(|i| i.tag == "only");
            let reason = duel.as_ref().filter(|d| clear(d) && sure(d) && d.tag != "missed" && lead == "was better" && n.text.iter().any(|t| t.contains(&d.reply))).and_then(|d| d.second.clone())
                .or_else(|| pair.as_ref().filter(|_| bare && lead == "was better").and_then(|d| d.stays(&n.text.join(" "))));
            n.text.push(match &said {
                _ if reason.is_some() => reason.unwrap(),
                _ if wb < 30.0 && b.is_capture() && capture_gain(p, b) <= -2 && offer.is_none() => format!("{name} was better. At least it takes the {} first.", role_name(b.capture().unwrap())),
                _ if only => format!("Only {name} avoids it."),
                _ if offer.is_some() => format!("{name} {lead}. {}.", upper(offer.as_ref().unwrap())),
                _ if chance0.as_ref().is_some_and(|g| g.t.ply == 0) => format!("{name} {lead}. It {}.", chance0.as_ref().unwrap().t.text),
                s if chance0.is_some() => {
                    // What the move does itself, then where it leads.
                    let first = s.as_ref().filter(|_| missed.first().is_some_and(|i| matches!(i.tag, "attacks" | "double" | "threatens" | "takes" | "pin"))).map(|_| missed[0].text.clone());
                    match first {
                        Some(f) => format!("{name} {lead}. It {f}, and {}.", chance0.as_ref().unwrap().text),
                        None => format!("{name} {lead}. {}.", upper(&chance0.as_ref().unwrap().text)),
                    }
                }
                Some(s) if s.starts_with("mate") || s.contains("-rank mate") || s.starts_with("smothered") || s.starts_with("double check and") => format!("{name} {lead}. It's {s}."),
                Some(s) => format!("{name} {lead}. It {s}."),
                None => match contrast::gains(&best_line.pos[ends.0], &theirs.pos[ends.1], p, us, &v).filter(|g| m.role() != Role::Pawn || !g.contains(&format!("passed pawn on {}", sq(dest(m))))) {
                    Some(g) if sb.mate().is_none() && sa.mate().is_none() => format!("{name} {lead}. That way {g}."),
                    _ => format!("{name} {lead}."),
                },
            });
        }
        let (l, t) = if let Some(k) = sb.mate().filter(|&k| k > 0) {
            (cut_mate(&best_line, k), None)
        } else if let Some(g) = &chance0 {
            (best0.cut(g.ply), Some(g.t.clone()))
        } else if hb.net >= 1 && hb.ply <= 9 {
            (best_line.cut(hb.ply), tactics::find(&best_line, hb.ply))
        } else {
            (calm(&best_line, 6), None)
        };
        if let Some(mut s) = show("better", format!("Show {}", san(p, b)), &l, t.as_ref(), &v, None) {
            s.end = outcome(&l, &v, None, Some(us.fold_wb(wb, 100.0 - wb)));
            if let (Some(first), Some(said)) = (s.steps.first_mut(), &said) {
                if t.as_ref().is_none_or(|t| t.ply != 0) && !l.pos[1].is_checkmate() && offer.is_none() {
                    first.say = upper(said);
                }
            }
            n.shows.push(s);
        }
        // It seems to leave something hanging: say why it does not.
        if let Some((text, s)) = x.extra.why.iter().find(|w| w.moves.len() == 2 && w.moves[0] == uci(b) && w.moves[1][2..4] == dest(b).to_string()).filter(|_| !best_line.mv.get(1).is_some_and(|y| y.is_capture() && y.to() == dest(b))).and_then(|w| refute(w, p, us, 100.0 - wb, &v)) {
            // Said already, as the reason.
            let again = duel.as_ref().and_then(|d| d.second.as_ref()).is_some_and(|d| n.text.contains(d));
            if !again {
                // It belongs to the better move, so it stays with it.
                match n.text.iter_mut().find(|t| t.starts_with(&name)) {
                    Some(t) => *t = format!("{t} {text}"),
                    None => n.text.push(text),
                }
            }
            n.shows.push(s);
        }
    };
    // Why the reply cannot simply be taken.
    let cannot_take = theirs.mv.first().filter(|r| !theirs.mv.get(1).is_some_and(|y| y.is_capture() && y.to() == dest(**r))).and_then(|r| {
        let (text, s) = x.extra.after(&[u.clone(), uci(*r)]).and_then(|w| refute(w, p, us, wa, &v))?;
        Some((mv(q, *r), text, s))
    });
    let cannot_capture = theirs.mv.first().is_some_and(|r| r.is_capture());
    let refuted = |n: &mut Note| {
        if let Some((r, text, s)) = &cannot_take {
            if !n.shows.iter().any(|y| y.label == s.label) {
                let known = n.text.iter().any(|t| t.contains(r));
                n.text.push(if known { text.clone() } else { if let Some((c, rest)) = text.strip_prefix("If ").and_then(|t| t.split_once(", ")) { if cannot_capture { format!("After {r}, taking back with {c} doesn't work: {rest}") } else { format!("{} can't be taken: after {c}, {rest}", upper(&the(theirs.pos[1].board(), dest(theirs.mv[0])))) } } else { format!("After {r}, taking back doesn't work. {text}") } });
            }
        }
    };
    let refuted_show = |n: &mut Note| {
        if let Some((_, _, s)) = &cannot_take {
            if !n.shows.iter().any(|y| y.label == s.label) {
                n.shows.push(s.clone());
            }
        }
    };
    let reply_arrow = |n: &mut Note| {
        if let Some(r) = theirs.mv.first() {
            n.arrows.push(Arrow { from: orig(*r).to_string(), to: dest(*r).to_string(), kind: "bad" });
        }
    };

    let bad = matches!(class, Class::Inaccuracy | Class::Mistake | Class::Miss | Class::Blunder);
    if bad {
        // What was just taken can still be taken back a move later.
        let later = prev.is_some_and(|(_, y)| y.is_capture() && theirs.mv.iter().skip(1).step_by(2).take(2).any(|z| z.is_capture() && z.to() == dest(y)));
        let d = hb.net - hp.net;
        let mated = sa.mate().filter(|&k| k < 0).map(|k| -k);
        let had_mate = sb.mate().filter(|&k| k > 0);
        // The same thing falls after the better move too: that is not the difference.
        let falls_too = hp.net <= -1 && theirs.mv.iter().step_by(2).take(3).filter(|y| victim_sq(**y).is_some() && Some(victim_sq(**y).unwrap()) == first_prize(&theirs, hp.ply.max(2) - 1)).any(|y| {
            [&best_line, &best0].iter().any(|z| (1..z.len().min(8)).step_by(2).any(|k| (uci(z.mv[k]) == uci(*y) || victim_sq(z.mv[k]) == victim_sq(*y) && victim_sq(*y).is_some_and(|s| z.pos[k].board().piece_at(s) == p.board().piece_at(s))) && (capture_gain(&z.pos[k], z.mv[k]) >= 1 || haul(z, us, 9).net <= hp.net)))
        });
        // The same reply, tried after the better move, is about as good there and takes as much.
        let falls_too = falls_too || hp.net <= -1 && theirs.mv.first().zip(best).and_then(|(r, b)| x.extra.why.iter().find(|w| w.moves == [uci(b), uci(*r)])).is_some_and(|w| {
            w.line.score.win() <= wb + 5.0 && haul(&Line::from_uci(p, &[w.moves.clone(), w.line.pv.clone()].concat()), us, 10).net <= hp.net
        });
        // What the better move wins is taken by the move played, or can still be taken a move later.
        let still_there = within && full >= 3 && hb.net - full < 3 || !tactics::find(&best_line, hb.ply).is_some_and(|t| t.ply == 0 && !matches!(t.motif, Motif::Hanging | Motif::Outnumbered)) && first_prize(&best_line, hb.ply).is_some_and(|s| {
            let same = |z: &Chess| z.board().piece_at(s) == p.board().piece_at(s) && p.board().color_at(s) == Some(them);
            victim_sq(m) == Some(s) && same(p) || (1..theirs.len().min(4)).step_by(2).any(|k| victim_sq(theirs.mv[k]) == Some(s) && same(&theirs.pos[k]) && capture_gain(&theirs.pos[k], theirs.mv[k]) >= 1)
        });
        let same_loss = falls_too && (!(hb.net <= -1 && wb < 45.0) || hb.net <= hp.net && loss < 15.0);
        if q.is_stalemate() {
            n.head = "Stalemate".into();
            n.tags.push("stalemate".into());
            n.text.push(format!("{} no legal move but {} in check, so the game is a draw. {} winning.", v.verb_cap(them, "have", "has"), if v.me(them) { "aren't" } else { "isn't" }, v.verb_cap(us, "were", "was")));
            better(&mut n, "wins");
        } else if reps >= 2 {
            n.head = "Allows a draw by repetition".into();
            n.tags.push("repetition".into());
            n.text.push(format!("This is the third time this position comes up, so it's a draw. {} {}.", v.verb_cap(us, "were", "was"), state(wb)));
            better(&mut n, "keeps the game going");
        } else if let Some(k) = mated.filter(|&k| had_mate.is_none_or(|y| y > k + 1)) {
            // Gets mated.
            n.head = if k == 1 { "Allows mate next move".into() } else { format!("Allows mate in {k}") };
            n.tags.push("allows_mate".into());
            let l = cut_mate(&theirs, k);
            let t = tactics::find(&l, l.len()).filter(|t| t.motif != Motif::Promotion);
            let c = cause(p, m, q, x.dp, &l, l.len(), None, alt, &v).filter(|c| matches!(c.0, "ignored_threat" | "left_square" | "opened_king" | "vacated" | "opened_line"));
            if let Some((tag, s)) = c {
                n.tags.push(tag.into());
                n.text.push(upper(&s) + ".");
            }
            let first = mv(q, l.mv[0]);
            if l.mates() {
                let (_, how) = tactics::mate_pattern(l.last(), *l.mv.last().unwrap());
                n.text.push(if k == 1 { is_mate(&first, &how) } else {
                    match t.as_ref().filter(|t| t.ply == 0 && !matches!(t.motif, Motif::Hanging | Motif::Cheap | Motif::Outnumbered)) {
                        Some(t) => format!("{first} {}. It forces mate, and in the end {}.", t.text, mate_end(&how)),
                        None => forces(&first, &how),
                    }
                });
            } else if let Some(g) = runs_home(&l) {
                n.head = "Lets a pawn through".into();
                n.text.push(format!("After {first} nothing stops the pawn from promoting on {}, and a new queen wins the game.", sq(g)));
            } else {
                n.text.push(format!("It starts with {first}, and there's no way out."));
            }
            reply_arrow(&mut n);
            n.shows.extend(show("punish", if k == 1 { "Show the mate".into() } else { format!("Show how {} mate", v.verb(them, "give", "gives")) }, &l, t.as_ref(), &v, None));
            better(&mut n, if sb.mate().is_some_and(|k| k < 0) { "holds out longest" } else { "avoids it" });
        } else if let Some(k) = had_mate {
            let l = cut_mate(&best_line, k);
            n.head = if k == 1 { "Misses mate in one".into() } else { format!("Misses mate in {k}") };
            n.tags.push("missed_mate".into());
            let first = mv(p, l.mv[0]);
            if l.mates() {
                let (_, how) = tactics::mate_pattern(l.last(), *l.mv.last().unwrap());
                let grabs = l.mv[0].capture().filter(|r| val(*r) >= 3 && capture_gain(p, l.mv[0]) >= 3);
                n.text.push(match grabs {
                    _ if k == 1 => is_mate(&first, &how),
                    Some(r) => format!("{first} takes the {} for free and forces mate, and {}.", role_name(r), mate_end(&how)),
                    None => forces(&first, &how),
                });
            } else if let Some(g) = runs_home(&l) {
                n.head = "Misses a winning pawn".into();
                n.text.push(format!("After {first} nothing stops the pawn from promoting on {}, and a new queen wins the game.", sq(g)));
            } else {
                n.text.push(format!("{first} forces mate."));
            }
            n.arrows.push(Arrow { from: orig(l.mv[0]).to_string(), to: dest(l.mv[0]).to_string(), kind: "good" });
            let t = tactics::find(&l, l.len());
            n.shows.extend(show("better", if k == 1 { "Show the mate".into() } else { format!("Show the mate in {k}") }, &l, t.as_ref(), &v, None));
            if let Some(z) = mated {
                n.text.push(format!("Now it's the other way round, and {} mate {}.", v.verb(them, "have", "has"), if z == 1 { "next move".into() } else { format!("in {z}") }));
                n.tags.push("allows_mate".into());
                reply_arrow(&mut n);
                n.shows.extend(show("punish", if z == 1 { "Show the mate".into() } else { format!("Show how {} mate", v.verb(them, "give", "gives")) }, &cut_mate(&theirs, z), None, &v, None));
            } else if hp.net <= -1 && hp.ply >= 2 {
                let lost = invert(&hp);
                n.text.push(format!("On top of that, this loses {}.", name_haul(&lost)));
                let c = theirs.cut(hp.ply - 1);
                n.shows.extend(show("punish", format!("Show how {} {}", v.verb(them, "win", "wins"), name_haul(&lost)), &c, tactics::find(&theirs, hp.ply - 1).as_ref(), &v, Some(p)));
            } else if q.is_insufficient_material() {
                n.text.push("Now neither side has enough pieces left to give mate, so it's a draw.".into());
            } else {
                let is = if v.me(us) { "are" } else { "is" };
                n.text.push(if wa >= 57.0 { format!("{} {is} still {}.", v.cap(us), state(wa)) } else if state(wa) == "about even" { "Now it's about even.".into() } else { format!("Now {} {is} {}.", v.who(us), state(wa)) });
            }
        } else if hp.net <= -1 && strike.is_none() && !far_loss && !same_loss && !(hb.net >= 3 && hb.net > -hp.net) && (loss < 30.0 || hp.net <= -2 || phase(p) == 2) && hp.ply >= 2 && hp.ply <= 16 && (loss >= 20.0 && d >= 1 || hp.ply <= 13) && (d >= 1 && (hp.ply <= 10 || loss >= 12.0) || d >= 0 && hp.ply <= 8 || hp.net <= -3 && loss >= 15.0 && hp.ply <= 10) {
            // Loses material.
            let settle = hp.ply - 1;
            let lost = invert(&hp);
            let prize = name_haul(&lost);
            let mut t = tactics::find(&theirs, settle);
            if let Some(t) = t.as_mut().filter(|t| t.ply == 0) {
                let off = t.aside.as_ref().filter(|a| a.len() >= 3).is_some_and(|a| x.extra.why.iter().find(|w| w.moves == [u.clone(), uci(a.mv[0]), uci(a.mv[1])]).is_some_and(|w| w.line.pv.first() != Some(&uci(a.mv[2]))));
                if let Some(k) = t.text.find(" cannot take back because").filter(|_| off) {
                    t.text.truncate(t.text[..k].rfind(", and the").unwrap_or(k));
                    t.aside = None;
                }
            }
            n.tags.push("loses_material".into());
            n.head = match &t {
                Some(t) if t.ply == 0 && settle <= 3 => match t.motif {
                    Motif::Fork => "Walks into a fork".into(),
                    Motif::Pin => "Walks into a pin".into(),
                    Motif::Skewer => "Walks into a skewer".into(),
                    Motif::Discovered | Motif::DiscoveredCheck | Motif::DoubleCheck => "Allows a discovered attack".into(),
                    Motif::Trapped => format!("Gets the {} trapped", role_name(q.board().role_at(t.targets[0]).unwrap())),
                    _ => format!("Loses {prize}"),
                },
                _ => format!("Loses {prize}"),
            };
            if hb.net <= -1 {
                n.head = format!("Loses {prize}");
            }
            if let Some(t) = &t {
                n.tags.push(serde_json::to_value(t.motif).unwrap().as_str().unwrap().into());
                n.hot.extend(t.targets.iter().filter(|_| t.ply == 0).map(|s| s.to_string()));
            }
            let c = cause(p, m, q, x.dp, &theirs, settle, t.as_ref(), alt, &v);
            let mut told = false;
            if let Some((tag, s)) = &c {
                n.tags.push(tag.to_string());
                n.text.push(upper(s) + ".");
                told = matches!(*tag, "en_prise" | "bad_capture") && (settle <= 2 || prize.ends_with(role_name(m.role())) && !prize.contains(" and "));
            }
            if !told {
                n.text.push(upper(&story(&theirs, t.as_ref(), settle, &prize, them, n.head.contains(&prize), &v)));
            }
            if t.as_ref().is_some_and(|t| t.ply == 0 && matches!(t.motif, Motif::Hanging | Motif::Outnumbered | Motif::Cheap)) && !n.text.iter().any(|t| t.contains("at the same time")) {
                if let Some(s) = strikes(&theirs.cut(1), 0).filter(|_| theirs.mv.get(1).is_none_or(|y| victim_sq(*y) != Some(dest(theirs.mv[0])))) {
                    n.text.push(s.replacen(" attacks ", " also attacks ", 1));
                }
            }
            if hb.net <= -1 && wb < 45.0 {
                if d >= 1 && (wb < 20.0 || haul(&best0, us, 10).net < hb.net) {
                    // Worse follows there too, so there is nothing to compare.
                } else if d >= 1 {
                    n.text.push(format!("{} would only have lost {}.", best.map_or("The better move".into(), |b| mv(p, b)), name_haul(&invert(&hb))));
                } else if let Some(b) = best.filter(|_| hb.ply <= 7 && balance(best_line.last(), us) < balance(p, us)) {
                    n.text.push(if state(wb) != state(wa) && wb >= 20.0 {
                        {
                            let then = if state(wb) == "about even" { "it's about even".to_string() } else { format!("{} {}{}", v.verb(us, "are", "is"), if wb < 50.0 { "only " } else { "still " }, state(wb)) };
                            format!("{} was better. It still loses {}, but then {then}.", mv(p, b), name_haul(&invert(&hb)))
                        }
                    } else {
                        format!("{} was better. It still loses {}{}.", mv(p, b), name_haul(&invert(&hb)), if hb.ply > hp.ply { ", but not as quickly" } else { "" })
                    });
                }
            }
            reply_arrow(&mut n);
            let cutl = theirs.cut(settle);
            n.shows.extend(show("punish", format!("Show how {} {prize}", v.verb(them, "win", "wins")), &cutl, t.as_ref(), &v, Some(p)));
            if let Some(a) = t.as_ref().and_then(|t| t.aside.as_ref()) {
                n.shows.extend(show("aside", format!("Show why not {}", san(&a.pos[1], a.mv[1])), a, None, &v, None));
            }
            refuted(&mut n);
            better(&mut n, "was better");
            refuted_show(&mut n);
        } else if strike.is_none() && chance0.is_none() && (d >= 1 || class == Class::Miss && hb.net >= 2) && hb.net >= 1 && !far && !(hb.net == 1 && (hb.ply > 6 || loss >= 12.0 && full <= -2)) && (loss < 28.0 || hb.net >= 2 || phase(p) == 2) && hb.ply <= if loss >= 15.0 { 11 } else { 9 } && !same_take && !still_there {
            // Leaves something on the table.
            let owed = !later && prev.is_some_and(|(_, y)| y.is_capture() && best.is_some_and(|b| b.is_capture() && b.to() == dest(y) && b.capture().map_or(0, val) < y.capture().map_or(0, val) + 3));
            let prize = name_haul(&hb);
            let t = tactics::find(&best_line, hb.ply);
            n.tags.push("missed_material".into());
            n.head = if owed { "Doesn't take back".into() } else {
                match &t {
                    Some(t) if t.ply == 0 => match t.motif {
                        Motif::Fork => "Misses a fork".into(),
                        Motif::Pin => "Misses a pin".into(),
                        Motif::Skewer => "Misses a skewer".into(),
                        Motif::Discovered | Motif::DiscoveredCheck => "Misses a discovered attack".into(),
                        Motif::Trapped => t.targets.first().and_then(|&s| best_line.pos[1].board().role_at(s)).map_or("Misses a trapped piece".into(), |r| format!("Misses a chance to trap the {}", role_name(r))),
                        _ => misses(&prize),
                    },
                    _ => misses(&prize),
                }
            };
            if let Some(t) = &t {
                n.tags.push(serde_json::to_value(t.motif).unwrap().as_str().unwrap().into());
            }
            let b = best.unwrap();
            if owed {
                n.text.push(format!("{} just took a {}, and {} takes back.", v.cap(them), prev.and_then(|(_, y)| y.capture()).map_or("piece", role_name), mv(p, b)));
            } else {
                n.text.push(upper(&story(&best_line, t.as_ref(), hb.ply, &prize, us, n.head.contains(&prize), &v)));
            }
            n.arrows.push(Arrow { from: orig(b).to_string(), to: dest(b).to_string(), kind: "good" });
            let cutl = best_line.cut(hb.ply);
            n.shows.extend(show("better", if owed { format!("Show {}", san(p, b)) } else { format!("Show how {} could have won {prize}", v.who(us)) }, &cutl, t.as_ref(), &v, None));
            if let Some(a) = t.as_ref().and_then(|t| t.aside.as_ref()) {
                n.shows.extend(show("aside", format!("Show why not {}", san(&a.pos[1], a.mv[1])), a, None, &v, None));
            }
            // And what happens now instead: the piece gets away.
            if let Some(r) = theirs.mv.first().filter(|r| Some(orig(**r)) == first_prize(&best_line, hb.ply) && val(r.role()) >= 3) {
                let z = play(q, *r);
                let traded = r.is_capture() && z.legal_moves().iter().any(|x| x.is_capture() && dest(*x) == dest(*r));
                n.text.push(format!("Now {} {}.", mv(q, *r), if traded { format!("trades it off") } else if let Some(c) = r.capture().filter(|_| capture_gain(q, *r) >= 1) { format!("gets the {} away and takes the {}{}", role_name(r.role()), role_name(c), if z.is_check() { " with check" } else { "" }) } else { "saves it".to_string() }));
            }
        } else {
            // Nothing falls at once: talk about the position, starting with what can be pointed at.
            let f = faults(p, m, q, &theirs, best_pos.as_ref().map(|_| &best_line.pos[best_line.len().min(7)]), &v);
            let swing = match () {
                _ if wb < 43.0 => "Makes a hard position harder",
                _ if wa < 20.0 => "Lets the game slip away",
                _ if wa < 43.0 => "Gives the other side the edge",
                _ if wb >= 55.0 && wa < 55.0 => "Lets the advantage slip",
                _ if wb >= 55.0 => "Gives back part of the advantage",
                _ => "Gives up some ground",
            };
            let ends = (contrast::leaf(&theirs), contrast::leaf(&best_line));
            // Material that changed hands on the way is a different story.
            let settled = quiet(&theirs.pos[ends.0]) && quiet(&best_line.pos[ends.1]) && balance(&theirs.pos[ends.0], us) == balance(&best_line.pos[ends.1], us);
            let both_give = !(0..best_line.len().min(8)).all(|k| (best_line.pos[k + 1].board().bishops() & best_line.pos[k + 1].board().by_color(us)).count() >= 2);
            let why_not = if settled { contrast::reasons(&theirs.pos[ends.0], &best_line.pos[ends.1], p, &theirs.pos[theirs.len().min(2)], us, &v) } else { vec![] };
            // A passed pawn that is taken on the next move is none.
            let gone = |r: &contrast::Reason| r.key == "passed" && r.text.split('{').skip(1).filter_map(|x| x.get(..2)?.parse::<Square>().ok()).any(|s| {
                let z = &theirs.pos[ends.0];
                z.board().role_at(s) == Some(Role::Pawn) && (exchange(z, s) > 0 || theirs.mv.iter().skip(ends.0).any(|y| victim_sq(*y) == Some(s)))
            });
            let why_not: Vec<_> = why_not.into_iter().filter(|r| !(r.key == "bishop_pair" && both_give) && !gone(r)).collect();
            let f: Vec<Fault> = f.into_iter().filter(|y| match y.tag {
                "moved_twice" => best.is_none_or(|b| orig(b) != orig(m)),
                // No use talking about development when the better move is no developing move either.
                "slow_pawn" => best.is_none_or(|b| b.role() != Role::Pawn || matches!(dest(b).file().to_u32(), 3 | 4)),
                "weak_king" => best.is_none_or(|b| b.role() != Role::Pawn) && !best_line.mv.iter().any(|y| uci(*y) == u),
                // The better line ends up with the same pawns.
                "doubled" => !y.hot.first().is_some_and(|s| best_line.pos.iter().take(8).any(|z| (z.board().pawns() & z.board().by_color(us)).into_iter().filter(|t| t.file() == s.file()).count() >= 2)),
                // The better line gives it up as well.
                "bishop_pair" => !both_give,
                _ => true,
            }).collect();
            // Could they have played it already?
            let could = theirs.mv.first().is_some_and(|r| pass(p).is_some_and(|z| z.legal_moves().iter().any(|&y| uci(y) == uci(*r) && if y.is_capture() { capture_gain(&z, y) >= 0 } else { exchange(&play(&z, y), dest(y)) <= 0 })));
            let anyway0 = theirs.mv.first().is_some_and(|r| best_line.mv.iter().skip(1).step_by(2).any(|y| dest(*y) == dest(*r) && y.role() == r.role()));
            let anyway = could || anyway0;
            let fault = f.iter().find(|b| !(anyway && matches!(b.tag, "gives_outpost" | "gives_file" | "loses_time")));
            let retake = prev.is_some_and(|(_, y)| y.is_capture() && m.is_capture() && m.to() == dest(y));
            // It is taken after the better move just the same.
            let falls_anyway = theirs.mv.first().is_some_and(|r| r.is_capture() && best_line.mv.get(1).is_some_and(|y| uci(*y) == uci(*r) && p.board().piece_at(dest(*r)) == q.board().piece_at(dest(*r))));
            let grab = if same_take || retake { 0 } else { capture_gain(p, m) };
            // The move stopped guarding something, or opened a line.
            let lost = cause(p, m, q, x.dp, &theirs, theirs.len().min(5), None, alt, &v).filter(|c| matches!(c.0, "left_guard" | "blocked_guard" | "opened_line" | "left_square" | "released_pin")).filter(|c| !matches!(c.0, "left_guard" | "blocked_guard") || (0..theirs.len().min(7)).step_by(2).any(|k| victim_sq(theirs.mv[k]).is_some_and(|x| c.1.contains(&sq(x))) && capture_gain(&theirs.pos[k], theirs.mv[k]) >= 1)).filter(|c| c.0 != "left_guard" || theirs.mv.first().is_none_or(|r| r.is_capture()) || theirs.mv.first().map(|r| uci(*r)) != best_line.mv.get(1).map(|r| uci(*r))).filter(|c| c.0 != "left_square" || !theirs.mv.first().is_some_and(|r| best_line.mv.iter().skip(1).step_by(2).any(|y| uci(*y) == uci(*r))));
            let there = |i: &ideas::Idea| i.line.as_ref().and_then(|l| first_prize(l, l.len())).is_none_or(|x| q.board().piece_at(x) == p.board().piece_at(x));
            let still = |i: &ideas::Idea| i.tag != "defends" || there(i) && i.line.as_ref().and_then(|l| l.mv.first()).is_some_and(|y| victim_sq(*y).is_none_or(|x| q.board().piece_at(x) == p.board().piece_at(x)) && x.dq.line_for(&uci(*y)).is_some_and(|z| x.dq.score().is_some_and(|b| b.win() - z.score.win() < 4.0)));
            let gains_time = |i: &ideas::Idea| i.tag != "attacks"
                || if i.text.starts_with("attacks the pawn") { best_line.mv.iter().take(7).step_by(2).any(|y| victim_sq(*y).is_some_and(|x| i.squares.contains(&x))) } else { best_line.mv.iter().skip(1).step_by(2).take(2).any(|r| i.squares.contains(&orig(*r))) };
            let real = |i: &ideas::Idea| !(i.tag == "center" && m.role() == Role::Pawn && (2..=5).contains(&dest(m).file().to_u32())) && !(i.tag == "takes" && best.is_some_and(|b| capture_gain(p, b) <= 0)) && !(later && i.tag == "recapture") && !(loss >= 15.0 && matches!(i.tag, "develop" | "center" | "castle" | "space" | "king_active" | "open_file" | "seventh" | "outpost" | "rook_behind" | "trade" | "queen_trade"));
            let idea = missed.first().filter(|i| i.w >= 58 && still(i) && gains_time(i) && real(i)).and_then(|i| missed_head(i).map(|h| (i, h)));
            let mut deep = None;
            let mut follow = None;
            let mut draw = false;
            if same_take {
                let pc = m.role() != best.unwrap().role();
                n.head = if retake { "Takes back the wrong way" } else if pc { "Takes with the wrong piece" } else { "Picks the wrong capture" }.into();
                n.tags.push("wrong_capture".into());
            } else if grab >= 3 {
                let r = m.capture().unwrap();
                n.head = format!("Taking the {} costs too much", role_name(r));
                n.tags.push("greedy".into());
                n.text.push(format!("The {} looks free, but {} more back with {}.", role_name(r), v.verb(them, "get", "gets"), mv(q, theirs.mv[0])));
            } else if let Some(r) = theirs.mv.first().copied().filter(|&r| r.is_capture() && !same_loss && !falls_anyway && {
                let g = capture_gain(q, r) - m.capture().map_or(0, val);
                g >= 3 && loss >= 5.0 && full <= -2 || g >= 2 && loss >= 10.0 && full <= -1
            }) {
                let x = victim_sq(r).unwrap();
                n.head = if x == dest(m) && m.capture() == Some(Role::Pawn) && full == 1 - val(r.capture().unwrap()) { format!("Loses a {} for a pawn", role_name(r.capture().unwrap())) } else { format!("Gives away the {}", role_name(r.capture().unwrap())) };
                n.tags.push("hanging".into());
                n.text.push(format!("{} takes {}, and {} too little back for it.", mv(q, r), the(q.board(), x), v.verb(us, "get", "gets")));
            } else if let Some(g) = &strike {
                n.head = g.head.clone();
                n.tags.push("allows_double".into());
                n.tags.push(serde_json::to_value(g.t.motif).unwrap().as_str().unwrap().into());
                n.text.push(upper(&g.text) + ".");
            } else if let Some((tag, text)) = lost {
                n.head = match tag { "left_guard" | "blocked_guard" => "Takes away protection", "opened_line" => "Opens a line", "released_pin" => "Lets go of a pin", _ if theirs.mv[0].role() == Role::Pawn => "Lets a pawn through", _ => "Leaves a square open" }.into();
                n.tags.push(tag.into());
                n.text.push(upper(&text) + ".");
                // Where the piece in question falls.
                let at = (0..theirs.len().min(5)).step_by(2).find(|&k| victim_sq(theirs.mv[k]).is_some_and(|x| x != dest(m) && n.text.last().unwrap().contains(&sq(x))));
                if let Some(k) = at.filter(|_| matches!(tag, "left_guard" | "blocked_guard" | "opened_line")) {
                    let y = mv(&theirs.pos[k], theirs.mv[k]);
                    n.text.push(if k == 0 { format!("Now {y} takes it.") } else { format!("After {}, {y} takes {}.", moves(&theirs, 0, k), the(theirs.pos[k].board(), victim_sq(theirs.mv[k]).unwrap())) });
                }
            } else if let Some(g) = &chance0 {
                n.head = g.head.clone();
                n.tags.push("missed_double".into());
            } else if let Some(b) = fault.filter(|b| b.w >= 60) {
                n.head = b.head.into();
                n.tags.push(b.tag.into());
                n.text.push(upper(&b.text) + ".");
                n.hot.extend(b.hot.iter().map(|s| s.to_string()));
                // What it comes to on the board, when the reply shows it.
                if matches!(b.tag, "weak_king" | "opens_king" | "slow_pawn" | "moved_twice" | "early_queen") && loss >= 10.0 && !b.text.contains('«') {
                    follow = pair.as_ref().and_then(|d| d.reply());
                }
            } else if let Some((i, h)) = idea {
                n.head = h;
                n.tags.push(format!("missed_{}", i.tag));
                if let (Some(l), "defends") = (&i.line, i.tag) {
                    n.text.push(format!("{} threatening {}, and this doesn't stop it.", v.verb_cap(them, "were", "was"), mv(q, l.mv[0])));
                    let t = tactics::find(l, l.len());
                    if let Some(t) = t.as_ref().filter(|t| t.ply == 0 && !matches!(t.motif, Motif::Hanging | Motif::Cheap | Motif::Outnumbered)) {
                        n.text.push(format!("{} {}.", mv(q, l.mv[0]), t.text));
                    }
                    n.shows.extend(show("threat", "Show the threat".into(), l, t.as_ref(), &v, None));
                }
            } else if let Some(r) = why_not.first().filter(|r| loss < 20.0 && (r.cost >= 26 || fault.is_none())) {
                n.head = r.head.into();
                n.tags.push(r.key.into());
                deep = Some(r);
            } else if let Some(b) = fault.filter(|b| b.w >= 42 && loss < 20.0) {
                n.head = b.head.into();
                n.tags.push(b.tag.into());
                n.text.push(upper(&b.text) + ".");
                n.hot.extend(b.hot.iter().map(|s| s.to_string()));
            } else if let Some(h) = missed.first().filter(|i| i.w >= 44 && !(i.tag == "takes" && i.w <= 57) && still(i) && gains_time(i) && real(i)).and_then(missed_head) {
                n.head = h;
                n.tags.push(format!("missed_{}", missed[0].tag));
            } else {
                n.head = swing.into();
                n.tags.push("positional".into());
            }
            // Checks without end: the other side gets away with a draw.
            if let Some(r) = theirs.mv.first().filter(|_| wb >= 58.0 && endless(&theirs) && x.dq.score().is_some_and(|s| s.mate().is_none() && s.cp() == 0)) {
                n.head = "Allows a draw by endless checks".into();
                n.tags.push("perpetual".into());
                n.text = vec![format!("{} can keep giving check, starting with {}, and that makes it a draw.", v.cap(them), mv(q, *r))];
                draw = true;
            }
            let mut plain = None;
            if fault.is_none_or(|b| b.w < 42 || !matches!(b.tag, "loses_time" | "gives_outpost" | "gives_file" | "king_chased")) {
                if let Some(r) = theirs.mv.first() {
                    let rq = &theirs.pos[1];
                    let t2 = Try { prev: Some((p, m)), p: q, m: *r, q: rq, dp: x.dq, dq: None, rest: &rest[1..], score: sa.flip(), sound: true };
                    let mut id: Vec<_> = ideas(&t2).into_iter().filter(|i| i.w >= 34 && i.tag != "only" && !(i.tag == "check" && i.text.starts_with("gets the king"))).collect();
                    let point: Vec<_> = id.iter().filter(|i| i.w >= 46 && matches!(i.tag, "attacks" | "double" | "pin" | "threatens" | "wins" | "outpost" | "seventh" | "takes" | "recapture")).cloned().collect();
                    let traded = r.is_capture() && capture_gain(q, *r) <= 0 && theirs.mv.get(1).is_some_and(|y| y.is_capture() && y.to() == r.to());
                    // Played after the better move as well, against the same pieces.
                    let hit: Vec<Square> = point.iter().take(1).flat_map(|i| i.squares.clone()).collect();
                    let same = |z: &Chess| hit.iter().all(|s| z.board().piece_at(*s) == q.board().piece_at(*s));
                    let twice = (1..best_line.len().min(4)).step_by(2).any(|k| uci(best_line.mv[k]) == uci(*r)) || (1..best_line.len().min(8)).step_by(2).any(|k| uci(best_line.mv[k]) == uci(*r) && same(&best_line.pos[k]))
                        || !hit.is_empty() && best_pos.as_ref().is_some_and(|b| same(b) && b.legal_moves().iter().any(|&y| uci(y) == uci(*r)));
                    // The same mate is threatened after the better move.
                    let mates = |z: &Chess| pass(&play(z, *r)).is_some_and(|t| t.legal_moves().iter().any(|&c| play(&t, c).is_checkmate()));
                    let both = mates(q) && best_pos.as_ref().is_some_and(|b| b.legal_moves().iter().any(|&y| uci(y) == uci(*r)) && mates(b));
                    plain = phrase(&point).filter(|s| !(both && s.contains("mate")) && (!twice || loss >= 20.0 && s.contains("mate")) && !traded && point.iter().any(|i| !matches!(i.tag, "takes" | "recapture"))).map(|s| {
                        let s = if s.contains("attacks the ") && s.ends_with(", which nothing protects") { s.replacen("attacks the ", if s.contains("attacks the queen") { "attacks the " } else { "attacks the undefended " }, 1).replace(", which nothing protects", "") } else { s };
                        format!("{} can answer with {}, which {s}.", v.cap(them), mv(q, *r))
                    });
                    // Only worth saying when the reply does something the move made possible.
                    if traded || id.first().is_some_and(|i| i.tag == "recapture" || i.tag == "check" || i.tag == "defends" && i.text.starts_with("gets the") || i.w < 46 || matches!(i.tag, "develop" | "center" | "castle" | "trade" | "space" | "takes" | "covers")) {
                        id.clear();
                    }
                    let r2 = mv(q, *r);
                    let anyway = best_line.mv.iter().skip(1).step_by(2).take(4).any(|y| uci(*y) == uci(*r)) || x.extra.best.as_ref().is_some_and(|d| d.lines.iter().take(1).any(|l| l.pv.first() == Some(&uci(*r))));
                    let gone = theirs.mv.first().is_some_and(|r| best_pos.as_ref().is_some_and(|b| !b.legal_moves().iter().any(|&y| uci(y) == uci(*r)))) || missed.iter().any(|i| i.tag == "prevents");
                    let idle = could && gone && !anyway0 && id.first().is_some_and(|i| i.w >= 74 && matches!(i.tag, "pin" | "attacks" | "double" | "threatens" | "wins") && !i.squares.contains(&dest(m)));
                    let swap = id.first().is_some_and(|i| i.tag == "trade" || i.tag == "defends") && id.iter().any(|i| i.tag == "trade");
                    let free = id.first().is_some_and(|i| matches!(i.tag, "seventh" | "outpost" | "open_file" | "half_open")) && best_pos.as_ref().is_some_and(|b| b.legal_moves().iter().any(|&y| uci(y) == uci(*r) && exchange(&play(b, y), dest(y)) <= 0));
                    if anyway || free || could && !idle && !id.first().is_some_and(|i| i.squares.contains(&dest(m))) && (r.capture().is_none() || swap) {
                        id.clear();
                    }
                    if let Some(s) = phrase(&id).filter(|_| !n.text.iter().any(|t| t.contains(&r2))) {
                        let s = if s.contains("attacks") { s } else { s.replace(", which nothing protects", " for free") };
                        // One "which" is enough.
                        let s = s.find(", which is attacked").map_or(s.clone(), |k| s[..k].to_string());
                        n.text.push(if idle { format!("It doesn't stop {r2}, which {s}.") } else { format!("It lets {} play {r2}, which {s}.", v.who(them)) });
                    }
                }
            }
            if let Some(s) = strikes(&theirs, 0).filter(|s| strike.is_none() && loss >= 8.0 && !n.text.iter().any(|t| t.contains("at the same time") || t.contains(" forks ")) && !s.is_empty()) {
                // "It lets X play Y" and "Y attacks two things" are one thought.
                n.text.retain(|t| !((t.starts_with("It lets") || t.starts_with("It doesn't stop ")) && !s.starts_with("After")));
                n.text.push(s);
                if n.head == swing || n.tags.iter().any(|t| t == "missed_attacks") {
                    n.head = "Allows a double attack".into();
                    n.tags.push("allows_double".into());
                }
            }
            if same_loss && hp.net <= -3 {
                if let Some(r) = theirs.mv.first().filter(|r| !n.text.iter().any(|t| t.contains(&mv(q, **r))) && victim_sq(**r) == first_prize(&theirs, hp.ply.max(2) - 1) && best_line.mv.get(1).is_some_and(|y| uci(*y) == uci(**r))) {
                    n.text.push(format!("{} was coming anyway, so that isn't the problem.", mv(q, *r)));
                }
            }
            if let Some(c) = comeback(&theirs, sa.flip()).filter(|_| strike.is_none() && !n.text.iter().any(|t| t.contains("at the same time"))) {
                let r2 = mv(q, theirs.mv[0]);
                n.text.retain(|t| !t.contains(&r2));
                n.text.insert(0, format!("It lets {} play {r2}. {}.", v.who(them), upper(&c)));
                if n.head == swing || n.tags.iter().any(|t| matches!(t.as_str(), "isolated" | "doubled" | "weak_king" | "opens_king")) {
                    n.text.retain(|t| !t.starts_with("The pawn on") && !(t.starts_with("It leaves ") && t.contains("doubled")));
                    n.head = if c.ends_with("goes after the king") { "Allows a winning sacrifice" } else { "Allows a tactic" }.into();
                    n.tags.push("allows_double".into());
                }
            }
            refuted(&mut n);
            if let Some(r) = deep {
                // A pawn that is there already does not have to be waited for.
                let there = r.key == "passed" && r.text.split_once('{').and_then(|x| x.1.get(..2)?.parse::<Square>().ok()).is_some_and(|s| q.board().role_at(s) == Some(Role::Pawn));
                n.text.push(format!("{}.", upper(&if there { r.text.replacen(" has ", " now has ", 1).replacen(" have ", " now have ", 1) } else { soon(&r.text) })));
                if why_not.len() > 1 && why_not[1].cost >= 26 && why_not[1].key != r.key && !matches!((r.key, why_not[1].key), ("room", _) | (_, "room")) {
                    let last = n.text.pop().unwrap();
                    n.text.push(format!("{}, and {}.", last.trim_end_matches('.'), why_not[1].text));
                }
            }
            let vague = n.head == swing;
            let empty = n.text.iter().all(|t| t.starts_with("It lets") || t.starts_with("It doesn't stop "));
            let duel = duel.as_ref().filter(|d| !draw && strike.is_none() && empty && (!d.needs || clear(d)) && if vague && bare { d.w >= 36 || d.w >= 14 && (matches!(d.tag, "opens_king" | "castling" | "fork" | "remover") || d.tag == "takes" && full <= -1 && haul(&best0, us, 10).net >= 0) } else { (vague || bare) && sure(d) });
            if let Some(d) = duel {
                // What is there stays where it already tells the same story.
                let told = d.tag != "missed" && n.text.iter().any(|t| t.contains(&d.reply)) && n.tags.iter().any(|t| matches!(t.as_str(), "left_guard" | "blocked_guard" | "opened_line" | "hanging" | "king_chased"));
                if !told {
                    n.head = d.head.clone();
                    n.tags.push(d.tag.into());
                    n.text = vec![d.first.clone()];
                    n.hot = d.hot.iter().map(|s| s.to_string()).collect();
                    if d.tag == "missed" {
                        n.text.extend(d.second.clone());
                    }
                }
            }
            // No reason found: at least what the best reply does.
            if let Some(t) = plain.or_else(|| pair.as_ref().filter(|_| loss >= 10.0).and_then(|d| d.reply())).filter(|_| n.text.is_empty()) {
                n.text.push(t);
            }
            if let Some(t) = follow.filter(|_| duel.is_none() && n.text.len() == 1) {
                n.text.push(t);
            }
            if state(wb) != state(wa) && duel.is_none() && (n.text.is_empty() && !(loss < 6.0 && (wb < 30.0 || wa > 70.0) && phrase(&missed).is_some()) || loss >= 10.0) {
                n.text.push(shift(wb, wa, us, &v));
            }
            reply_arrow(&mut n);
            better(&mut n, "was better");
            let l = if let Some(g) = &strike { theirs0.cut(g.ply) } else if deep.is_some() { theirs.cut(ends.0) } else { calm(&theirs, 6) };
            let fair = Some(us.fold_wb(wa, 100.0 - wa));
            n.shows.extend(show("punish", format!("Show what follows {}", n.san), &l, strike.as_ref().map(|g| &g.t), &v, Some(p)).map(|mut s| { s.end = outcome(&l, &v, Some(p), fair); s }));
            refuted_show(&mut n);
        }
        if let Some(t) = &fell {
            n.tags.push("fell_for_trap".into());
            if !n.head.starts_with("Allows mate") {
                n.head = if t.bait { "Takes the bait".into() } else { "Walks into a trap".into() };
            }
            n.text.insert(0, if t.bait { format!("{} was a trap, and {} walked into it.", prev.map(|(pp, pm)| mv(pp, pm)).unwrap_or_default(), v.who(us)) } else { format!("This misses the idea behind {}.", prev.map(|(pp, pm)| mv(pp, pm)).unwrap_or_default()) });
        }
        if let (Some(c), true) = (chance, class != Class::Inaccuracy) {
            if c >= 0.22 {
                n.aside.push(format!("{} rated around {} play this too.", upper(&one_in(c)), x.elo / 100 * 100));
                n.tags.push("natural".into());
            }
        }
        if let (Some(s), Some(c)) = (x.spent, x.clock) {
            if s <= 3.0 && c >= 60.0 && class != Class::Inaccuracy && x.i > 12 {
                n.aside.push(format!("Played in {}, with {} left.", secs(s), secs(c)));
                n.tags.push("rushed".into());
            }
        }
        return n;
    }

    // --- good moves
    let said = phrase(&why);
    let main = said.clone().map(|s| if s.starts_with("is ") { format!("It's{}.", &s[2..]) } else { format!("It {s}.") });
    let after = theirs.clone();
    let push_line = |n: &mut Note, i: &ideas::Idea| {
        if let Some(l) = &i.line {
            let t = tactics::find(l, l.len());
            let label = match i.tag {
                "threatens" => "Show the threat",
                "defends" => "Show what it stops",
                _ => "Show how it wins",
            };
            n.shows.extend(show(if i.tag == "threatens" { "threat" } else if i.tag == "defends" { "stopped" } else { "wins" }, label.into(), l, t.as_ref(), &v, None));
        }
    };
    match class {
        Class::Brilliant => {
            let s = sac.as_ref().unwrap();
            let (l, sc) = accept.as_ref().unwrap();
            n.tags.push("sacrifice".into());
            let role = role_name(s.role);
            n.head = format!("Sacrifices the {}", role);
            let mate = sc.mate().filter(|&k| k > 0);
            let h = haul(l, us, 13);
            let first = mv(q, l.mv[0]);
            let settle = if mate.is_some() { l.len() } else if h.net >= 1 || h.net > -s.cost { h.ply } else { l.len().min(8) };
            let shown = if let Some(k) = mate { l.cut((k as usize) * 2 + 1) } else { l.cut(settle.max(2)) };
            let t = tactics::find(&shown.tail(1), shown.len());
            let pay = if let Some(k) = mate {
                if shown.mates() {
                    let how = tactics::mate_pattern(shown.last(), *shown.mv.last().unwrap()).1;
                    if k == 1 { format!("If {first}, {}", is_mate(&mv(&l.pos[1], l.mv[1]), &how)) } else { format!("If {first}, {} forces mate in {k}, and {}.", mv(&l.pos[1], l.mv[1]), mate_end(&how)) }
                } else {
                    format!("If {first}, {} forces mate in {k}.", mv(&l.pos[1], l.mv[1]))
                }
            } else if let Some(t) = t.as_ref().filter(|t| t.ply == 0) {
                format!("If {first}, {} {}.", mv(&l.pos[1], l.mv[1]), t.text)
            } else if balance(shown.last(), us) > balance(p, us) && l.len() > 1 {
                format!("If {first}, {} wins it all back and more.", mv(&l.pos[1], l.mv[1]))
            } else if l.len() > 1 {
                // What comes in for the piece, when it is not even.
                let got = invert(&swap(&shown, p));
                let name = name_haul(&got);
                let lead = mv(&l.pos[1], l.mv[1]);
                if got.net > -s.cost && name.contains(" for ") && name.ends_with(role) {
                    format!("If {first}, {lead} follows, and {} {name}.", v.verb(us, "get", "gets"))
                } else {
                    match state(wa) {
                        "winning" | "clearly better" | "slightly better" => format!("If {first}, {lead} follows, and {} still {} without the {role}.", v.verb(us, "are", "is"), state(wa)),
                        _ => format!("If {first}, {lead} follows, and {} active pieces make up for the lost {role}.", v.whose(us)),
                    }
                }
            } else {
                String::new()
            };
            if let Some(i) = why.iter().find(|i| matches!(i.tag, "threatens" | "mate" | "wins")) {
                n.text.push(upper(&i.text) + ".");
            }
            if !pay.is_empty() {
                n.text.push(pay);
            }
            n.arrows.push(Arrow { from: orig(l.mv[0]).to_string(), to: dest(l.mv[0]).to_string(), kind: "threat" });
            let t2 = t.map(|mut t| { t.ply += 1; t });
            n.shows.extend(show("accept", format!("Show what happens if the {role} is taken"), &shown, t2.as_ref(), &v, Some(p)));
            // The best reply, when it is something else.
            if x.dq.lines.first().is_some_and(|b| b.pv.first() != Some(&uci(s.take))) && !after.is_empty() {
                let hh = haul(&after, us, 11);
                let c = after.cut(if hh.net != 0 { hh.ply.max(1) } else { 5 });
                n.text.push(format!("The best answer is {}, leaving the {role} alone.", mv(q, after.mv[0])));
                n.shows.extend(show("decline", "Show the best defence".into(), &c, None, &v, Some(p)));
            }
            if let Some(c) = chance.filter(|&c| c < 0.12) {
                n.aside.push(format!("{} rated around {} find this.", upper(&one_in(c)), x.elo / 100 * 100));
            }
        }
        Class::Great => {
            n.tags.push("only_move".into());
            let sec = second.unwrap();
            // The alternative people would actually have tried.
            let alt = x.dp.human.iter().filter(|h| h.0 != u && h.1 >= 0.1).filter_map(|h| x.dp.line_for(&h.0).map(|l| (h.1, l))).filter(|(_, l)| wa - l.score.win() >= 11.0).max_by(|a, b| a.0.total_cmp(&b.0));
            let (ac, al) = alt.map_or((None, sec), |(c, l)| (Some(c), l));
            let l = Line::from_uci(p, &al.pv);
            let ha = believable(&l, us, al.score.win());
            let what = if let Some(k) = al.score.mate().filter(|&k| k < 0) {
                format!("runs into mate in {}", -k)
            } else if wa >= 65.0 && (43.0..58.0).contains(&al.score.win()) {
                "only keeps things about even".to_string()
            } else if ha.net <= -1 && ha.ply <= 10 {
                format!("loses {}", name_haul(&invert(&ha)))
            } else if hb.net > ha.net && hb.net >= 1 {
                "lets the chance slip".into()
            } else if al.score.win() < 43.0 && wa >= 43.0 {
                format!("leaves {} {}", v.who(us), state(al.score.win()))
            } else {
                "lets the chance slip".into()
            };
            let settle = if al.score.mate().is_some() { l.len() } else if ha.net <= -1 { ha.ply } else { l.len().min(6) };
            n.head = match () {
                _ if wa >= 70.0 && al.score.win() < 65.0 => "The only winning move".into(),
                _ if wa < 60.0 && al.score.win() < 35.0 => if wa < 38.0 { "The only move that keeps it alive" } else { "The only move that saves the game" }.into(),
                _ => "The only good move".into(),
            };
            n.text.extend(main.clone());
            let name = mv(p, l.mv[0]);
            n.text.push(match ac {
                Some(c) if c >= 0.2 => format!("{name} looks natural, but it {what}."),
                Some(_) if al.pv.first() != sec.pv.first() => format!("{name} was tempting too, but it {what}."),
                _ => format!("The next best move, {name}, {what}."),
            });
            if let Some(i) = why.iter().find(|i| i.line.is_some()) {
                push_line(&mut n, i);
            }
            let lc = l.cut(settle);
            let t = if lc.len() > 1 { tactics::find(&lc.tail(1), settle).map(|mut t| { t.ply += 1; t }) } else { None };
            n.shows.extend(show("alternative", format!("Show why not {}", san(p, l.mv[0])), &lc, t.as_ref(), &v, None));
            if let Some(c) = chance.filter(|&c| c < 0.15) {
                n.aside.push(format!("{} rated around {} find this.", upper(&one_in(c)), x.elo / 100 * 100));
            }
        }
        Class::Forced => {
            n.head = "The only legal move".into();
            if let Some(s) = main.filter(|_| why.first().is_some_and(|i| i.w >= 85 && i.tag != "recapture")) {
                n.text.push(s);
            }
        }
        Class::Book => {
            n.head = x.book.filter(|b| !b.is_empty()).unwrap_or("Opening theory").to_string();
            why.retain(|i| i.w <= 130);
            n.text.extend(phrase(&why).map(|s| format!("It {s}.")));
        }
        _ => {
            // The checks go on for ever, and anything else loses.
            let saves = is_best && endless(&Line::with(p, m, rest)) && x.dp.score().is_some_and(|s| s.mate().is_none() && s.cp() == 0) && x.dp.lines.get(1).is_some_and(|l| l.score.win() < 40.0);
            if saves {
                n.head = "Saves the game with a draw".into();
                n.text.push(format!("{} can keep giving check, so {} can't make progress.", v.cap(us), v.who(them)));
                n.tags.push("perpetual".into());
            } else if let Some((a, b)) = ideas::pick(&why) {
                let (mut head, mut body) = headline(a, &hp);
                // A prize without a word on how: the double attack is the how.
                if a.tag == "wins" && body.is_none() {
                    body = why.iter().find(|i| i.tag == "double").map(|i| format!("It {}.", i.text));
                }
                // The threat to take what the text has taken already.
                let b = b.filter(|b| !(b.tag == "threatens" && body.is_some() && !b.squares.is_empty() && b.squares.iter().all(|s| body.as_ref().unwrap().contains(&sq(*s)))));
                // Only evening up what was lost before.
                let had = balance(p, us);
                if head.starts_with("Wins a") && had < 0 && (-1..=0).contains(&(had + hp.net)) && !head.contains(" for ") {
                    head = head.replacen("Wins ", "Wins back ", 1);
                }
                n.head = head;
                n.text.extend(body.map(|t| t.strip_prefix("It comes out ").map_or(t.clone(), |x| format!("{} {x}", v.verb_cap(us, "come out", "comes out")))));
                n.text.extend(b.map(|b| {
                    let t = b.short.as_ref().unwrap_or(&b.text);
                    // The same capture, with one more point to it.
                    match t.strip_prefix("takes the ").filter(|_| b.tag == "defends" && m.is_capture()).and_then(|r| r.split_once(' ')) {
                        Some((_, r)) if r.starts_with("before it can ") => format!("{} was about to {}.", upper(&the(p.board(), victim_sq(m).unwrap())), &r["before it can ".len()..]),
                        Some((what, r)) if r.starts_with("that was ") => { let _ = what; format!("{} was {}.", upper(&the(p.board(), victim_sq(m).unwrap())), &r[9..]) },
                        _ => format!("It also {t}."),
                    }
                }));
            }
            if let Some(i) = why.iter().find(|i| i.line.is_some()) {
                push_line(&mut n, i);
                n.hot.extend(i.squares.iter().map(|s| s.to_string()));
                if let (Some(l), "threatens") = (&i.line, i.tag) {
                    n.arrows.push(Arrow { from: orig(l.mv[0]).to_string(), to: dest(l.mv[0]).to_string(), kind: "threat" });
                }
            }
            if loss >= 2.5 && class != Class::Tricky {
                better(&mut n, "was a little stronger");
            }
        }
    }
    if class == Class::Brilliant {
        if let (Some(t), Some(s)) = (&tp, &sac) {
            if uci(t.reply) == uci(s.take) {
                n.tags.push("trap".into());
                n.aside.push(format!("{} would take the {}.", upper(&one_in(t.chance)), role_name(s.role)));
            }
        }
    }
    if let Some(t) = tp.as_ref().filter(|t| class != Class::Brilliant || sac.as_ref().is_none_or(|s| uci(s.take) != uci(t.reply))) {
        let settle = if t.mate.is_some() { t.line.len() } else { t.haul.ply };
        let l = t.line.cut(settle);
        let tac = tactics::find(&l.tail(1), settle);
        let r = mv(q, t.reply);
        let punish = mv(&l.pos[1], l.mv[1]);
        let gain = match (t.mate, &tac) {
            (Some(k), _) => if k == 1 { format!("{punish} is mate") } else { format!("{punish} forces mate in {k}") },
            _ if l.mv[0].is_capture() && l.mv[1].to() == dest(l.mv[0]) => format!("{punish} takes back, and {} won {}", v.verb(us, "have", "has"), name_haul(&t.haul)),
            (None, Some(x)) if x.ply == 0 => format!("{punish} {}", x.text),
            _ => format!("{punish} wins {}", name_haul(&t.haul)),
        };
        // A threat the other side may overlook is not a trap.
        let plain = why.iter().filter(|i| i.tag == "threatens").filter_map(|i| i.line.as_ref()).any(|y| uci(y.mv[0]) == uci(l.mv[1]));
        let who = format!("{} rated around {}", one_in(t.chance), x.elo / 100 * 100);
        // The same two moves were already explained.
        let told = class != Class::Tricky && n.text.iter().any(|t| t.contains(&r) && t.contains(&punish) || t.contains("can't take back") && t.contains(&punish));
        if !told { n.text.push(match (plain, class == Class::Tricky) {
            (true, _) => format!("{} would miss this and play {r}, and then {gain}.", upper(&who)),
            (_, true) => format!("{} would answer {r}, and then {gain}.", upper(&who)),
            _ => format!("It's also a trap: {who} would answer {r}, and then {gain}."),
        }); }
        n.tags.push("trap".into());
        if class == Class::Tricky {
            n.head = if plain { "Makes a sneaky threat" } else { "Sets a trap" }.into();
            if loss >= 5.0 {
                n.text.push("There was a stronger move, but this one is hard to answer.".into());
                better(&mut n, "was stronger");
            }
        }
        let t2 = tac.map(|mut t| { t.ply += 1; t });
        n.shows.insert(0, show("trap", if plain { "Show the threat" } else { "Show the trap" }.into(), &l, t2.as_ref(), &v, Some(p)).unwrap());
        n.arrows.push(Arrow { from: orig(t.reply).to_string(), to: dest(t.reply).to_string(), kind: "threat" });
    }
    n
}

/// The headline for a move whose fault is that it passes something up.
fn missed_head(i: &ideas::Idea) -> Option<String> {
    if i.tag == "takes" {
        let what = i.text.strip_prefix("takes the ")?.split(' ').next()?;
        return Some(format!("Misses a chance to take the {what}"));
    }
    if i.tag == "only" {
        return Some("Misses the only defence".into());
    }
    Some(match i.tag {
        "attacks" if i.text.starts_with("attacks the pawn") => "Leaves a weak pawn alone",
        "attacks" => "Misses a chance to gain time",
        "double" => "Misses a double attack",
        "threatens" if i.text.contains("mate") => "Misses a chance to threaten mate",
        "threatens" => "Misses a strong threat",
        "defends" => "Ignores a threat",
        "recapture" => "Doesn't take back",
        "pin" => "Misses a pin",
        "outpost" => "Misses a strong square",
        "passer" | "push_passer" => "Misses a passed pawn",
        "seventh" => "Misses the seventh rank",
        "open_file" => "Misses the open file",
        "castle" => "Puts off castling",
        "develop" => "Puts off development",
        "center" => "Leaves the centre alone",
        "rook_behind" => "Leaves the passed pawn alone",
        "trade" | "queen_trade" => "Passes up a good trade",
        "king_active" | "king_hunts" | "king_stops" => "The king should come closer",
        "wins" => "Misses a chance to win material",
        _ => return None,
    }.into())
}

/// Pawns that promote are not "won" or "lost".
fn polish(n: &mut Note) {
    let fix = |s: &mut String| {
        if s.contains("a new queen") {
            for (a, b) in [("wins a new queen", "gets a new queen"), ("win a new queen", "get a new queen"), ("won a new queen", "got a new queen"), ("Wins a new queen", "Gets a new queen"), ("Loses a new queen", "Lets a pawn promote"), ("Misses a new queen", "Misses a chance to promote"), ("to win a new queen", "to promote"), ("also loses a new queen", "also lets a pawn promote")] {
                *s = s.replace(a, b);
            }
        }
    };
    fix(&mut n.head);
    if n.head.starts_with("Lets a pawn promote") {
        n.head = "Lets a pawn promote".into();
    }
    n.text.iter_mut().for_each(fix);
    for s in &mut n.shows {
        fix(&mut s.label);
        fix(&mut s.end);
        s.steps.iter_mut().for_each(|x| fix(&mut x.say));
    }
}

pub fn note(x: &Input) -> Note {
    let mut n = write(x);
    sooner(x, &mut n);
    held(x, &mut n);
    polish(&mut n);
    crate::plain::finish(&mut n, &Voice { you: x.you }, if x.i % 2 == (x.line.pos[0].turn() == Color::Black) as usize { Color::White } else { Color::Black });
    n
}

/// Where a prize falls that the move itself does not take.
fn later(l: &Line, prize: &str) -> Option<String> {
    let won = prize.split(" for ").next().unwrap_or(prize);
    // The biggest thing that falls, not whatever is taken last.
    let k = (2..l.len()).step_by(2).filter(|&k| l.mv[k].capture().is_some_and(|r| won.contains(role_name(r))) && capture_gain(&l.pos[k], l.mv[k]) >= 1).min_by_key(|&k| -val(l.mv[k].capture().unwrap()))
        // Taking back in a trade is not how it was won.
        .or_else(|| l.len().checked_sub(1).filter(|&k| k >= 2 && k % 2 == 0 && l.mv[k].capture().is_some_and(|r| r != Role::Pawn && !l.mv[k - 1].capture().is_some_and(|g| val(g) >= val(r)))))?;
    let (z, y) = (&l.pos[k], l.mv[k]);
    let what = the(z.board(), victim_sq(y)?);
    Some(format!("After {}, {} takes {what}.", moves(l, 1, k), mv(z, y)))
}

/// "Why can't I just take it?" Because the piece that looks at it is pinned.
fn held(x: &Input, n: &mut Note) {
    let why = |z: &Chess, m: Move| -> Option<String> {
        let (y, a) = (play(z, m), dest(m));
        if y.is_checkmate() || y.legal_moves().iter().any(|r| r.is_capture() && r.to() == a) {
            return None;
        }
        let (b, them) = (y.board(), y.turn());
        let near = b.attacks_to(a, them, b.occupied());
        let pin = pins(b, them).into_iter().find(|x| near.contains(x.pinned) && is_king(b, x.behind))?;
        Some(format!("{} can't take the {} because it's pinned to {} by {}.", upper(&the(b, pin.pinned)), role_name(b.role_at(a)?), the(b, pin.behind), the(b, pin.pinner)))
    };
    let (p, q) = (&x.line.pos[x.i], &x.line.pos[x.i + 1]);
    let told = |t: &str, u: &str| t.match_indices(&format!("|{u}")).any(|(i, _)| {
        let rest = &t[i..];
        rest.split_once('»').is_some_and(|(_, r)| [" takes ", " forks ", " attacks ", " gives check"].iter().any(|w| r.starts_with(w)))
    });
    if n.text.iter().any(|t| t.contains("pinned") || t.contains("can't take")) {
        return;
    }
    for (z, d) in [(q, x.dq), (p, x.dp)] {
        let Some(l) = d.lines.first().map(|l| Line::from_uci(z, &l.pv)) else { continue };
        for k in (0..l.len().min(3)).step_by(2) {
            let u = uci(l.mv[k]);
            if let Some(t) = n.text.iter_mut().find(|t| !t.starts_with("If ") && told(t, &u)) {
                if let Some(s) = why(&l.pos[k], l.mv[k]) {
                    *t = format!("{t} {s}");
                    return;
                }
            }
        }
    }
    let m = x.line.mv[x.i];
    if n.text.iter().any(|t| ["It takes ", "It forks ", "It gives check and attacks "].iter().any(|w| t.starts_with(w))) || ["Forks ", "Takes ", "Wins "].iter().any(|w| n.head.starts_with(w)) {
        n.text.extend(why(p, m));
    }
}

/// Mated anyway, but sooner than necessary.
fn sooner(x: &Input, n: &mut Note) {
    let Some(k) = x.dq.score().and_then(|s| s.mate()) else { return };
    // No mate in sight before, but nothing left to save either.
    let j = x.dp.score().map_or(0, |s| s.mate().unwrap_or(if s.win() < 12.0 { -99 } else { 0 }));
    let (p, q) = (&x.line.pos[x.i], &x.line.pos[x.i + 1]);
    let Some(b) = x.dp.lines.first().and_then(|l| from_uci(p, l.pv.first()?)) else { return };
    if j >= 0 || k <= 0 || k > 3 || -j < k + 2 || uci(b) == uci(x.line.mv[x.i]) || matches!(n.class, Class::Forced | Class::Tricky | Class::Brilliant | Class::Great) {
        return;
    }
    let v = Voice { you: x.you };
    let l = Line::from_uci(q, &x.dq.lines[0].pv);
    n.class = Class::Good;
    n.head = if k == 1 { "Allows mate next move".into() } else { format!("Allows mate in {k}") };
    n.text = vec![if j == -99 { "The position was lost anyway, but this ends it at once.".to_string() } else { format!("It was mate in {} anyway, but this makes it quicker.", -j) }];
    n.better = None;
    n.aside.retain(|t| t.starts_with("Played"));
    n.tags = vec!["allows_mate".into()];
    n.text.push(if k == 1 || !l.mates() { format!("{} would have held out longer.", mv(p, b)) } else { format!("Now {} forces mate. {} would have held out longer.", mv(q, l.mv[0]), mv(p, b)) });
    n.shows = show("punish", format!("Show how {} mate", v.verb(q.turn(), "give", "gives")), &cut_mate(&l, k), None, &v, None).into_iter().collect();
}

/// The headline for a good move, and what is left to say about it.
fn headline(i: &ideas::Idea, h: &Haul) -> (String, Option<String>) {
    let t = i.text.as_str();
    let full = || Some(format!("It {t}."));
    match i.tag {
        "checkmate" => ("Checkmate".into(), Some(upper(t) + ".")),
        "wins" if t.starts_with("pushes the pawn, and nothing") => ("This pawn can't be stopped".into(), t.split_once(" promoting on ").map(|x| format!("It will promote on {}.", x.1))),
        "wins" => {
            let prize = name_haul(h);
            let how = t.strip_suffix(&format!(", winning {prize}")).unwrap_or(t);
            (format!("Wins {prize}"), if t.starts_with("wins ") { i.line.as_ref().and_then(|l| later(l, &prize)) } else { Some(format!("It {how}.")) })
        }
        "recapture" => ("Takes back".into(), t.split_once(" and comes out ").map(|x| format!("It comes out {}.", x.1))),
        "only" => ("The only move that avoids mate".into(), None),
        // Short enough to be the headline itself.
        _ if ideas::plain_len(t) <= 46 && !t.contains(',') || i.tag == "attacks" && t.ends_with(", which nothing protects") => (upper(t), None),
        "threatens" if t.starts_with("threatens mate in ") => t.split_once(", starting with ").map_or((upper(t), None), |x| (upper(x.0), Some(format!("It starts with {}.", x.1)))),
        "castle" => ("Gets the king to safety".into(), Some("It also brings the rook into the game.".into())),
        "defends" => ("Stops the threat".into(), full()),
        "threatens" => (if t.contains("mate") { "Threatens mate" } else { "Threatens to win material" }.into(), full()),
        "double" => ("Attacks two pieces at once".into(), full()),
        "outpost" => ("Puts the knight on a strong square".into(), Some("No pawn can chase it away from there.".into())),
        "half_open" => (t.split(',').next().map(upper).unwrap_or_default(), t.split_once(", where it ").map(|x| format!("It {} there.", x.1))),
        "seventh" => (upper(t), None),
        "push_passer" => ("Pushes the passed pawn".into(), t.split_once(", now ").map(|x| format!("It's now {}.", x.1))),
        "king_active" => ("Brings the king into the game".into(), Some("In an endgame the king belongs near the centre.".into())),
        "trade" => (upper(t.split(',').next().unwrap_or(t)), t.split_once(", ").map(|_| "Trades help the side that's ahead.".into())),
        "attacks" => ("Gains time".into(), full()),
        "pin" => ("Pins a piece".into(), full()),
        "develop" => (upper(i.short.as_deref().unwrap_or(t)), None),
        _ => (upper(t), None),
    }
}

pub fn secs(s: f32) -> String {
    if s < 1.0 {
        return "less than a second".into();
    }
    if s < 60.0 {
        let n = s.round().max(1.0) as i32;
        return format!("{n} second{}", if n == 1 { "" } else { "s" });
    }
    let m = (s / 60.0).round() as i32;
    format!("{m} minute{}", if m == 1 { "" } else { "s" })
}

