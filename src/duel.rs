//! Why one move was worse than another: the same reply is tried after both.
//! First what the reply does after the move played, then why it does not do that after the better move.

use crate::{analysis::PosData, board::*, engine::PvLine, explain::*, ideas::{self, sq}, tactics::the};
use shakmaty::{attacks, CastlingSide, Chess, Color, Move, Position, Role, Square};

/// Does the better move win something against the other good replies as well?
pub fn steady(d: &PosData, p: &Chess, b: Move, us: Color, ply: usize) -> bool {
    let Some(top) = d.lines.first().map(|l| l.score.win()) else { return true };
    // The engine has to think so too: a pawn that is won with nothing for it shows in the score.
    if ply > 4 && d.lines[0].score.mate().is_none() && d.lines[0].score.flip().cp() - 100 * balance(p, us) < 30 {
        return false;
    }
    d.lines.iter().filter(|l| top - l.score.win() < 3.0).all(|l| haul(&Line::with(p, b, &l.pv), us, 10).net >= 1)
}

pub struct Duel<'a> {
    pub p: &'a Chess,
    pub m: Move,
    pub q: &'a Chess,
    pub b: Move,
    pub bq: &'a Chess,
    /// From the position after the move played.
    pub theirs: &'a Line,
    /// From the position before it, starting with the better move.
    pub best: &'a Line,
    /// What was seen after the better move.
    pub db: Option<&'a PosData>,
    /// What was seen after the move played.
    pub dq: &'a PosData,
    pub extra: &'a Extra,
    pub v: &'a Voice,
    /// Winning chances after the move and after the better one.
    pub wa: f64,
    pub wb: f64,
}

/// What a reply does.
#[derive(Clone, Debug)]
pub struct Event {
    pub w: i32,
    pub k: usize,
    pub tag: &'static str,
    pub head: String,
    /// Reads on from the name of the move.
    pub text: String,
    /// The pieces it is about.
    pub on: Vec<Square>,
}

pub struct Verdict {
    pub w: i32,
    /// The reply it is about.
    pub reply: String,
    pub tag: &'static str,
    pub head: String,
    pub first: String,
    pub second: Option<String>,
    /// How sure the second sentence is.
    pub how: i32,
    /// The first sentence says little without the second.
    pub needs: bool,
    pub hot: Vec<Square>,
}

fn worth(r: Role) -> i32 {
    match r {
        Role::King => 100,
        r => val(r),
    }
}

/// Can the piece that just arrived simply be taken?
fn loose(y: &Chess, a: Square) -> bool {
    exchange(y, a) > 0
}

/// Pieces of `us` that the move `r` newly attacks in earnest: worth more than the attacker, or not protected well enough.
fn hits(z: &Chess, r: Move) -> Vec<(Square, i32, bool)> {
    let y = play(z, r);
    let (zb, yb) = (z.board(), y.board());
    let them = z.turn();
    let (o, a) = (orig(r), dest(r));
    let mut out = vec![];
    let turned = pass(&y);
    for s in yb.by_color(!them) {
        let role = yb.role_at(s).unwrap();
        if role == Role::King {
            continue;
        }
        let (now, was) = (attackers(yb, s, them), attackers(zb, s, them));
        let new = now.into_iter().find(|&g| if g == a { !was.contains(o) || r.is_promotion() } else { !was.contains(g) });
        let Some(g) = new else { continue };
        let gain = match &turned {
            // A pinned piece attacks nothing.
            Some(t) => t.legal_moves().iter().filter(|x| x.is_capture() && x.to() == s && orig(**x) == g).map(|x| capture_gain(t, *x)).max().unwrap_or(0),
            // With check: by value alone.
            None if attackers(yb, s, !them).is_empty() => val(role),
            None => val(role) - val(yb.role_at(g).unwrap()),
        };
        if gain >= 1 {
            out.push((s, gain, g == a));
        }
    }
    out.sort_by_key(|x| (-x.1, -worth(yb.role_at(x.0).unwrap())));
    out
}

fn castles(p: &Chess, c: Color) -> bool {
    p.castles().has(c, CastlingSide::KingSide) || p.castles().has(c, CastlingSide::QueenSide)
}

