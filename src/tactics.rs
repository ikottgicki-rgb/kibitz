//! Names the tactic in a line. A tactic only counts when the line cashes it in:
//! a fork is reported when one of the forked pieces is really taken afterwards.

use crate::board::*;
use serde::{Deserialize, Serialize};
use shakmaty::{attacks, Bitboard, Board, Chess, Color, Move, Position, Role, Square};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motif {
    Hanging,
    Cheap,
    Outnumbered,
    Fork,
    Discovered,
    DiscoveredCheck,
    DoubleCheck,
    Skewer,
    Pin,
    PinnedGuard,
    Trapped,
    RemoveGuard,
    Deflection,
    Overload,
    Attraction,
    Promotion,
    MateThreat,
    Intermezzo,
    BackRank,
    Smothered,
}

#[derive(Clone, Debug)]
pub struct Tactic {
    pub motif: Motif,
    /// Index of the move in the line that carries the tactic.
    pub ply: usize,
    pub targets: Vec<Square>,
    /// Verb phrase with the move as its subject: "forks the king and the rook on {a8}".
    pub text: String,
    pub score: i32,
    /// Why the obvious answer does not work: a short line from the move on.
    pub aside: Option<Line>,
}

struct Cap {
    k: usize,
    from: Square,
    to: Square,
    sq: Square,
    role: Role,
    gain: i32,
}

/// "the rook on {a8}", "the king".
pub fn the(b: &Board, s: Square) -> String {
    match b.role_at(s) {
        Some(Role::King) => format!("the king{}", crate::plain::mark(b, s)),
        Some(r) => format!("the {} on {{{s}}}{}", role_name(r), crate::plain::mark(b, s)),
        None => format!("{{{s}}}"),
    }
}

pub fn list(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        _ => format!("{} and {}", v[..v.len() - 1].join(", "), v[v.len() - 1]),
    }
}

fn the_list(b: &Board, v: &[Square]) -> String {
    // "both rooks" reads better than naming the same piece twice
    if v.len() == 2 && b.role_at(v[0]) == b.role_at(v[1]) {
        let r = b.role_at(v[0]).unwrap();
        if r != Role::Pawn { return format!("both {}s", role_name(r)) }
    }
    list(&v.iter().map(|&s| the(b, s)).collect::<Vec<_>>())
}

/// The best explanation of how the side to move at the start of `l` gets what it gets.
pub fn find(l: &Line, settle: usize) -> Option<Tactic> {
    all(l, settle).into_iter().max_by_key(|t| t.score)
}

pub fn all(l: &Line, settle: usize) -> Vec<Tactic> {
    let us = l.pos[0].turn();
    let end = settle.min(l.len());
    let mut caps = vec![];
    for k in (0..end).step_by(2) {
        let m = l.mv[k];
        if let Some(role) = m.capture() {
            caps.push(Cap { k, from: orig(m), to: dest(m), sq: victim_sq(m).unwrap(), role, gain: capture_gain(&l.pos[k], m) });
        }
    }
    let net = haul(l, us, end).net;
    let mut out = vec![];
    for j in (0..end).step_by(2) {
        at(l, j, end, us, &caps, net, &mut out);
    }
    out
}

