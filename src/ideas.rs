//! What a move is for. Every idea is a verb phrase with the move as its subject,
//! so the same text serves the move played, the move missed and the steps of a line.

use crate::{analysis::PosData, board::*, engine::{PvLine, Score}, tactics::{self, the, Motif}};
use shakmaty::{attacks, Bitboard, Chess, Color, Move, Position, Role, Square};

#[derive(Clone, Debug)]
pub struct Idea {
    pub w: i32,
    pub tag: &'static str,
    pub text: String,
    /// A shorter form for when another idea comes first.
    pub short: Option<String>,
    pub squares: Vec<Square>,
    /// The threat or gain as a line to play through, with who moves first already set up.
    pub line: Option<Line>,
}

pub struct Try<'a> {
    pub prev: Option<(&'a Chess, Move)>,
    pub p: &'a Chess,
    pub m: Move,
    pub q: &'a Chess,
    pub dp: &'a PosData,
    pub dq: Option<&'a PosData>,
    /// Best play after the move.
    pub rest: &'a [String],
    /// Score after the move, from the mover's side.
    pub score: Score,
    /// The engine's own choice: a piece it leaves to be taken cannot really be taken.
    pub sound: bool,
}

pub fn center() -> Bitboard {
    Bitboard::from_square(Square::D4) | Bitboard::from_square(Square::E4) | Bitboard::from_square(Square::D5) | Bitboard::from_square(Square::E5)
}

pub fn undeveloped(p: &Chess, c: Color) -> usize {
    let b = p.board();
    let r = Bitboard::from_rank(home_rank(c));
    let mut n = 0;
    for f in [1u32, 2, 5, 6] {
        let s = Square::from_coords(shakmaty::File::new(f), home_rank(c));
        let role = if f == 1 || f == 6 { Role::Knight } else { Role::Bishop };
        if (b.by_color(c) & b.by_role(role) & r).contains(s) {
            n += 1;
        }
    }
    n
}

pub fn is_home_square(r: Role, s: Square, c: Color) -> bool {
    if s.rank() != home_rank(c) {
        return false;
    }
    let f = s.file().to_u32();
    match r {
        Role::Knight => f == 1 || f == 6,
        Role::Bishop => f == 2 || f == 5,
        Role::Rook => f == 0 || f == 7,
        Role::Queen => f == 3,
        Role::King => f == 4,
        Role::Pawn => false,
    }
}

pub fn sq(s: Square) -> String {
    format!("{{{s}}}")
}

pub fn file_open(p: &Chess, s: Square) -> bool {
    (p.board().pawns() & file_bb(s.file())).is_empty()
}

fn half_open(p: &Chess, s: Square, c: Color) -> bool {
    (pawns(p.board(), c) & file_bb(s.file())).is_empty()
}

pub fn small(n: usize) -> String {
    ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"].get(n).map_or(n.to_string(), |s| s.to_string())
}

/// The piece a line goes after first: the first capture that wins something, or the mated king.
pub fn first_prize(l: &Line, upto: usize) -> Option<Square> {
    for k in (0..upto.min(l.len())).step_by(2) {
        if l.mv[k].is_capture() && capture_gain(&l.pos[k], l.mv[k]) > 0 {
            return victim_sq(l.mv[k]);
        }
    }
    None
}

/// A threat worth talking about: what the side that just moved would do with another move.
pub struct Threat {
    pub line: Line,
    pub mate: Option<i32>,
    pub haul: Haul,
    pub tactic: Option<tactics::Tactic>,
}

/// `now`: the winning chances of the threatening side when the other side does not pass.
pub fn threat(p: &Chess, d: &PosData, now: f64) -> Option<Threat> {
    let t = d.threat.as_ref()?;
    let q = pass(p)?;
    let l = Line::from_uci(&q, &t.pv);
    if l.is_empty() || l.mv[0].is_castle() {
        return None;
    }
    let who = q.turn();
    let mate = t.score.mate().filter(|&m| m > 0 && m <= 5);
    let h = haul(&l, who, 7);
    if t.score.win() - now < 9.0 && !(mate.is_some() && now < 99.9) {
        return None;
    }
    if mate.is_none() && (h.net < 1 || h.ply > 6) {
        return None;
    }
    let settle = if mate.is_some() { l.len() } else { h.ply };
    let tactic = tactics::find(&l, settle);
    // Offering a trade is not a threat.
    if mate.is_none() && l.mv[0].is_capture() && capture_gain(&q, l.mv[0]) <= 0 && tactic.as_ref().is_none_or(|t| t.ply != 0) {
        return None;
    }
    // A quiet move that wins a pawn some moves later is a plan, not a threat.
    let first = l.mv[0];
    if mate.is_none() && h.net < 3 && !first.is_capture() && !first.is_promotion() && !l.pos[1].is_check() && tactic.as_ref().is_none_or(|t| t.ply != 0) {
        return None;
    }
    Some(Threat { line: l.cut(settle), mate, haul: h, tactic })
}