/// What the move at `k` does, the most telling first.
/// `before` is the move that led to the start of the line.
pub fn events(l: &Line, k: usize, before: Option<Move>, threat: Option<&PvLine>, v: &Voice) -> Vec<Event> {
    let mut out = vec![];
    let Some(&r) = l.mv.get(k) else { return out };
    let (z, y) = (&l.pos[k], &l.pos[k + 1]);
    let (zb, yb) = (z.board(), y.board());
    let them = z.turn();
    let us = !them;
    let a = dest(r);
    let next = l.mv.get(k + 1).copied();
    let then = l.mv.get(k + 2).copied();
    let your = |c: Color| if v.me(c) { "your".to_string() } else { format!("{}'s", v.who(c)) };
    let mut add = |w: i32, tag: &'static str, head: String, text: String, on: Vec<Square>| out.push(Event { w: w - 10 * (k as i32 / 2), k, tag, head, text, on });
    if y.is_checkmate() {
        add(120, "mate", "Allows mate".into(), "is mate".into(), vec![]);
        return out;
    }
    let safe = !loose(y, a);
    // A check that is answered by taking the piece attacked nothing for long.
    let hit = if safe && !(y.is_check() && next.is_some_and(|x| victim_sq(x) == Some(a))) { hits(z, r) } else { vec![] };
    let named = |s: Square| the(yb, s);
    // Two things at once.
    let big: Vec<_> = hit.iter().filter(|h| yb.role_at(h.0) != Some(Role::Pawn) && (!attackers(yb, a, us).contains(h.0) || val(yb.role_at(h.0).unwrap()) > val(r.role()) && attackers(yb, a, them).any())).collect();
    let falls = |s: Square| then.is_some_and(|t| victim_sq(t) == Some(s) && capture_gain(&l.pos[k + 2], t) >= 1);
    if y.is_check() && !big.is_empty() && safe {
        let s = big[0].0;
        if big[0].2 {
            add(if falls(s) { 100 } else { 78 }, "fork", "Allows a fork".into(), format!("gives check and attacks {} at the same time", named(s)), vec![s]);
        } else {
            // Another piece does the attacking, now that this one is out of its way.
            add(if falls(s) { 100 } else { 78 }, "fork", "Allows a double attack".into(), format!("gives check and opens an attack on {}", named(s)), vec![s]);
        }
    } else if big.len() >= 2 {
        let s: Vec<Square> = big.iter().take(2).map(|x| x.0).collect();
        let one = big[0].2 && big[1].2;
        add(if s.iter().any(|&x| falls(x)) { 96 } else { 74 }, "fork", if one { "Allows a fork" } else { "Allows a double attack" }.into(), format!("attacks {} and {} at the same time", named(s[0]), named(s[1])), s);
    }
    // A threat the engine sees.
    if let (Some(t), Some(zp)) = (threat.filter(|_| k == 0 && safe && !y.is_check()), pass_to(y, them)) {
        let tl = Line::from_uci(&zp, &t.pv);
        if let Some(&first) = tl.mv.first() {
            let was = z.legal_moves().iter().any(|&x| uci(x) == uci(first) && san(z, x) == san(&zp, first));
            if let Some(n) = t.score.mate().filter(|&n| (1..=3).contains(&n)) {
                let what = if n == 1 { format!("threatens mate with {}", mv(&zp, first)) } else { format!("threatens mate in {n} with {}", mv(&zp, first)) };
                add(84, "threat", "Allows a mate threat".into(), what, vec![]);
            } else if let Some(x) = victim_sq(first).filter(|_| !was) {
                let g = capture_gain(&zp, first);
                if g >= 1 && !hit.iter().any(|h| h.0 == x) {
                    add(44 + 6 * g.min(5), "threat", format!("Allows a threat on the {}", role_name(yb.role_at(x).unwrap())), format!("threatens {}", mv(&zp, first)), vec![x]);
                }
            }
        }
    }
    // One thing.
    if let Some(&&(s, g, own)) = hit.iter().max_by_key(|h| (yb.role_at(h.0) != Some(Role::Pawn), h.1)).as_ref() {
        let role = yb.role_at(s).unwrap();
        let guards = attackers(yb, s, us);
        let n = attackers(yb, s, them).count();
        let how = if role == Role::Pawn || worth(role) <= 3 && r.role() != Role::Pawn {
            if guards.is_empty() {
                ", which nothing protects".to_string()
            } else if guards.count() == 1 && n >= 2 {
                format!(", which only {} protects", the(yb, guards.first().unwrap()))
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        let runs = next.is_some_and(|x| orig(x) == s);
        let w = match role {
            Role::Pawn => 40 + if falls(s) { 24 } else { 0 },
            Role::Queen => 52 + if runs { 6 } else { 0 },
            _ => 50 + if runs { 6 } else { 0 } + if falls(s) { 30 } else { 0 },
        };
        let _ = g;
        let verb = if own { format!("attacks {}{how}", named(s)) } else { format!("opens an attack on {}{how}", named(s)) };
        let head = if role == Role::Pawn { format!("Leaves the {} pawn weak", bare(s)) } else if runs { format!("Lets the {} be chased away", role_name(role)) } else { format!("Lets the {} be attacked", role_name(role)) };
        add(w, "attacks", head, verb, vec![s]);
    }
    if r.is_capture() {
        let x = victim_sq(r).unwrap();
        let what = zb.role_at(x).unwrap();
        // Taking back only counts for what is left over.
        let paid = if k > 0 { Some(l.mv[k - 1]) } else { before }.filter(|n| n.is_capture() && dest(*n) == x).map_or(0, |n| val(n.capture().unwrap()));
        let g = capture_gain(z, r) - paid;
        if g >= 1 {
            // Not on that square yet: it says nothing about the move that was played.
            if k > 2 && what == Role::Pawn && l.pos[0].board().piece_at(x) != zb.piece_at(x) {
                return out;
            }
            let free = attackers(yb, a, us).is_empty();
            let head = if g >= val(what) { format!("Loses a {}", role_name(what)) } else { format!("Leaves the {} {} without enough protection", bare(x), role_name(what)) };
            let gave = before.filter(|b| k == 0 && b.is_capture() && dest(*b) == x).and_then(|b| b.capture());
            if let Some(got) = gave {
                let back = next.is_some_and(|n| n.is_capture() && n.to() == a);
                if !back && got != what {
                    add(46 + 8 * g.min(6), "takes", if what == Role::Rook && val(got) == 3 { format!("Gives a rook for a {}", role_name(got)) } else { format!("Gives a {} for a {}", role_name(what), role_name(got)) }, format!("takes back, and a {} is not enough for the {}", role_name(got), role_name(what)), vec![x]);
                }
            } else { add(46 + 8 * g.min(6), "takes", head, format!("takes {}{}", the(zb, x), if free { ", which nothing protects" } else { "" }), vec![x]); }
        } else if what != Role::Pawn && next.is_some_and(|n| n.is_capture() && n.to() == a) {
            // A trade: did the piece hold something together?
            let held: Vec<Square> = (zb.attacks_from(x) & zb.by_color(us)).into_iter().collect();
            let after = &l.pos[k + 2];
            if let Some(t) = then.filter(|t| victim_sq(*t).is_some_and(|s| held.contains(&s)) && capture_gain(after, *t) >= 1) {
                let s = victim_sq(t).unwrap();
                add(72, "remover", format!("Loses the protection of {}", bare(s)), format!("takes the {} that protects {}, and after {}, {} wins the {}", role_name(what), the(zb, s), mv(y, next.unwrap()), mv(after, t), role_name(after.board().role_at(s).unwrap_or(Role::Pawn))), vec![s]);
            }
            // Or does taking back spoil the pawns?
            let n = next.unwrap();
            if n.role() == Role::Pawn {
                let ab = after.board();
                let f = n.to();
                if is_doubled(ab, f, us) && !is_doubled(zb, orig(n), us) {
                    let king = (pawns(ab, us) & file_bb(orig(n).file())).is_empty() && zb.king_of(us).is_some_and(|k| k.file().to_u32().abs_diff(orig(n).file().to_u32()) <= 1 && rel_rank(k, us) <= 1);
                    add(if king { 56 } else { 38 }, if king { "opens_king" } else { "doubled" }, if king { "Leaves the king exposed".into() } else { "Weakens the pawns".into() }, if king {
                        format!("trades on {}, and taking back with {} opens the {}-file next to {} king", sq(a), mv(y, n), orig(n).file().char(), your(us))
                    } else {
                        format!("trades on {}, and taking back with {} leaves {} with doubled pawns on the {}-file", sq(a), mv(y, n), v.who(us), f.file().char())
                    }, vec![f]);
                }
            }
        }
    }
    if y.is_check() {
        if let Some(n) = next.filter(|n| n.role() == Role::King && !n.is_castle()) {
            if castles(z, us) && !castles(&l.pos[k + 2], us) {
                add(54, "castling", "Loses the right to castle".into(), format!("gives check, and after {} {} castle any more", mv(y, n), v.verb(us, "can't", "can't")), vec![zb.king_of(us).unwrap()]);
            }
        }
    }
    if y.is_check() && safe {
        if let Some(n) = next.filter(|n| n.role() == Role::King) {
            add(40, "check", "Allows a check".into(), format!("gives check and drives the king to {}", sq(dest(n))), vec![]);
        }
    }
    // A passed pawn that runs.
    if r.role() == Role::Pawn && !r.is_capture() && is_passed(yb, a, them) && rel_rank(a, them) >= 4 {
        add(34 + 8 * rel_rank(a, them) as i32, "passed", "Lets a pawn run".into(), "pushes the passed pawn".to_string(), vec![a]);
    }
    // Something quiet that gets ready for something else.
    if let (Some(n), Some(t)) = (next, then) {
        let w = &l.pos[k + 2];
        let new = !z.legal_moves().iter().any(|&x| uci(x) == uci(t)) || {
            let d = dest(t);
            attackers(yb, d, them).contains(a) && !zb.attacks_from(orig(r)).contains(d)
        };
        if new && safe && !r.is_capture() && !y.is_check() && !n.is_capture() {
            let e = events(&line_from(w, t, l, k + 3), 0, Some(n), None, v).into_iter().find(|e| matches!(e.tag, "fork" | "attacks" | "takes" | "remover") && e.w >= 44);
            if let Some(e) = e {
                add(e.w - 14, "prepares", e.head.clone(), format!("prepares {}, which {}", mv(w, t), e.text), e.on.clone());
            }
        }
    }
    out.sort_by_key(|e| -e.w);
    out
}

fn line_from(p: &Chess, t: Move, l: &Line, k: usize) -> Line {
    let mut x = Line::new(p.clone());
    x.push(t);
    for &m in l.mv.iter().skip(k).take(3) {
        x.push(m);
    }
    x
}

fn bare(s: Square) -> String {
    s.to_string()
}

/// The same position with the other side to move.
fn pass_to(y: &Chess, c: Color) -> Option<Chess> {
    if y.turn() == c { Some(y.clone()) } else { pass(y) }
}

fn name(u: &str, z: &Chess) -> Option<Move> {
    from_uci(z, u)
}

impl Duel<'_> {
    fn us(&self) -> Color {
        self.p.turn()
    }
    fn why(&self, path: &[Move]) -> Option<&WhyNot> {
        let u: Vec<String> = path.iter().map(|m| uci(*m)).collect();
        self.extra.why.iter().find(|w| w.moves == u)
    }

    /// Why the event does not happen after the better move, with how sure that is.
    fn answer(&self, e: &Event) -> Option<(i32, String)> {
        let (us, b, bq) = (self.us(), self.b, self.bq);
        let them = !us;
        let r = self.theirs.mv[e.k];
        let z = &self.theirs.pos[e.k];
        let (qb, bb) = (self.q.board(), bq.board());
        let (ro, rd) = (orig(r), dest(r));
        let (bo, ba) = (orig(b), dest(b));
        let rn = mv(z, r);
        let who = role_name(b.role());
        if b.is_capture() && victim_sq(b) == Some(ro) && qb.color_at(ro) == Some(them) {
            return Some((40, format!("it takes the {} that would play {rn}", role_name(r.role()))));
        }
        if ba == rd && !r.is_capture() {
            return Some((30, if san(self.p, b).trim_end_matches('+') == san(z, r).trim_end_matches('+') {
                format!("it puts a {who} on {}, so {} can't go there", sq(ba), the(qb, ro))
            } else {
                format!("it puts the {who} on {}, so {} can't go there", sq(ba), the(qb, ro))
            }));
        }
        // Later in the line the piece it is about has to be one that stands there in both positions.
        if e.k > 0 && (e.on.is_empty() || e.on.iter().any(|&s| bb.piece_at(s) != qb.piece_at(s) && s != bo || qb.piece_at(s) != z.board().piece_at(s))) {
            return None;
        }
        // It is the piece just moved that falls: after the better move there is nothing to take there.
        let (mo, ma) = (orig(self.m), dest(self.m));
        if e.on.contains(&ma) && matches!(e.tag, "takes" | "remover" | "attacks" | "opens_king" | "doubled" | "threat") {
            let stays = bo != mo && bb.piece_at(mo) == self.p.board().piece_at(mo) && !self.m.is_capture() && matches!(e.tag, "attacks" | "threat");
            let other = if b.role() == self.m.role() && b.role() != Role::Pawn { "other " } else { "" };
            return (stays && !hits_there(bq, r, mo)).then(|| (22, format!("the {other}{} stays on {}, out of reach of {rn}", role_name(self.m.role()), sq(mo))));
        }
        // One of two pieces that were hit together has left.
        if e.tag == "fork" && e.on.contains(&bo) && !b.is_capture() && !hits_there(bq, r, ba) {
            return Some((30, format!("it takes the {who} out of the double attack")));
        }
        // The piece that is hit has gone.
        if let Some(&s) = e.on.iter().find(|&&s| s == bo && e.tag != "fork" && e.k == 0) {
            if !hits_there(bq, r, ba) {
                let _ = s;
                return Some((16, format!("it moves the {who} out of reach of {rn}")));
            }
        }
        let same = bq.legal_moves().into_iter().find(|&x| uci(x) == uci(r));
        let Some(same) = same else {
            // Not possible any more. Why?
            if bb.piece_at(ro) != z.board().piece_at(ro) || e.k > 0 && self.q.board().piece_at(ro) != z.board().piece_at(ro) {
                return self.guard(e, r, &rn);
            }
            if e.k > 0 {
                return self.guard(e, r, &rn);
            }
            if bq.is_check() {
                // The piece they would take is the one that gives the check.
                if victim_sq(r) == Some(dest(self.m)) {
                    return (bo == mo && !attackers(self.p.board(), bo, !us).is_empty()).then(|| (30, format!("it gets the {} out of danger with check", role_name(b.role()))));
                }
                return Some((18, format!("it comes with check, which leaves no time for {rn}")));
            }
            if attacks::between(ro, rd).contains(ba) {
                return Some((32, format!("it stops the {} from reaching {}, so {rn} isn't possible", role_name(r.role()), sq(rd))));
            }
            if let Some(pin) = pins(bb, them).into_iter().find(|x| x.pinned == ro) {
                let _ = pin;
                return Some((34, format!("it pins the {} on {}, so {rn} isn't possible", role_name(r.role()), sq(ro))));
            }
            return None;
        };
        // There has to be the same thing to take.
        if r.is_capture() && (!same.is_capture() || victim_sq(r).map(|x| z.board().piece_at(x)) != victim_sq(same).map(|x| bb.piece_at(x))) {
            return (victim_sq(r) == Some(bo) && e.on.contains(&bo) && attackers(bb, ba, them).is_empty()).then(|| (18, format!("it moves the {who} out of danger")));
        }
        let after = play(bq, same);
        let rn = mv(bq, same);
        // The best answer may be to trade off the piece that just moved.
        let traded = self.best.mv.get(1).is_some_and(|x| victim_sq(*x) == Some(ba));
        // Can it be taken there?
        let take = after.legal_moves().iter().copied().filter(|x| x.is_capture() && x.to() == rd).map(|x| (capture_gain(&after, x) - same.capture().map_or(0, val), x)).max_by_key(|x| (x.0.min(1), orig(x.1) == ba, x.0, -val(x.1.role())));
        let could = {
            let y = &self.theirs.pos[e.k + 1];
            y.legal_moves().iter().copied().filter(|x| x.is_capture() && x.to() == rd).map(|x| capture_gain(y, x) - r.capture().map_or(0, val)).max().unwrap_or(-99)
        };
        if let Some((g, x)) = take.filter(|t| t.0 >= 1 && t.0 > could || t.0 == 0 && could < 0 && e.tag != "takes") {
            let by = orig(x);
            let ans = mv(&after, x);
            // The engine knows this answer, and would not give it.
            let doubt = self.why(&[b, same]).is_some_and(|w| {
                let top = w.line.score.win();
                w.line.pv.first() != Some(&uci(x)) && !w.more.iter().any(|l| l.pv.first() == Some(&uci(x)) && top - l.score.win() < 6.0) && val(r.role()) < 3
            });
            if doubt || by == ba && traded || self.theirs.mv.get(e.k + 1).is_some_and(|y| uci(*y) == uci(x)) {
                return None;
            }
            let how = if by == ba {
                if b.role() == Role::Pawn && !b.is_capture() { format!("it guards {}", sq(rd)) } else { format!("it guards {}", sq(rd)) }
            } else if by == orig(self.m) || !attackers(qb, rd, us).contains(by) {
                if attackers(self.p.board(), rd, us).contains(by) { format!("{} keeps guarding {}", the(bb, by), sq(rd)) } else { format!("it lets {} guard {}", the(bb, by), sq(rd)) }
            } else {
                String::new()
            };
            let met = format!("{} can answer {rn} with {ans}", self.v.who(us));
            let then = format!("if {} {rn}, {} can play {ans}", self.v.verb(!us, "play", "plays"), self.v.who(us));
            let w = if g >= 1 { 44 } else { 24 };
            if how.is_empty() && e.k > 0 {
                return self.guard(e, r, &rn);
            }
            return Some((w, if how.is_empty() { then } else { format!("{how}, so {met}") }));
        }
        // The engine's own answer.
        if let Some(w) = self.why(&[b, same]) {
            let ours = w.line.score.win();
            let best = self.db.and_then(|d| d.lines.first()).map_or(self.wb, |l| 100.0 - l.score.win());
            let first = self.db.and_then(|d| d.lines.first()).and_then(|l| l.pv.first()).is_some_and(|u| *u == uci(same));
            // An answer that is there after the move played as well is no difference.
            let both = |x: &Move| self.theirs.mv.get(1).is_some_and(|y| uci(*y) == uci(*x));
            if let Some(x) = w.line.pv.first().and_then(|u| name(u, &after)).filter(|x| !both(x)) {
                let l = Line::from_uci(&after, &w.line.pv);
                let ev = events(&l, 0, Some(same), w.threat_of(), self.v).into_iter().find(|y| y.tag != "castling" && y.tag != "prepares");
                if let Some(y) = ev.filter(|y| y.w >= 38 && ours >= self.wa + 4.0) {
                    let bonus = if ours >= best + 3.0 { 14 } else { 0 };
                    let lead = self.merit().map_or(String::new(), |t| format!("it {t}. "));
                    return Some((18 + bonus - if first { 8 } else { 0 }, if y.tag == "takes" && x.is_capture() {
                        format!("{lead}{} {} {rn}, {} can play {}, taking {}", if lead.is_empty() { "if" } else { "If" }, self.v.verb(!us, "play", "plays"), self.v.who(us), mv(&after, x), the(after.board(), victim_sq(x).unwrap()))
                    } else {
                        format!("{lead}{} {} {rn}, {} can play {}, which {}", if lead.is_empty() { "if" } else { "If" }, self.v.verb(!us, "play", "plays"), self.v.who(us), mv(&after, x), y.text)
                    }));
                }
            }
            if first && ours < self.wa + 4.0 {
                return None;
            }
        }
        self.guard(e, r, &rn)
    }

    /// The target is protected, or has moved.
    fn guard(&self, e: &Event, r: Move, rn: &str) -> Option<(i32, String)> {
        let us = self.us();
        let (qb, bb) = (self.q.board(), self.bq.board());
        let ba = dest(self.b);
        // The square they need is covered.
        let rd = dest(r);
        if e.k > 0 && bb.color_at(rd) != Some(us) && attackers(bb, rd, us).contains(ba) && !attackers(qb, rd, us).any() && val(self.b.role()) <= val(r.role()).max(3) {
            return Some((26, format!("it guards {}, so {rn} no longer works", sq(rd))));
        }
        for &s in &e.on {
            if bb.piece_at(s) != qb.piece_at(s) || bb.color_at(s) != Some(us) || s == ba || is_king(bb, s) {
                continue;
            }
            // Protection is only the point when the piece really falls.
            let falls = self.theirs.mv.iter().step_by(2).take(3).enumerate().any(|(j, x)| victim_sq(*x) == Some(s) && capture_gain(&self.theirs.pos[2 * j], *x) >= 1);
            if !falls {
                continue;
            }
            let (then, now) = (attackers(bb, s, us), attackers(qb, s, us));
            if orig(self.b) == orig(self.m) && now.contains(dest(self.m)) {
                continue;
            }
            if then.contains(ba) && !now.contains(ba) && matches!(e.tag, "attacks" | "takes" | "threat") && worth(bb.role_at(s).unwrap()) <= worth(r.role()).max(3) {
                return Some((28, format!("it protects {}", the(bb, s))));
            }
            if let Some(g) = (then & !now).into_iter().find(|&g| bb.role_at(g) != Some(Role::King)) {
                return Some((26, if g == ba { format!("it protects {}", the(bb, s)) } else if attackers(self.p.board(), s, us).contains(g) { format!("{} keeps protecting {}", the(bb, g), the(bb, s)) } else { format!("it lets {} protect {}", the(bb, g), the(bb, s)) }));
            }
        }
        None
    }

    /// Would the same reply do the same thing after the better move?
    fn holds_anyway(&self, e: &Event) -> bool {
        if e.k > 0 {
            return false;
        }
        let r = self.theirs.mv[0];
        let Some(x) = self.bq.legal_moves().into_iter().find(|&x| uci(x) == uci(r)) else { return false };
        if e.tag == "check" {
            return play(self.bq, x).is_check();
        }
        if e.tag == "threat" && e.on.is_empty() {
            // Mate on the next move is threatened there too.
            return pass(&play(self.bq, x)).is_some_and(|t| t.legal_moves().iter().any(|&c| play(&t, c).is_checkmate()));
        }
        let l = Line::with(self.bq, x, &[]);
        let (qb, bb) = (self.q.board(), self.bq.board());
        let mine = |s: &Square| qb.piece_at(*s) == bb.piece_at(*s) || *s == dest(self.m) && self.bq.board().role_at(orig(self.m)) == Some(self.m.role());
        !e.on.is_empty() && e.on.iter().all(mine) && events(&l, 0, Some(self.b), None, self.v).iter().any(|y| y.tag == e.tag && y.on.iter().all(|s| e.on.contains(s) || *s == orig(self.m)))
    }

    /// A quiet reply still has a point.
    fn quiet(&self) -> Option<Event> {
        let r = *self.theirs.mv.first()?;
        if r.is_capture() {
            return None;
        }
        let rest: Vec<String> = self.theirs.mv[1..].iter().map(|m| uci(*m)).collect();
        let score = self.dq.score()?;
        let t = ideas::Try { prev: Some((self.p, self.m)), p: self.q, m: r, q: &self.theirs.pos[1], dp: self.dq, dq: None, rest: &rest, score, sound: true };
        let id: Vec<_> = ideas::ideas(&t).into_iter().filter(|i| i.w >= 30 && matches!(i.tag, "attacks" | "pin" | "center" | "space" | "outpost" | "seventh" | "open_file" | "threatens")).collect();
        let text = ideas::phrase(&id)?;
        let y = &self.theirs.pos[1];
        let c = y.board().role_at(dest(r))?;
        let head = if id[0].tag == "center" && c == Role::Pawn { "Gives away the centre".into() } else if id[0].tag == "pin" { "Allows a pin".into() } else if id[0].tag == "attacks" && id[0].squares.first().and_then(|s| y.board().role_at(*s)).is_some_and(|r| r != Role::Pawn) {
            format!("Lets the {} be chased away", role_name(y.board().role_at(id[0].squares[0]).unwrap()))
        } else { format!("Lets the {} reach {}", role_name(c), bare(dest(r))) };
        Some(Event { w: 34, k: 0, tag: "quiet", head, text, on: vec![] })
    }

    /// The better line gets somewhere a move or two later, and the line played never does.
    fn later(&self) -> Option<Verdict> {
        let ours: Vec<String> = self.theirs.mv.iter().skip(1).step_by(2).map(|m| uci(*m)).collect();
        let mut found: Vec<Event> = vec![];
        for k in [2, 4] {
            let Some(&t) = self.best.mv.get(k) else { break };
            if ours.contains(&uci(t)) || uci(t) == uci(self.m) {
                continue;
            }
            found.extend(events(self.best, k, None, None, self.v).into_iter().filter(|e| !e.on.iter().any(|&s| victim_sq(self.m) == Some(s) || victim_sq(self.b) == Some(s))).filter(|e| matches!(e.tag, "fork" | "takes" | "remover" | "mate" | "attacks") && !(e.tag == "attacks" && e.w < 44)));
        }
        let won = haul(self.best, self.us(), 9).net >= 1;
        let won = won && self.db.is_none_or(|d| steady(d, self.p, self.b, self.us(), haul(self.best, self.us(), 9).ply));
        let e = found.into_iter().filter(|e| e.tag != "takes" || won).max_by_key(|e| e.w)?;
        let way = (1..e.k).map(|j| mv(&self.best.pos[j], self.best.mv[j])).collect::<Vec<_>>().join(" ");
        let t = mv(&self.best.pos[e.k], self.best.mv[e.k]);
        let head = match e.tag {
            "fork" => e.head.replace("Allows", "Misses"),
            "takes" if e.head.starts_with("Loses") => e.head.replace("Loses", "Misses a chance to win"),
            "mate" => "Misses mate".into(),
            _ => format!("{} was better", mv(self.p, self.b)),
        };
        Some(Verdict { w: e.w + 4, reply: String::new(), tag: "missed", head, first: format!("{} was better. After {way}, {t} {}.", mv(self.p, self.b), e.text), second: None, how: 0, needs: false, hot: e.on })
    }

    /// The piece that moved is what falls, or what it guarded: after the better move it is still in its place.
    /// `about` is what has been said, so that this speaks of the same squares.
    pub fn stays(&self, about: &str) -> Option<String> {
        let us = self.us();
        let r = *self.theirs.mv.first()?;
        let (mo, ma, bo, ba) = (orig(self.m), dest(self.m), orig(self.b), dest(self.b));
        let (qb, bb) = (self.q.board(), self.bq.board());
        let who = if self.b.role() == self.m.role() && another(self) && self.b.role() != Role::Pawn { format!("other {}", role_name(self.m.role())) } else { role_name(self.m.role()).to_string() };
        let lead = format!("{} was better.", mv(self.p, self.b));
        // It must not be lost at once some other way.
        let taken = |s: Square| self.best.mv.iter().skip(1).step_by(2).take(3).any(|x| victim_sq(*x) == Some(s));
        if victim_sq(r) == Some(ma) && !self.m.is_capture() && !self.m.is_castle() {
            // An even trade is not a loss.
            if capture_gain(self.q, r) < 1 {
                return None;
            }
            if bo == mo {
                return (exchange(self.bq, ba) <= 0 && !taken(ba) && self.b.role() == self.m.role()).then(|| {
                    if attackers(bb, ba, !us).is_empty() { format!("{lead} The {who} is safe on {}.", sq(ba)) } else { format!("{lead} The {who} is protected on {}.", sq(ba)) }
                });
            }
            if bb.piece_at(mo) != self.p.board().piece_at(mo) || taken(mo) {
                return None;
            }
            if attackers(bb, mo, !us).is_empty() {
                return Some(format!("{lead} The {who} stays safe on {}.", sq(mo)));
            }
            return (exchange(self.bq, mo) <= 0 && attackers(bb, mo, us).any()).then(|| format!("{lead} The {who} stays on {}, where it's protected.", sq(mo)));
        }
        if bo == mo || self.m.is_castle() || bb.piece_at(mo) != self.p.board().piece_at(mo) {
            return None;
        }
        // Something it guarded and guards no more.
        let mut at: Vec<Square> = vec![dest(r)];
        at.extend(self.theirs.mv.iter().step_by(2).take(3).filter_map(|x| victim_sq(*x)));
        let s = at.into_iter().find(|&s| s != ma && about.contains(&sq(s)) && attackers(bb, s, us).contains(mo) && !attackers(qb, s, us).contains(ma) && bb.piece_at(s) == qb.piece_at(s))?;
        Some(format!("{lead} The {who} stays on {} and keeps guarding {}.", sq(mo), sq(s)))
    }

    /// What the better move does at once, in a few words.
    fn merit(&self) -> Option<String> {
        let l = self.best.cut(self.best.len().min(4));
        let e = events(&l, 0, None, None, self.v).into_iter().find(|e| matches!(e.tag, "attacks" | "fork" | "takes"))?;
        Some(e.text)
    }

    /// The better move had a point of its own, and the reply takes it away.
    fn chance(&self) -> Option<Verdict> {
        let (us, b, bq) = (self.us(), self.b, self.bq);
        let r = *self.theirs.mv.first()?;
        let w = self.theirs.pos.get(1)?;
        let threat = self.db.and_then(|d| d.threat.as_ref());
        let (o, a) = (orig(b), dest(b));
        let rn = mv(self.q, r);
        let same = w.legal_moves().into_iter().find(|&x| uci(x) == uci(b));
        let mut found: Vec<(i32, Event, String)> = vec![];
        if self.m.is_capture() && b.is_capture() && victim_sq(b) == victim_sq(self.m) {
            return None;
        }
        // The same reply is the best one after both moves.
        let either = self.best.mv.get(1).is_some_and(|x| uci(*x) == uci(r)) || self.db.and_then(|d| d.lines.first()).and_then(|l| l.pv.first()).is_some_and(|x| *x == uci(r));
        if either {
            return None;
        }
        for e in events(self.best, 0, None, threat, self.v) {
            if matches!(e.tag, "castling" | "opens_king" | "doubled" | "passed" | "check") {
                continue;
            }
            // Still there to be taken a move later, or taken by the move played: not missed.
            if e.tag == "takes" && (haul(self.best, us, 9).net < 1 || e.on.iter().any(|&s| can_take(w, s) || victim_sq(self.m) == Some(s))) {
                continue;
            }
            let gone = e.on.iter().find(|&&s| s == orig(r)).copied();
            // Protecting a piece does not help it against something cheaper.
            let holds = |s: Square| same.is_some_and(|x| {
                let y = play(w, x);
                pass(&y).is_none_or(|t| !t.legal_moves().iter().any(|&c| c.is_capture() && c.to() == s && orig(c) == a && capture_gain(&t, c) >= 1))
            });
            let how = if let Some(s) = gone {
                Some((26, format!("gets the {} away from {}", role_name(r.role()), sq(s))))
            } else if victim_sq(r) == Some(o) || o == orig(self.m) && victim_sq(r) == Some(dest(self.m)) {
                Some((22, format!("takes the {}", role_name(b.role()))))
            } else if dest(r) == a {
                Some((26, if b.role() == Role::Pawn && w.board().color_at(o) == Some(us) { if can_step(bq.board(), o) { format!("keeps {} off {}", the(w.board(), o), sq(a)) } else { format!("stops {} from advancing", the(w.board(), o)) } } else if w.board().color_at(o) == Some(us) { format!("puts a {} on {}, so {} can't go there", role_name(r.role()), sq(a), the(w.board(), o)) } else { format!("gets to {} first", sq(a)) }))
            } else if same.is_some_and(|x| exchange(&play(w, x), a) > 0) && exchange(bq, a) <= 0 {
                let y = play(w, same.unwrap());
                let new = attackers(y.board(), a, !us) & !attackers(bq.board(), a, !us);
                new.into_iter().next().map(|g| if g == dest(r) { (28, format!("guards {}", sq(a))) } else { (24, format!("lets {} guard {}", the(y.board(), g), sq(a))) })
            } else if let Some(s) = e.on.iter().copied().find(|&s| (attackers(w.board(), s, !us) & !attackers(self.p.board(), s, !us)).contains(dest(r)) && holds(s)) {
                Some((24, format!("protects {}", the(w.board(), s))))
            } else if e.w >= 50 && same.is_none() && w.board().piece_at(o) == self.p.board().piece_at(o) && attacks::between(o, a).contains(dest(r)) {
                Some((24, format!("stops the {} from reaching {}", role_name(b.role()), sq(a))))
            } else if w.is_check() {
                Some((16, "gives check first".to_string()))
            } else {
                None
            };
            // If the reply protects it after the better move as well, nothing was missed by waiting.
            let kept = !matches!(e.tag, "takes" | "mate" | "remover") && bq.legal_moves().into_iter().find(|&x| uci(x) == uci(r)).is_some_and(|x| {
                let y = play(bq, x);
                e.on.iter().any(|&s| attackers(y.board(), s, !us).contains(dest(r)))
            });
            if let Some((x, t)) = how.filter(|_| !kept) {
                found.push((e.w + x, e, t));
            }
        }
        let (w, e, how) = found.into_iter().max_by_key(|x| x.0)?;
        let head = match e.tag {
            "fork" => e.head.replace("Allows", "Misses"),
            "threat" => e.head.replace("Allows", "Misses"),
            "takes" if e.head.starts_with("Loses") => e.head.replace("Loses", "Misses a chance to win"),
            "mate" => "Misses mate".into(),
            "remover" => "Misses a chance to take a key defender".into(),
            _ => format!("{} was better", mv(self.p, b)),
        };
        Some(Verdict { w, reply: rn.clone(), tag: "missed", head, first: format!("{} was better. It {}.", mv(self.p, b), e.text), second: Some(format!("Now {rn} {how}.")), how: 0, needs: false, hot: e.on })
    }

    /// What the reply does, when no rule says why it would not do that after the better move.
    /// The engine says that much: there it is not the answer.
    pub fn reply(&self) -> Option<String> {
        let r = *self.theirs.mv.first()?;
        let u = uci(r);
        let there = |l: &PvLine| l.pv.first() == Some(&u);
        let known = self.db.map(|d| &d.lines).filter(|l| !l.is_empty())?;
        let top = known[0].score.win();
        if known.iter().any(|l| there(l) && top - l.score.win() < 8.0) || self.best.mv.iter().skip(1).step_by(2).take(3).any(|x| uci(*x) == u) {
            return None;
        }
        let threat = self.why(&[self.m, r]).and_then(|w| w.threat_of());
        let e = events(self.theirs, 0, Some(self.m), threat, self.v).into_iter().find(|e| match e.tag {
            "fork" | "remover" | "mate" => true,
            "threat" => e.on.is_empty() || self.falls(e.on[0]),
            "attacks" => e.w >= 50 || self.falls(e.on[0]),
            "takes" => haul(self.theirs, !self.us(), 7).net >= 1,
            _ => false,
        })?;
        Some(format!("{} can answer with {}, which {}.", self.v.cap(!self.us()), mv(self.q, r), e.text))
    }

    /// Does what stands there get taken for a gain soon?
    fn falls(&self, s: Square) -> bool {
        (0..self.theirs.len().min(7)).step_by(2).any(|k| victim_sq(self.theirs.mv[k]) == Some(s) && capture_gain(&self.theirs.pos[k], self.theirs.mv[k]) >= 1)
    }

    pub fn judge(&self, miss: bool) -> Option<Verdict> {
        let (a, b) = (self.allowed(), self.chance().into_iter().chain(self.later()).max_by_key(|v| v.w));
        match (a, b) {
            (Some(a), Some(b)) => Some(if b.w + if miss { 18 } else { 0 } > a.w || a.second.is_none() && a.w < 60 { b } else { a }),
            (a, b) => a.or(b),
        }
    }

    /// The clearest difference between the two moves.
    fn allowed(&self) -> Option<Verdict> {
        let r0 = *self.theirs.mv.first()?;
        let threat = self.why(&[self.m, r0]).and_then(|w| w.threat_of());
        let mut found: Vec<(i32, Event, Option<(i32, String)>, bool)> = vec![];
        // The same reply right after the better move does the same thing.
        let repeated = |e: &Event| {
            let r = uci(self.theirs.mv[e.k]);
            if e.tag == "quiet" {
                return self.best.mv.iter().skip(1).step_by(2).take(4).any(|x| uci(*x) == r) || self.db.and_then(|d| d.lines.first()).and_then(|l| l.pv.first()).is_some_and(|x| *x == r);
            }
            (1..self.best.len().min(6)).step_by(2).any(|k| uci(self.best.mv[k]) == r && events(self.best, k, None, None, self.v).iter().any(|x| x.tag == e.tag && x.on == e.on))
        };
        for k in (0..self.theirs.len().min(5)).step_by(2) {
            let extra = if k == 0 { self.quiet() } else { None };
            for e in events(self.theirs, k, Some(self.m), threat, self.v).into_iter().chain(extra) {
                if repeated(&e) {
                    continue;
                }
                let a = self.answer(&e);
                // Room alone is no reason, unless there is a real answer to it.
                if room(&e) && a.as_ref().is_none_or(|x| x.0 < 24) {
                    continue;
                }
                // A pawn that is attacked but never falls was not weak.
                if e.tag == "attacks" && e.on.len() == 1 && self.theirs.pos[e.k + 1].board().role_at(e.on[0]) == Some(Role::Pawn) && !self.theirs.mv.iter().step_by(2).any(|x| victim_sq(*x) == Some(e.on[0])) {
                    continue;
                }
                // The same piece is attacked soon after the better move as well.
                if e.tag == "attacks" && !e.on.contains(&dest(self.m)) && (1..self.best.len().min(4)).step_by(2).any(|k| events(self.best, k, None, None, self.v).iter().any(|x| x.tag == "attacks" && x.on == e.on)) {
                    continue;
                }
                // Just as true after the better move, and nothing there answers it: not the reason.
                let anyway = self.holds_anyway(&e);
                if anyway && (e.tag == "check" || a.as_ref().is_none_or(|x| x.0 < 24)) {
                    continue;
                }
                let far = if e.k >= 2 && matches!(e.tag, "attacks" | "castling" | "doubled" | "passed" | "check") { 8 * (e.k as i32 / 2) } else { 0 };
                let w = e.w - far + a.as_ref().map_or(-18, |x| x.0);
                let needs = anyway || room(&e);
                found.push((w, e, a, needs));
            }
        }
        let (w, e, a, needs) = found.into_iter().max_by_key(|x| x.0)?;
        let z = &self.theirs.pos[e.k];
        let r = mv(z, self.theirs.mv[e.k]);
        let lead: String = (0..e.k).map(|j| mv(&self.theirs.pos[j], self.theirs.mv[j])).collect::<Vec<_>>().join(" ");
        let first = if e.k == 0 { format!("{r} {}.", e.text) } else { format!("After {lead}, {r} {}.", e.text) };
        let how = a.as_ref().map_or(0, |x| x.0);
        let second = a.map(|(_, s)| {
            format!("{} was better. {}.", mv(self.p, self.b), upper(&s))
        });
        Some(Verdict { w, reply: r.clone(), tag: e.tag, head: e.head.clone(), first, second, how, needs, hot: e.on.clone() })
    }
}

/// Nothing but a pawn that goes forward.
fn room(e: &Event) -> bool {
    e.tag == "quiet" && (e.text.contains("gains space") || e.text.contains("starts pushing"))
}

/// Does the move `r` still hit the piece on its new square?
/// The better move is made by another piece.
fn another(d: &Duel) -> bool {
    orig(d.b) != orig(d.m)
}

fn hits_there(bq: &Chess, r: Move, at: Square) -> bool {
    match bq.legal_moves().into_iter().find(|&x| uci(x) == uci(r)) {
        Some(x) => {
            let y = play(bq, x);
            attackers(y.board(), at, bq.turn()).any()
        }
        // It cannot be played at all, so nothing can be said about what it attacks.
        None => true,
    }
}

/// Is there a capture on `s` for the side to move that wins something?
fn can_take(z: &Chess, s: Square) -> bool {
    z.legal_moves().iter().any(|&x| x.is_capture() && victim_sq(x) == Some(s) && capture_gain(z, x) >= 1)
}