fn at(l: &Line, j: usize, end: usize, us: Color, caps: &[Cap], net: i32, out: &mut Vec<Tactic>) {
    let p = &l.pos[j];
    let q = &l.pos[j + 1];
    let m = l.mv[j];
    let (pb, qb) = (p.board(), q.board());
    let them = !us;
    let a = dest(m);
    let o = orig(m);
    let mover = qb.role_at(a).unwrap();
    let reply = l.mv.get(j + 1).copied().filter(|_| j + 1 < l.len());
    let taken = reply.is_some_and(|r| r.is_capture() && r.to() == a);
    let late = 5 * j as i32;
    let later = || caps.iter().filter(move |c| c.k > j);
    let next = caps.iter().find(|c| c.k == j + 2);
    let mating = l.mates() && end >= l.len();
    macro_rules! add {
        ($m:expr, $t:expr, $s:expr, $x:expr $(,)?) => {{
            let (motif, targets, score, text) = ($m, $t, $s, $x);
            out.push(Tactic { motif, ply: j, targets, text, score: score - late, aside: None })
        }};
    }
    let enemy = qb.by_color(them);

    // A plain capture that wins something at once.
    if let Some(role) = m.capture() {
        let g = capture_gain(p, m);
        let t = victim_sq(m).unwrap();
        if g > 0 && !mating {
            let strong = if g * 10 >= net * 6 { 95 } else { 55 };
            let what = format!("{}{}", the(pb, t), if m.is_en_passant() { " en passant" } else { "" });
            let guards = attackers(pb, m.to(), them);
            let can_retake = q.legal_moves().iter().any(|x| x.is_capture() && x.to() == a);
            if !can_retake {
                let pin = pins(pb, them).into_iter().find(|x| guards.contains(x.pinned) && is_king(pb, x.behind));
                // Moving away to take it can cost something elsewhere.
                let paid = reply.is_some_and(|r| r.is_capture() && r.to() != a && capture_gain(q, r) >= 1);
                if guards.is_empty() {
                    add!(Motif::Hanging, vec![t], strong, if paid { format!("takes {what}") } else { format!("takes {what}, which nothing protects") });
                } else if let (Some(x), 1) = (pin, guards.count()) {
                    add!(
                        Motif::PinnedGuard,
                        vec![t, x.pinned],
                        strong,
                        format!(
                            "takes {what}, and {} can't take back because it's pinned to the king by {}",
                            the(pb, x.pinned),
                            the(pb, x.pinner)
                        ),
                    );
                } else if guards.single_square().is_some_and(|s| is_king(pb, s)) {
                    add!(Motif::Hanging, vec![t], strong, format!("takes {what}, and the king can't take back because the {} is protected", role_name(m.role())));
                } else if q.is_check() {
                    add!(Motif::Hanging, vec![t], strong - 5, format!("takes {what} with check, and nothing can take back"));
                } else {
                    add!(Motif::Hanging, vec![t], strong - 5, format!("takes {what}, and nothing can take back"));
                }
            } else if val(m.role()) < val(role) {
                add!(Motif::Cheap, vec![t], strong - 5, format!("takes {what} with just a {}", role_name(m.role())));
            } else if m.role() != Role::King {
                let n = attackers(pb, m.to(), us).count();
                let d = guards.count();
                if n > d {
                    add!(Motif::Outnumbered, vec![t], strong - 10, if d == 0 { format!("takes {what}, which nothing protects") } else { format!("takes {what}, which is attacked {} but protected only {}", times(n), times(d)) });
                } else {
                    add!(Motif::Outnumbered, vec![t], strong - 15, format!("takes {what}, which is not protected well enough"));
                }
            }
        }
        // It can be taken back on paper, but that costs more.
        if g < val(role) && !mating && !taken && net >= 1 {
            let mut found = None;
            let mut all_fail = true;
            for x in q.legal_moves().iter().copied().filter(|x| x.is_capture() && x.to() == a) {
                let z = play(q, x);
                let y = z.legal_moves().iter().copied().map(|y| {
                    let w = play(&z, y);
                    (if w.is_checkmate() { 200 } else if y.is_capture() { capture_gain(&z, y) } else { 0 }, y)
                }).max_by_key(|y| y.0);
                match y {
                    // More than the piece just given up, less what was won first.
                    Some((gain, y)) if gain >= (val(m.role()) - val(role)).max(1) + 1 || gain >= 200 => {
                        if found.is_none() || gain >= 200 { found = Some((x, y, gain)) }
                    }
                    _ => all_fail = false,
                }
            }
            if let (Some((x, y, gain)), true) = (found, all_fail) {
                let z = play(q, x);
                let mut line = Line::new(p.clone());
                line.push(m);
                line.push(x);
                line.push(y);
                let then = if gain >= 200 { "is mate".to_string() } else { format!("wins {}", victim_sq(y).map_or("more".into(), |s| the(z.board(), s))) };
                out.push(Tactic {
                    motif: Motif::PinnedGuard,
                    ply: j,
                    targets: vec![t, orig(x)],
                    text: format!("takes {}, and {} can't take back{} because {} {then}", the(pb, t), the(qb, orig(x)), if l.mv.iter().skip(j + 3).step_by(2).any(|z| z.is_capture() && z.to() == a) { " right away" } else { "" }, mv(&z, y)),
                    score: 90 - late,
                    aside: Some(line),
                });
            }
        }
        // Taking a piece that was guarding something else.
        for c in later().filter(|c| c.sq != a && c.gain > 0 && c.k <= j + 4 && role != Role::Queen && val(role) <= val(c.role) + 2) {
            if pb.role_at(c.sq) == Some(c.role)
                && pb.attacks_from(t).contains(c.sq)
                && attackers(pb, c.sq, them).count() <= 2
                && !(attackers(pb, c.sq, us)).is_empty()
                && val(c.role) >= 1
                && exchange_or0(p, c.sq) < c.gain
            {
                add!(Motif::RemoveGuard, vec![t, c.sq], 88, format!("takes the {} that was guarding {}", role_name(role), the(pb, c.sq)));
                break;
            }
        }
    }

    // Double attack by the moved piece.
    let sells = taken && reply.is_some_and(|r| orig(r) != a && qb.attacks_from(a).contains(orig(r)) && !is_king(qb, orig(r)) && val(r.role()) > val(mover));
    if !taken || sells {
        let free = pass(q);
        let good: Vec<Square> = (qb.attacks_from(a) & enemy)
            .into_iter()
            .filter(|&t| {
                let r = qb.role_at(t).unwrap();
                if r == Role::King {
                    return true;
                }

                match &free {
                    Some(f) => {
                        let won = f.legal_moves().iter().any(|&x| orig(x) == a && x.to() == t && capture_gain(f, x) > 0);
                        won && exchange_or0(p, t) < val(r)
                    }
                    None => val(r) > val(mover) || attackers(qb, t, them).is_empty(),
                }
            })
            .collect();
        let mut good = good;
        let big = good.iter().filter(|&&t| qb.role_at(t) != Some(Role::Pawn)).count();
        if big >= 2 {
            good.retain(|&t| qb.role_at(t) != Some(Role::Pawn));
        }
        if good.len() >= 2 {
            let hit = next.filter(|c| {
                if sells { return c.sq == a && good.contains(&orig(reply.unwrap())); }
                c.from == a && (good.contains(&c.sq) || reply.is_some_and(|r| dest(r) == c.sq && good.contains(&orig(r))))
            });
            if let Some(c) = hit {
                if c.gain > 0 {
                    let mut g = good.clone();
                    g.sort_by_key(|&s| -val(qb.role_at(s).unwrap()));
                    let verb = if matches!(mover, Role::Knight | Role::Pawn | Role::King) {
                        format!("forks {}", the_list(qb, &g))
                    } else if q.is_check() {
                        let rest: Vec<Square> = g.iter().copied().filter(|&s| !is_king(qb, s)).collect();
                        format!("gives check and attacks {} at the same time", the_list(qb, &rest))
                    } else {
                        format!("attacks {} at the same time", the_list(qb, &g))
                    };
                    let worth = if big >= 2 { 92 } else if big == 1 { 80 } else { 72 };
                    add!(Motif::Fork, g, worth, verb);
                }
            }
        }
    }

    // A piece behind the moved one opens fire.
    for s in qb.by_color(us) & qb.sliders() & !Bitboard::from_square(a) {
        let fresh = qb.attacks_from(s) & enemy & !pb.attacks_from(s);
        for t in fresh {
            if !attacks::between(s, t).contains(o) {
                continue;
            }
            if is_king(qb, t) {
                let double = q.checkers().contains(a);
                let wins = m.is_capture() || next.is_some_and(|c| c.from == a) || mating;
                if double {
                    add!(Motif::DoubleCheck, vec![t], 90, format!("gives double check, from the {} and {}, so the king has to move", role_name(mover), the(qb, s)));
                } else if wins {
                    let extra = if m.is_capture() { format!("takes the {} with a discovered check from {}", role_name(m.capture().unwrap()), the(qb, s)) } else {
                        match next {
                            Some(c) if c.from == a => format!("gives a discovered check from {}, and the {} attacks {} at the same time", the(qb, s), role_name(mover), the(qb, c.sq)),
                            _ => format!("gives a discovered check from {}", the(qb, s)),
                        }
                    };
                    add!(Motif::DiscoveredCheck, vec![t], 91, extra);
                }
            } else if later().any(|c| c.from == s && c.sq == t && c.gain > 0 && c.k == j + 2) {
                let why = if m.is_capture() {
                    format!("takes the {}{}", role_name(m.capture().unwrap()), if q.is_check() { " with check" } else { "" })
                } else if q.is_check() {
                    "gives check".to_string()
                } else {
                    "moves out of the way".to_string()
                };
                add!(Motif::Discovered, vec![t], 91, format!("{why}, and now {} attacks {}", the(qb, s), the(qb, t)));
            }
        }
    }

    // Skewer: the front piece moves, the one behind it falls.
    if let (true, Some(r), Some(c)) = (matches!(mover, Role::Bishop | Role::Rook | Role::Queen) && !taken, reply, next) {
        let x = orig(r);
        if qb.attacks_from(a).contains(x)
            && qb.color_at(x) == Some(them)
            && c.from == a
            && attacks::ray(a, x).contains(c.sq)
            && attacks::between(a, c.sq).contains(x)
            && qb.role_at(c.sq) == Some(c.role)
            && c.gain > 0
            && val(qb.role_at(x).unwrap()) >= val(c.role)
            && c.role != Role::Pawn
        {
            add!(Motif::Skewer, vec![x, c.sq], 93, format!("skewers {}: when {} moves, {} behind it falls", the_list(qb, &[x, c.sq]), the_plain(qb, x), the_plain(qb, c.sq)));
        }
    }

    // A fresh pin on a piece that is then won.
    let mut pinned_now = Bitboard::EMPTY;
    if !taken || reply.is_some_and(|r| pins(qb, them).iter().any(|x| x.pinned == orig(r) && x.pinner == a)) {
        let old = pins(pb, them);
        for x in pins(qb, them) {
            let role = qb.role_at(x.pinned).unwrap();
            if role == Role::Pawn || old.iter().any(|y| y.pinned == x.pinned && y.behind == x.behind) || x.pinner != a {
                continue;
            }
            if exchange_or0(p, x.pinned) >= val(role) {
                continue;
            }
            let still = |c: &Cap| c.sq == x.pinned && l.pos[j + 1..=c.k].iter().all(|z| z.board().role_at(x.pinned) == Some(role));
            let sold = |c: &Cap| reply.is_some_and(|r| orig(r) == x.pinned && dest(r) == c.sq) && c.k == j + 2;
            if later().any(|c| c.role == role && c.k <= j + 4 && (still(c) || sold(c))) {
                pinned_now.add(x.pinned);
                add!(Motif::Pin, vec![x.pinned, x.behind], if val(role) > val(mover) { 91 } else { 80 }, format!("pins {} to {}", the(qb, x.pinned), the(qb, x.behind)));
            }
        }
    }

    // A piece with nowhere to go.
    if !q.is_check() {
        for x in enemy & !qb.pawns() & !qb.kings() & !pinned_now {
            let role = qb.role_at(x).unwrap();
            let falls = later().any(|c| c.k <= j + 4 && c.role == role && (c.sq == x || reply.is_some_and(|r| orig(r) == x && dest(r) == c.sq)));
            if !falls || exchange_or0(p, x) > 0 {
                continue;
            }
            let Some(f) = pass(q) else { continue };
            let cost = exchange(&f, x);
            if cost < 2 {
                continue;
            }
            let safe = q.legal_moves().iter().any(|&e| orig(e) == x && capture_gain(q, e) > -2);
            let guarded = {
                // Could it simply be protected well enough? Not when the attacker is worth less.
                attackers(qb, x, us).into_iter().any(|s| val(qb.role_at(s).unwrap()) < val(role))
            };
            if !safe && guarded {
                add!(Motif::Trapped, vec![x], 89, format!("traps {}", the(qb, x)));
            }
        }
    }

    // Pulling a guard away.
    if let Some(r) = reply {
        let d = orig(r);
        let forced = (r.is_capture() && r.to() == a) || q.is_check();
        let q2 = &l.pos[j + 2];
        if let (true, Some(&n)) = (forced && j + 2 < end, l.mv.get(j + 2)) {
            let t = dest(n);
            let last_mate = j + 3 == l.len() && l.mates();
            let pays = (n.is_capture() && capture_gain(q2, n) > 0) || n.is_promotion() || last_mate;
            let guarded_before = qb.attacks_from(d).contains(t);
            let guards_after = q2.board().attacks_from(dest(r)).contains(t);
            if pays && t != a && t != dest(r) && guarded_before && !guards_after && (!is_king(qb, d) || !n.is_capture() || last_mate) {
                let role = qb.role_at(d).unwrap();
                let what = if n.is_capture() { the(q2.board(), t) } else { brace(t) };
                if m.is_capture() && r.to() == a {
                    add!(Motif::Overload, vec![d, t], 87, format!("asks too much of {}, which can't guard both {} and {}", the(qb, d), brace(a), what));
                } else if r.is_capture() && r.to() == a {
                    add!(Motif::Deflection, vec![d, t], 87, format!("pulls the {} away from protecting {}", role_name(role), what));
                } else if role != Role::King {
                    add!(Motif::Deflection, vec![d, t], 82, format!("forces the {} to move, so it no longer protects {}", role_name(role), what));
                }
            }
            // Dragging a big piece onto a bad square.
            let role = qb.role_at(d).unwrap();
            if r.is_capture()
                && r.to() == a
                && matches!(role, Role::King | Role::Queen | Role::Rook)
                && capture_gain(p, m) < 0
                && l.pos[j + 3].board().attacks_from(dest(n)).contains(a)
            {
                let hit = role == Role::King && !n.is_capture() || caps.iter().any(|c| c.k == j + 4 && c.sq == a);
                if hit {
                    add!(Motif::Attraction, vec![a], 94, format!("sacrifices the {} to draw the {} to {}", role_name(m.role()), role_name(role), brace(a)));
                }
            }
        }
    }

    // A mate threat that costs something else.
    if let (false, false, Some(f), Some(c)) = (q.is_check(), taken, pass(q), next) {
        if let Some(mt) = f.legal_moves().iter().copied().find(|&x| play(&f, x).is_checkmate()) {
            let old = pass_mate(p, us);
            if c.gain > 0 && !old {
                let t = c.sq;
                let extra = if t == dest(mt) { format!("threatens mate on {}", brace(t)) } else if qb.color_at(t) == Some(them) && qb.attacks_from(dest(m)).contains(t) { format!("threatens mate on {} and attacks {} at the same time", brace(dest(mt)), the(qb, t)) } else if qb.color_at(t) == Some(them) { format!("threatens mate on {}, and stopping it costs {}", brace(dest(mt)), the(qb, t)) } else { format!("threatens mate on {}, and stopping it costs material", brace(dest(mt))) };
                add!(Motif::MateThreat, vec![dest(mt), t], 90, extra);
            }
        }
    }

    // A pawn that gets through.
    if m.role() == Role::Pawn {
        if m.is_promotion() {
            add!(Motif::Promotion, vec![a], if mating { 40 } else { 78 }, format!("promotes on {}", brace(a)));
        } else {
            let mut s = a;
            for k in (j + 2..end).step_by(2) {
                if orig(l.mv[k]) == s {
                    s = dest(l.mv[k]);
                    if l.mv[k].is_promotion() {
                        // One step away: does every answer still let it through?
                        let y = &l.pos[j + 1];
                        let stopped = k == j + 2 && y.legal_moves().iter().any(|&x| {
                            let z = play(y, x);
                            !z.legal_moves().iter().any(|&w| orig(w) == a && w.is_promotion() && exchange_or0(&play(&z, w), dest(w)) <= 0)
                        });
                        add!(Motif::Promotion, vec![s], 78, if stopped { format!("threatens to promote on {}", brace(s)) } else { format!("pushes the pawn, and nothing can stop it from promoting on {}", brace(s)) });
                        break;
                    }
                }
            }
        }
    }

    // Something sharper before taking back.
    if j >= 2 {
        let prev = l.mv[j - 1];
        if prev.is_capture() && m.to() != prev.to() && next.is_some_and(|c| c.to == dest(prev) && c.gain > 0) && (q.is_check() || m.is_capture()) {
            let could = p.legal_moves().iter().any(|x| x.is_capture() && x.to() == prev.to());
            if could {
                add!(Motif::Intermezzo, vec![dest(prev)], 79, format!("slips in {} before taking back on {}", if q.is_check() { "a check" } else { "a capture" }, brace(dest(prev))));
            }
        }
    }
}