/// The material result of a line, as far as it can be believed: the evaluation has to agree with it,
/// and what a side gives up of its own accord is not a loss.
pub fn believable(l: &Line, us: Color, win: f64) -> Haul {
    let b0 = balance(&l.pos[0], us);
    for horizon in [11, 7, 5, 3] {
        let mut h = haul_early(l, us, horizon);
        if h.net != 0 {
            let loser = if h.net < 0 { us } else { !us };
            h = haul_early(&unforced(l, loser, h.net.abs() == 1), us, horizon);
        }
        // A pawn many moves away is a guess, not a gain.
        if h.net == 0 {
            // A piece that goes at once is gone, even when some of it comes back much later.
            let e = haul_early(l, us, 3);
            let fair = Score::Cp((b0 + e.net) * 100).win();
            return if horizon == 11 && e.net <= -2 && e.ply <= 3 && win - fair < 10.0 { e } else { Haul::default() };
        }
        if h.net.abs() == 1 && h.ply > 7 {
            return Haul::default();
        }
        let fair = Score::Cp((b0 + h.net) * 100).win();
        let slack = if h.net.abs() >= 3 && h.ply <= 3 { 29.0 } else { 24.0 };
        if if h.net > 0 { fair - win < slack } else { win - fair < slack } {
            return h;
        }
    }
    Haul::default()
}

/// A line that wins or loses material has to hold against the other side's good alternatives as well.
/// `lead` is how the line starts, `tries` what the defender can do then (scores from the defender's side).
/// Gives the line with the best defence, or nothing when some defence keeps everything.
pub fn holds(lead: &Line, tries: &[&PvLine], us: Color, win: f64, was: &Haul) -> Option<Line> {
    let best = tries.iter().map(|t| t.score.win()).fold(f64::MIN, f64::max);
    let sign = was.net.signum();
    let mut out: Option<(i32, Line)> = None;
    for t in tries.iter().filter(|t| best - t.score.win() <= 3.5) {
        let mut l = lead.clone();
        for u in &t.pv {
            match from_uci(l.last(), u) {
                Some(m) => l.push(m),
                None => break,
            }
        }
        let h = believable(&l, us, win);
        let worth = (h.net * sign).max(0);
        if out.as_ref().is_none_or(|o| worth < o.0) {
            out = Some((worth, l));
        }
    }
    out.filter(|o| o.0 >= 1).map(|o| o.1)
}