fn pass_mate(p: &Chess, us: Color) -> bool {
    let f = if p.turn() == us { Some(p.clone()) } else { pass(p) };
    f.is_some_and(|f| f.legal_moves().iter().any(|&x| play(&f, x).is_checkmate()))
}

fn exchange_or0(p: &Chess, s: Square) -> i32 {
    exchange(p, s)
}

fn brace(s: Square) -> String {
    format!("{{{s}}}")
}

fn the_plain(b: &Board, s: Square) -> String {
    format!("the {}", role_name(b.role_at(s).unwrap()))
}

pub fn times(n: usize) -> &'static str {
    match n {
        0 => "never",
        1 => "once",
        2 => "twice",
        3 => "three times",
        _ => "four times",
    }
}

/// Describe a checkmate on the board, if it has a recognisable shape.
pub fn mate_pattern(q: &Chess, last: Move) -> (Option<Motif>, String) {
    let b = q.board();
    let them = q.turn();
    let k = b.king_of(them).unwrap();
    let a = dest(last);
    let checkers = q.checkers();
    let c = checkers.first().unwrap_or(a);
    let role = b.role_at(c).unwrap_or(Role::Queen);
    let near = attacks::king_attacks(k);
    let own = near & b.by_color(them);
    if checkers.count() == 1 && role == Role::Knight && own == near {
        return (Some(Motif::Smothered), "smothered mate: the king is boxed in by its own pieces".to_string());
    }
    if k.rank() == home_rank(them) && c.rank() == k.rank() && matches!(role, Role::Rook | Role::Queen) {
        let front = near & !Bitboard::from_rank(k.rank());
        let blocked = (front & b.by_color(them)).count();
        if blocked >= 2 || (blocked >= 1 && front.count() == 2) {
            return (Some(Motif::BackRank), if blocked >= 2 { "back-rank mate: the king is stuck behind its own pawns".to_string() } else { "back-rank mate: the king can't leave the back rank".to_string() });
        }
    }
    if checkers.count() == 2 {
        return (Some(Motif::DoubleCheck), "mate by double check".into());
    }
    if near.contains(c) {
        let helpers = attackers(b, c, !them);
        if let Some(h) = helpers.first() {
            return (None, format!("mate with the {} on {}, protected by {}", role_name(role), brace(c), the(b, h)));
        }
    }
    (None, format!("mate with the {} on {}", role_name(role), brace(c)))
}