/// Everything the move does, most important first.
pub fn ideas(t: &Try) -> Vec<Idea> {
    let mut v: Vec<Idea> = vec![];
    macro_rules! add {
        ($w:expr, $tag:expr, $text:expr, $squares:expr $(,)?) => {{
            let i = Idea { w: $w, tag: $tag, text: $text, short: None, squares: $squares, line: None };
            v.push(i)
        }};
    }
    let us = t.p.turn();
    let them = !us;
    let (p, q, m) = (t.p, t.q, t.m);
    let (pb, qb) = (p.board(), q.board());
    let (o, a) = (orig(m), dest(m));
    let role = m.role();
    let now = t.score.win();
    let ph = phase(p);

    if q.is_checkmate() {
        let (_, txt) = tactics::mate_pattern(q, m);
        add!(200, "checkmate", txt, vec![qb.king_of(them).unwrap()]);
        return v;
    }
    let mut l = Line::new(p.clone());
    l.push(m);
    for u in t.rest {
        match from_uci(l.last(), u) {
            Some(x) => l.push(x),
            None => break,
        }
    }
    let mut h = believable(&l, us, now);
    // What takes more than a move or two has to work against every good reply.
    if h.net >= 1 && h.ply > 2 {
        h = match t.dq.filter(|d| !d.lines.is_empty()) {
            Some(d) => match holds(&l.cut(1), &d.lines.iter().collect::<Vec<_>>(), us, now, &h) {
                Some(x) => {
                    l = x;
                    believable(&l, us, now)
                }
                None => Haul::default(),
            },
            None => Haul::default(),
        };
    }
    let retake = t.prev.is_some_and(|(_, x)| x.is_capture() && dest(x) == m.to() && m.is_capture());
    let safe = t.sound || exchange(q, a) == 0;

    let mating = t.score.mate().filter(|&n| n > 0);
    if let Some(n) = mating {
        // The move itself counts as the first of the mate.
        add!(180, "mate", format!("forces mate in {}", n + 1), vec![]);
    }
    let owed = if retake { t.prev.map_or(0, |(_, x)| x.capture().map_or(0, val)) } else { 0 };
    if retake {
        let what = m.capture().map_or("piece", role_name);
        let _ = what;
        let (got, gave) = (m.capture(), t.prev.and_then(|(_, x)| x.capture()));
        let swap = got.zip(gave).filter(|(x, y)| val(*x) - val(*y) == h.net - owed && h.net > owed);
        let how = if let Some((x, y)) = swap.filter(|(x, _)| *x != Role::Pawn && now >= 55.0) {
            format!("takes back on {} and comes out with a {} for a {}", sq(a), role_name(x), role_name(y))
        } else if h.net > owed && now >= 55.0 { format!("takes back on {} and comes out {} ahead", sq(a), if h.won.iter().chain(&h.lost).all(|&r| r == Role::Pawn) && t.prev.is_some_and(|(_, x)| x.capture() == Some(Role::Pawn)) { points(h.net - owed) } else { score(h.net - owed) }) } else { format!("takes back on {}", sq(a)) };
        add!(120, "recapture", how, vec![a]);
    } else if h.net >= 1 && h.ply <= 9 && mating.is_none() && (h.ply <= 3 && now >= 30.0 || now >= 60.0) {
        let tac = tactics::find(&l, h.ply);
        let prize = name_haul(&h);
        match tac {
            Some(x) if x.ply == 0 && matches!(x.motif, Motif::Hanging | Motif::Cheap | Motif::Outnumbered | Motif::PinnedGuard) => {
                add!(150, "wins", x.text.clone(), x.targets.clone())
            }
            Some(x) if x.ply == 0 && x.motif == Motif::Promotion => add!(150, "wins", x.text.clone(), x.targets.clone()),
            Some(x) if x.ply == 0 => add!(150, "wins", format!("{}, winning {prize}", x.text), x.targets.clone()),
            // A pawn that can be taken back is not won, even if the other side has something better to do.
            _ if h.net == 1 && m.capture() == Some(Role::Pawn) && capture_gain(p, m) <= 0 => {}
            // Too far off to be what the move is about.
            _ if h.ply > 5 => {}
            _ => add!(150, "wins", format!("wins {prize}"), first_prize(&l, h.ply).into_iter().collect()),
        }
        if let Some(i) = v.last_mut().filter(|i| i.tag == "wins") {
            i.line = Some(l.cut(h.ply));
        }
    }

    if p.is_check() {
        let c = p.checkers().first().unwrap();
        if m.is_capture() && victim_sq(m) == Some(c) {
            add!(85, "check", format!("takes the {} that was giving check", role_name(pb.role_at(c).unwrap())), vec![c]);
        } else if role != Role::King {
            add!(if p.legal_moves().len() <= 3 { 108 } else { 64 }, "check", "blocks the check".to_string(), vec![a]);
        } else {
            add!(40, "check", "gets the king out of check".into(), vec![a]);
        }
    }

    // Everything else gets mated.
    if let (Some(x), Some(y)) = (t.dp.lines.first(), t.dp.lines.get(1)) {
        if x.pv.first() == Some(&uci(m)) && x.score.mate().is_none() && y.score.mate().is_some_and(|n| n < 0) && !t.score.mate().is_some_and(|n| n < 0) {
            add!(140, "only", "is the only move that avoids mate".into(), vec![]);
        }
    }

    // What the other side was about to do.
    let before = if let Some(s) = t.dp.score() { 100.0 - s.win() } else { 50.0 };
    let mut answered = false;
    if let Some(th) = threat(p, t.dp, before) {
        let first = th.line.mv[0];
        let opp = l.tail(1);
        let still = first.is_capture() && (1..l.len().min(8)).step_by(2).any(|k| uci(l.mv[k]) == uci(first) && capture_gain(&l.pos[k], l.mv[k]) >= 1) || haul(&opp, them, 8).net >= th.haul.net.max(1) || t.score.mate().is_some_and(|n| n < 0);
        if !still {
            let prize = if th.mate.is_some() { None } else { first_prize(&th.line, th.line.len()) };
            let fs = mv(&th.line.pos[0], first);
            let on_first = dest(first);
            let mut w = 112;
            // Can it still be played, and is it still any good?
            let again = q.legal_moves().iter().copied().find(|&x| uci(x) == uci(first));
            let stops = || match again {
                None => format!("stops {fs}, which would have won {}", name_haul(&th.haul)),
                Some(x) if x.is_capture() && capture_gain(q, x) <= 0 => format!("stops {fs} from winning {}", name_haul(&th.haul)),
                _ => String::new(),
            };
            let text = if m.is_capture() && victim_sq(m) == Some(orig(first)) {
                match prize {
                    // The prize may fall to another piece later in the line.
                    Some(_) if first.is_capture() => format!("takes the {} that was about to take {}", role_name(first.role()), the(pb, victim_sq(first).unwrap())),
                    Some(x) if pb.attacks_from(orig(first)).contains(x) => format!("takes the {} that was about to take {}", role_name(first.role()), the(pb, x)),
                    Some(_) if victim_sq(first) == Some(o) => format!("takes the {} first", role_name(first.role())),
                    Some(_) => format!("takes the {} before it can {}", role_name(first.role()), act(&th.line.pos[0], first)),
                    None => format!("takes the {} that was threatening mate", role_name(first.role())),
                }
            } else if let Some(x) = prize.filter(|&x| x == o) {
                let _ = x;
                w = 70;
                let att = attackers(pb, o, them).first();
                match att {
                    Some(s) => format!("gets the {} away from {}", role_name(role), the(pb, s)),
                    None => format!("gets the {} out of danger", role_name(role)),
                }
            } else if th.mate.is_some() && q.is_check() && q.legal_moves().iter().filter_map(|&r| pass(&play(&q, r))).any(|z| z.legal_moves().iter().any(|&x| uci(x) == uci(first) && (th.mate != Some(1) || play(&z, x).is_checkmate()))) {
                // A check gains a move, it does not take the threat away.
                format!("gives check first, which leaves no time for {fs}")
            } else if let Some(n) = th.mate {
                if n == 1 { format!("stops the threat of {fs}") } else { format!("stops {fs}, which would force mate in {n}") }
            } else if let Some(x) = prize {
                if qb.attacks_from(a).contains(x) && qb.color_at(x) == Some(us) {
                    format!("protects {}", the(qb, x))
                } else if attacks::between(orig(first), on_first).contains(a) {
                    format!("blocks the {} from taking {}", role_name(first.role()), the(pb, x))
                } else if q.is_check() || qb.color_at(x) == Some(us) && !attackers(qb, x, us).is_empty() && attackers(pb, x, us).is_empty() {
                    w = 90;
                    format!("deals with the threat to {}", the(pb, x))
                } else {
                    stops()
                }
            } else {
                stops()
            };
            if text.starts_with("takes the") && th.mate.is_none() && !retake && capture_gain(p, m) >= 3 {
                answered = true;
            } else if !text.is_empty() {
                answered = true;
                add!(w, "defends", text, prize.into_iter().collect());
                let i = v.last_mut().unwrap();
                i.line = Some(th.line);
            }
        }
    }

    // What it threatens next.
    let mut threatens = false;
    if let Some(d) = t.dq {
        // A queen that looks at a queen can be taken itself: an offer, no threat.
        let mutual = |f: Move| victim_sq(f).is_some_and(|x| qb.role_at(x) == Some(role) && orig(f) == a && qb.attacks_from(x).contains(a));
        if let Some(th) = threat(q, d, now).filter(|th| th.mate.is_some() || !mutual(th.line.mv[0])) {
            let first = th.line.mv[0];
            // Not news if the same thing was already there to be taken.
            let old = orig(first) != a && p.legal_moves().iter().any(|&x| uci(x) == uci(first) && (th.mate.is_some() && play(p, x).is_checkmate() || capture_gain(p, x) >= th.haul.net.max(1)));
            if !old {
                threatens = true;
                let fs = mv(&th.line.pos[0], first);
                let (w, text) = match th.mate {
                    Some(1) => (135, format!("threatens mate with {fs}")),
                    Some(n) => (125, format!("threatens mate in {n}, starting with {fs}")),
                    None => {
                        let what = match (first_prize(&th.line, 1), th.haul.won.len()) {
                            (Some(x), n) if n == 1 || n > 2 || capture_gain(&th.line.pos[0], first) >= 1 => format!("threatens to take {}", the(qb, x)),
                            _ => match &th.tactic {
                                Some(x) if x.ply == 0 && matches!(x.motif, Motif::Fork) => format!("threatens a fork with {fs}"),
                                _ => { let got = name_haul(&th.haul); if got.contains(" for ") { format!("threatens {fs}, which wins {got}") } else { format!("threatens to win {got} with {fs}") } }
                            },
                        };
                        (104, what)
                    }
                };
                v.push(Idea { w, tag: "threatens", text, short: None, squares: first_prize(&th.line, th.line.len()).into_iter().collect(), line: Some(th.line) });
            }
        }
    }

    if t.dq.is_none() && !q.is_check() {
        if let Some(z) = pass(q) {
            if let Some(y) = z.legal_moves().into_iter().find(|&y| play(&z, y).is_checkmate()) {
                if !pass(p).is_some_and(|_| p.legal_moves().iter().any(|&x| uci(x) == uci(y) && play(p, x).is_checkmate())) {
                    threatens = true;
                    add!(135, "threatens", format!("threatens mate with {}", mv(&z, y)), vec![]);
                }
            }
        }
    }

    // Even trades.
    let back = l.mv.get(1).copied().filter(|x| x.is_capture() && x.to() == a);
    if let (Some(got), Some(_), false) = (m.capture(), back, retake) {
        if capture_gain(p, m) == 0 && h.net.abs() <= 1 && role != Role::Pawn {
            let lead = balance(p, us);
            let txt = if got == role { format!("trades {}s", role_name(role)) } else { format!("trades {} for {}", a_piece(role), a_piece(got)) };
            let txt = if lead >= 3 && role != Role::Pawn { format!("{txt}, which helps the side that's ahead") } else { txt };
            add!(72, "trade", txt, vec![]);
        }
    }

    if let (Some(got), false, false) = (m.capture(), retake, v.iter().any(|i| matches!(i.tag, "wins" | "trade" | "check") || i.tag == "defends" && i.text.starts_with("takes"))) {
        // A piece for nothing comes before anything else the move does.
        let gain = capture_gain(p, m);
        let kept = haul(&l, us, 9).net >= 1;
        let how = if matches!(m, Move::EnPassant { .. }) { " en passant" } else { "" };
        // Giving a queen for a bishop is no reason, even when it is the least bad.
        if gain > -2 || now >= 30.0 {
        add!(if gain >= 3 { 128 } else if gain >= 1 && got == Role::Pawn && !kept { 57 } else if gain >= 1 { 112 + gain } else { 66 + val(got) }, "takes", format!("takes {}{how}", the(pb, victim_sq(m).unwrap())), vec![]);
        }
    }
    if m.is_castle() {
        add!(90, "castle", "gets the king to safety and the rook into the game".into(), vec![]);
        v.last_mut().unwrap().short = Some("gets the king to safety".into());
    }
    // Leads to a queen trade.
    let queens = |z: &Chess| (z.board().queens() & z.board().white()).any() && (z.board().queens() & z.board().black()).any();
    if queens(p) && role == Role::Queen && !m.is_capture() {
        if let Some(k) = l.pos.iter().take(6).position(|z| z.board().queens().is_empty()) {
            if k >= 2 {
                add!(57, "queen_trade", "offers a queen trade".into(), vec![]);
            }
        }
    }
    if m.is_promotion() {
        add!(140, "promote", format!("makes a new {}", role_name(m.promotion().unwrap())), vec![a]);
    }

    // Development and the centre.
    let attack_c = |b: &shakmaty::Board, s: Square| b.attacks_from(s) & center();
    if ph <= 1 && matches!(role, Role::Knight | Role::Bishop) && is_home_square(role, o, us) && !m.is_capture() {
        let c = attack_c(qb, a);
        let extra = match c.count() {
            0 => String::new(),
            _ => {
                let names: Vec<String> = c.into_iter().map(sq).collect();
                format!(" and covers {}", tactics::list(&names))
            }
        };
        add!(60, "develop", format!("develops the {}{extra}", role_name(role)), vec![]);
        v.last_mut().unwrap().short = Some(format!("develops the {}", role_name(role)));
            let clear = |pos: &Chess| {
            let r = home_rank(us);
            let k = Square::from_coords(shakmaty::File::E, r);
            pos.board().king_of(us) == Some(k)
                && pos.castles().has(us, shakmaty::CastlingSide::KingSide)
                && (pos.board().occupied() & attacks::between(k, Square::from_coords(shakmaty::File::H, r))).is_empty()
        };
        if clear(q) && !clear(p) {
            add!(45, "castle_ready", "clears the way to castle".into(), vec![]);
        }
    }
    if role == Role::Pawn && ph == 0 && !m.is_capture() {
        let file = a.file().to_u32();
        if (3..=4).contains(&file) && rel_rank(a, us) == 4 {
            add!(58, "center", "takes space in the centre".into(), vec![a]);
        } else if (3..=4).contains(&file) && rel_rank(a, us) == 3 {
            add!(36, "center", "supports the centre".into(), vec![a]);
        }
    }
    // A line opened for a piece behind.
    if role == Role::Pawn || role == Role::Knight {
        for s in qb.by_color(us) & (qb.bishops() | qb.queens() | qb.rooks()) & !Bitboard::from_square(a) {
            let (x, y) = (pb.attacks_from(s).count(), qb.attacks_from(s).count());
            if y >= x + 4 && qb.role_at(s) == Some(Role::Bishop) {
                add!(if ph == 0 { 44 } else { 38 }, "open_line", format!("opens the way for {}", the(qb, s)), vec![s]);
                break;
            }
        }
    }

    // Hitting something bigger, or loose.
    if safe && mating.is_none() {
        let newly = qb.attacks_from(a) & qb.by_color(them) & !pb.attacks_from(o);
        let big: Bitboard = newly.into_iter().filter(|&s| !is_king(qb, s) && val(qb.role_at(s).unwrap()) > val(role)).collect();
        let held_by_target = |s: Square| val(qb.role_at(s).unwrap()) >= 3 && (attackers(qb, s, them) & !big).is_empty() && !big.contains(s) && big.any();
        let mut hits: Vec<Square> = newly
            .into_iter()
            .filter(|&s| {
                let r = qb.role_at(s).unwrap();
                r != Role::King && (r != Role::Pawn && val(r) > val(role) || held_by_target(s) || attackers(qb, s, them).is_empty() && attackers(pb, s, us).is_empty())
            })
            .collect();
        hits.sort_by_key(|&s| -val(qb.role_at(s).unwrap()));
        if let Some(&s) = hits.first() {
            let tail = if q.is_check() { " and gives check" } else { "" };
            if hits.len() > 1 && val(qb.role_at(hits[1]).unwrap()) >= 3 {
                // Two at once beats whatever the threat against one of them is called.
                add!(116, "double", format!("attacks {} and {} at the same time", the(qb, s), the(qb, hits[1])), hits.clone());
            } else if q.checkers().contains(a) && val(qb.role_at(s).unwrap()) >= 3 {
                // The king has to move first, so the other one is as good as attacked twice.
                add!(116, "double", format!("gives check and attacks {}", the(qb, s)), vec![s]);
            } else if !threatens {
            let r = qb.role_at(s).unwrap();
            let loose = if val(r) <= val(role) { ", which nothing protects" } else { "" };
            add!(if r == Role::Pawn { 62 } else { 78 }, "attacks", format!("attacks {}{}", the(qb, s), if tail.is_empty() { loose } else { tail }), vec![s]);
            }
        } else if matches!(role, Role::Knight | Role::Bishop) && !threatens {
            // Leaning on a piece of the same worth.
            if let Some(s) = newly.into_iter().find(|&s| matches!(qb.role_at(s), Some(Role::Knight | Role::Bishop))) {
                add!(46, "presses", format!("puts pressure on {}", the(qb, s)), vec![s]);
            }
        }
    }
    if q.is_check() && mating.is_none() {
        add!(30, "gives_check", "gives check".into(), vec![]);
    }
    // Pins that do not win anything yet.
    if safe && matches!(role, Role::Bishop | Role::Rook | Role::Queen) {
        let old = pins(pb, them);
        if let Some(x) = pins(qb, them).into_iter().find(|x| x.pinner == a && qb.role_at(x.pinned) != Some(Role::Pawn) && !old.iter().any(|y| y.pinned == x.pinned && y.behind == x.behind)) {
            add!(74, "pin", format!("pins {} to {}", the(qb, x.pinned), the(qb, x.behind)), vec![x.pinned, x.behind]);
        }
    }
    // Good squares.
    let held = !(attackers(qb, a, us) & qb.pawns()).is_empty();
    if role == Role::Knight && (4..=6).contains(&rel_rank(a, us)) && held && pawn_safe_forever(qb, a, us) && safe {
        add!(76, "outpost", "puts the knight where no pawn can chase it away".to_string(), vec![a]);
    }
    if matches!(role, Role::Rook) && safe && !m.is_capture() {
        if rel_rank(a, us) == 7 && rel_rank(o, us) != 7 {
            add!(73, "seventh", format!("gets the rook behind the pawns{}", crate::plain::of(them)), vec![a]);
        } else if file_open(q, a) && a.file() != o.file() {
            add!(62, "open_file", format!("{} the open {}-file", if (qb.by_color(!us) & (qb.rooks() | qb.queens()) & file_bb(a.file())).any() { "fights for" } else { "puts the rook on" }, a.file().char()), vec![a]);
        } else if half_open(q, a, us) && a.file() != o.file() {
            add!(48, "half_open", {
                // What it looks at from there.
                let step = us.fold_wb(8, -8);
                let mut s = a;
                let hit = loop {
                    match s.offset(step) {
                        Some(n) if qb.piece_at(n).is_some() => break Some(n),
                        Some(n) => s = n,
                        None => break None,
                    }
                };
                match hit.filter(|&s| qb.color_at(s) == Some(them) && qb.role_at(s) == Some(Role::Pawn)) {
                    Some(s) => format!("puts the rook on the {}-file, where it puts pressure on {}", a.file().char(), the(qb, s)),
                    None => format!("puts the rook on the {}-file", a.file().char()),
                }
            }, vec![a]);
        } else if true {
            let mate = (qb.by_color(us) & qb.rooks()).into_iter().any(|s| s != a && qb.attacks_from(a).contains(s) && s.file() == a.file());
            if mate {
                add!(56, "doubled", format!("doubles the rooks on the {}-file", a.file().char()), vec![a]);
            }
        }
    }
    // Queen and bishop, or queen and rook, on one line pointing at the king.
    if ph <= 1 && matches!(role, Role::Queen | Role::Bishop | Role::Rook) && !m.is_capture() {
        let tk = qb.king_of(them).unwrap();
        let mates = qb.by_color(us) & (qb.queens() | qb.bishops() | qb.rooks()) & qb.attacks_from(a);
        for f in mates {
            let (r1, r2) = (role, qb.role_at(f).unwrap());
            let straight = f.file() == a.file() || f.rank() == a.rank();
            let fits = matches!((r1, r2, straight), (Role::Queen, Role::Bishop, false) | (Role::Bishop, Role::Queen, false) | (Role::Queen, Role::Rook, true) | (Role::Rook, Role::Queen, true));
            if !fits || attacks::ray(a, f).contains(o) && pb.attacks_from(o).contains(f) {
                continue;
            }
            // The squares past the front piece, as far as they are free.
            let front = |x: Square, y: Square| (qb.attacks_from(y) & attacks::ray(x, y)) & !(attacks::between(x, y) | Bitboard::from_square(x));
            let aim = (front(a, f) | front(f, a)) & !qb.by_color(us);
            if let Some(t) = aim.into_iter().filter(|t| t.distance(tk) <= 2 && rel_rank(*t, us) >= 6).min_by_key(|t| t.distance(tk)) {
                let other = if r1 == Role::Queen { r2 } else { r1 };
                add!(54, "battery", format!("points the queen and {} at {}", role_name(other), sq(t)), vec![t]);
                break;
            }
        }
    }
    // Pawns with a future.
    // A pawn that can simply be taken is not going anywhere.
    let lasts = exchange(q, a) <= 0;
    if role == Role::Pawn && !m.is_promotion() {
        let was = is_passed(pb, o, us);
        if is_passed(qb, a, us) && ph >= 1 && lasts {
            let left = 8 - rel_rank(a, us);
            if was && rel_rank(a, us) >= 5 {
                add!(71, "push_passer", format!("pushes the passed pawn, now {} from promoting", if left == 1 { "one step".into() } else { format!("{} steps", small(left as usize)) }), vec![a]);
            } else if !was {
                add!(70, "passer", format!("makes a passed pawn on {}", sq(a)), vec![a]);
            }
        }
        let hit = qb.attacks_from(a) & pawns(qb, them);
        if !m.is_capture() && ph <= 1 {
            if let Some(s) = (hit & (center() | file_bb(shakmaty::File::C) | file_bb(shakmaty::File::F))).first() {
                add!(50, "break", format!("challenges {}", the(qb, s)), vec![s]);
            }
        }
    }
    // King matters.
    if let Some(k) = qb.king_of(us) {
        if role == Role::Pawn && ph <= 1 && k.rank() == home_rank(us) && !(3..=5).contains(&k.file().to_u32()) && attacks::king_attacks(k).contains(o) && rel_rank(a, us) == 3 {
            let boxed = (attacks::king_attacks(k) & !Bitboard::from_rank(home_rank(us)) & !pb.by_color(us)).is_empty();
            if boxed {
                add!(37, "luft", "gives the king an escape square".into(), vec![o]);
            }
        }
        if role == Role::King && ph == 2 && !p.is_check() && (qb.queens() & qb.by_color(them)).is_empty() {
            let mid = |s: Square| center().into_iter().map(|c| c.distance(s)).min().unwrap();
            if mid(a) < mid(o) {
                add!(52, "king_active", "walks the king toward the centre, where it belongs in an endgame".into(), vec![a]);
            }
        }
    }
    if role == Role::Pawn && ph == 0 && rel_rank(a, us) == 3 && matches!(a.file().to_u32(), 0 | 7) {
        let g = Square::from_coords(shakmaty::File::new(if a.file().to_u32() == 0 { 1 } else { 6 }), shakmaty::Rank::new(us.fold_wb(3, 4)));
        add!(34, "prophylaxis", format!("keeps pieces off {}", sq(g)), vec![g]);
    }
    // Space, storms and pawns that take squares away.
    if role == Role::Pawn && !m.is_capture() && !m.is_promotion() && exchange(q, a) <= 0 {
        let f = a.file().to_u32();
        let tk = qb.king_of(them).unwrap();
        let uk = qb.king_of(us).unwrap();
        let far = uk.file().distance(a.file()) >= 3;
        if ph <= 1 && far && tk.file().distance(a.file()) <= 1 && !(3..=4).contains(&tk.file().to_u32()) && rel_rank(a, us) >= 4 && rel_rank(tk, them) <= 2 && qb.queens().any() {
            add!(53, "storm", format!("pushes a pawn toward {}", the(qb, tk)), vec![tk]);
        } else if ph <= 1 && rel_rank(a, us) >= 4 {
            let side = if f <= 2 { "on the queenside" } else if f >= 5 { "on the kingside" } else { "in the centre" };
            add!(35, "space", format!("gains space {side}"), vec![a]);
        } else if ph == 2 && can_step(qb, a) {
            let side = if f <= 2 { "queenside" } else if f >= 5 { "kingside" } else { "centre" };
            add!(35, "space", format!("starts pushing the {side} pawns"), vec![a]);
        }
    }
    if ph == 2 && role == Role::King {
        let tgt = pawns(qb, them).into_iter().min_by_key(|&s| s.distance(a));
        if let Some(s) = tgt {
            if a.distance(s) < o.distance(s) && a.distance(s) <= 3 {
                add!(48, "king_hunts", format!("walks the king toward {}", the(qb, s)), vec![s]);
            }
        }
        let runner = pawns(qb, them).into_iter().filter(|&s| is_passed(qb, s, them) && rel_rank(s, them) >= 4).max_by_key(|&s| rel_rank(s, them));
        if let Some(s) = runner {
            if a.distance(s) < o.distance(s) {
                add!(54, "king_stops", format!("gets the king closer to the passed pawn{} on {}", crate::plain::of(them), sq(s)), vec![s]);
            }
        }
    }
    if role == Role::Rook {
        if let Some(s) = (pawns(qb, us) | pawns(qb, them)).into_iter().find(|&s| {
            let c = qb.color_at(s).unwrap();
            s.file() == a.file() && o.file() != a.file() && is_passed(qb, s, c) && !ahead(s, c).contains(a) && qb.attacks_from(a).contains(s)
        }) {
            add!(63, "rook_behind", format!("puts the rook behind the passed pawn on {}", sq(s)), vec![s]);
        }
    }
    // Extra cover for something under fire.
    if !answered && safe {
        let cover = qb.attacks_from(a) & qb.by_color(us) & !pb.attacks_from(o) & !qb.kings();
        if let Some(s) = cover.into_iter().filter(|&s| !attackers(qb, s, them).is_empty()).max_by_key(|&s| val(qb.role_at(s).unwrap())) {
            add!(39, "covers", format!("helps protect {}", the(qb, s)), vec![s]);
        }
    }
    if let Some(r) = l.mv.get(1).filter(|r| victim_sq(**r) == Some(a)) {
        let back = l.mv.get(2).is_some_and(|x| x.is_capture() && x.to() == r.to());
        let pawn = role == Role::Pawn;
        // The piece that was hit sells itself.
        let sold = back && val(r.role()) > val(role);
        v.retain(|i| match i.tag {
            "attacks" if sold && i.squares.contains(&orig(*r)) => true,
            // A mate that is threatened by a piece they can simply take is no threat.
            "threatens" => back || i.text.contains("mate") && (t.score.mate().is_some() || i.line.as_ref().and_then(|l| l.mv.first()).is_none_or(|x| orig(*x) != a)),
            "attacks" | "double" | "pin" | "presses" | "outpost" | "seventh" | "half_open" | "doubled" | "covers" | "battery" | "rook_behind" | "develop" => false,
            "open_file" => l.mv.get(2).is_some_and(|x| back && x.role() == Role::Rook),
            "center" | "space" | "storm" | "passer" | "push_passer" | "break" => !pawn || back,
            _ => true,
        });
    }
    // The piece that is hit takes something on its way out: no time gained.
    if let Some(r) = l.mv.get(1).filter(|r| r.is_capture() && victim_sq(**r) != Some(a)) {
        v.retain(|i| !(matches!(i.tag, "attacks" | "threatens") && !i.text.contains("mate") && i.squares.contains(&orig(*r))));
    }
    v.sort_by_key(|i| -i.w);
    v
}

fn a_piece(r: Role) -> String {
    format!("a {}", role_name(r))
}

/// What a mixed haul comes to: a knight for a pawn is not "two pawns".
fn score(n: i32) -> String {
    match n {
        1 => "a point".into(),
        2 => "two points".into(),
        _ => points(n),
    }
}

pub fn points(n: i32) -> String {
    match n {
        1 => "a pawn".into(),
        2 => "two pawns".into(),
        3 => "three points".into(),
        _ => format!("{n} points"),
    }
}

/// Length without the markup.
pub fn plain_len(s: &str) -> usize {
    let mut n = 0;
    let mut skip = false;
    for c in s.chars() {
        match c {
            '|' => skip = true,
            '»' => skip = false,
            '{' | '}' | '«' => {}
            _ if !skip => n += 1,
            _ => {}
        }
    }
    n
}

/// The one or two ideas that matter.
pub fn pick(v: &[Idea]) -> Option<(&Idea, Option<&Idea>)> {
    let a = v.first()?;
    if a.w < 34 {
        return None;
    }
    let clash = |x: &str, y: &str| {
        x == y
            || matches!((x, y), ("center", "space") | ("space", "center") | ("wins", "trade") | ("wins", "attacks") | ("pin", "presses") | ("threatens", "presses") | ("mate", _) | ("recapture", "trade") | ("recapture", "check") | ("wins", "covers") | ("wins", "gives_check") | ("queen_trade", "gives_check") | ("defends", "covers") | ("prevents", "takes") | ("takes", "prevents") | ("prevents", "covers") | ("takes", "attacks") | ("king_active", "king_hunts") | ("king_hunts", "king_active") | ("king_stops", "king_active") | ("king_stops", "king_hunts"))
            || (y == "mobility" && x != "defends")
            || (x == "wins" && !matches!(y, "threatens" | "defends"))
            || (x == "double" && matches!(y, "threatens" | "attacks" | "gives_check" | "pin"))
            || (x == "threatens" && matches!(y, "attacks" | "pin" | "gives_check"))
            || (x == "pin" && y == "attacks")
            || (x == "attacks" && y == "gives_check")
            || (x == "castle" && y == "covers")
            || (x == "check" && y == "trade")
    };
    let squares = |t: &str| t.split('{').skip(1).filter_map(|x| x.split('}').next()).map(|x| x.to_string()).collect::<Vec<_>>();
    let same = |b: &Idea| {
        let (x, y) = (squares(&a.text), squares(&b.text));
        matches!(b.tag, "break" | "attacks" | "presses" | "covers" | "takes" | "pin" | "defends" | "king_hunts") && !y.is_empty() && y.iter().all(|s| x.contains(s))
    };
    // A small extra adds nothing to a strong point.
    let b = v[1..].iter().find(|b| b.w >= if a.w >= 100 { 60 } else if a.w >= 70 { 50 } else { 34 } && !same(b) && !clash(a.tag, b.tag) && !(a.text.contains(',') && b.text.contains(',')));
    Some((a, b))
}

/// The same, joined into one phrase.
pub fn phrase(v: &[Idea]) -> Option<String> {
    let (a, b) = pick(v)?;
    // Taking a piece that had nothing better than a quiet move is just a trade.
    if let Some(b) = b.filter(|b| a.tag == "prevents" && a.squares.is_empty() && b.tag == "trade") {
        return Some(b.text.clone());
    }
    Some(match b {
        Some(b) if plain_len(&a.text) + plain_len(b.short.as_ref().unwrap_or(&b.text)) < 120 => {
            // What is taken comes first, then what is threatened.
            let takes = |t: &str| t.starts_with("takes ");
            let (a, b) = if takes(&b.text) && !takes(&a.text) { (b, a) } else { (a, b) };
            let at = a.short.as_ref().filter(|_| a.w < 104).unwrap_or(&a.text);
            let bt = b.short.as_ref().unwrap_or(&b.text);
            if at.contains(bt.as_str()) {
                return Some(at.clone());
            }
            if let Some(x) = bt.strip_prefix("gives check and ").filter(|_| !at.contains(" and ") && !at.contains(',')) {
                return Some(format!("{at}, gives check and {x}"));
            }
            // One check is enough, and it comes first.
            let bt = &if at.contains("gives check") { bt.replace(" and gives check", "") } else { bt.clone() };
            if bt == "gives check" {
                return Some(if at.contains("gives check") { at.clone() } else { format!("gives check and {at}") });
            }
            if let Some(x) = bt.strip_suffix(" and gives check") {
                return Some(if at.contains(" and ") || at.contains(',') { format!("gives check, {x} and {at}") } else { format!("gives check, {at} and {x}") });
            }
            if at.starts_with("takes ") && b.tag == "trade" {
                return Some(format!("{at}, trading {}", bt.strip_prefix("trades ").unwrap_or(bt)));
            }
            // "gets the rook out of danger and puts it on the open e-file"
            let bt = &match at.strip_prefix("gets the ").and_then(|r| r.split(' ').next()) {
                Some(r) => bt.replacen(&format!("puts the {r} "), "puts it ", 1).replacen(&format!("gets the {r} "), "gets it ", 1),
                None => bt.clone(),
            };
            if at.starts_with("points the ") && bt.starts_with("puts the rook on the ") && !bt.contains(',') {
                return Some(at.clone());
            }
            // Both name what is taken: once is enough.
            if at.starts_with("takes ") {
                if let Some((what, r)) = bt.strip_prefix("takes the ").and_then(|r| r.split_once(' ')) {
                    if r.starts_with("before it can ") {
                        return Some(if at.starts_with("takes back") { bt.clone() } else { format!("{at} {r}") });
                    }
                    if let Some(r) = r.strip_prefix("that ").filter(|r| r.starts_with("was ")) {
                        return Some(format!("{at}, and that {what} {r}"));
                    }
                    return Some(at.clone());
                }
            }
            // What a "which" explains comes last, so it cannot be read as saying the rest too.
            let long = |t: &str| [", which ", ", where ", ", now ", ", so ", ", starting with ", " that was "].iter().any(|x| t.replace(", which nothing protects", "").contains(x));
            let two = |t: &str| t.contains(" and ") || long(t);
            if long(at) && !long(bt) { format!("{bt} and {at}") } else if two(at) || two(bt) { format!("{at}, and it also {bt}") } else { format!("{at} and {bt}") }
        }
        _ => a.text.clone(),
    })
}

/// "Qxg6+ wins a bishop", and when, if not at once.
pub fn wins(m: &str, prize: &str, ply: usize) -> String {
    match ply {
        0..=1 => format!("{m} wins {prize}"),
        2..=4 => format!("{m} wins {prize} on the next move"),
        _ => format!("{m} wins {prize} within {} moves", small((ply + 1) / 2)),
    }
}

/// What a move does, for a piece that never gets to play it: "take the pawn on {c4}", "go to {b6}".
pub fn act(p: &Chess, m: Move) -> String {
    match victim_sq(m) {
        _ if m.is_promotion() => "promote".into(),
        Some(s) => format!("take {}", the(p.board(), s)),
        None if play(p, m).is_check() => format!("give check on {}", sq(dest(m))),
        None => format!("go to {}", sq(dest(m))),
    }
}
