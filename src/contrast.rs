//! When nothing is won or lost at once: play out both lines and compare what is on the board.
//! Each feature has a rough price, so the one that matters most gets mentioned.

use crate::{board::*, explain::Voice, ideas::{file_open, sq, undeveloped}};
use shakmaty::{Bitboard, Chess, Color, File, Position, Rank, Role, Square};

#[derive(Clone, Debug)]
pub struct Term {
    pub key: &'static str,
    /// Hundredths of a pawn, from the owner's side.
    pub v: i32,
    pub sq: Option<Square>,
    pub n: usize,
}

fn terms(p: &Chess, c: Color) -> Vec<Term> {
    let b = p.board();
    let mut v = vec![];
    let us = b.by_color(c);
    let them = b.by_color(!c);
    let ph = phase(p);
    let k = b.king_of(c).unwrap();
    let eq = (them & b.queens()).any();
    let mut add = |key, val: i32, s: Option<Square>, n: usize| v.push(Term { key, v: val, sq: s, n });

    if ph <= 1 && eq {
        let f = k.file().to_u32();
        let rights = p.castles().has(c, shakmaty::CastlingSide::KingSide) || p.castles().has(c, shakmaty::CastlingSide::QueenSide);
        let central = (2..=5).contains(&f) && !(f == 2 && k.rank() == home_rank(c));
        if central {
            let open = (f.saturating_sub(1)..=(f + 1).min(7)).filter(|&x| (pawns(b, c) & file_bb(File::new(x))).is_empty()).count() as i32;
            add("king_centre", if rights { -14 } else { -38 } - 14 * open, Some(k), open as usize);
        } else {
            let mut holes = 0;
            for x in f.saturating_sub(1)..=(f + 1).min(7) {
                let near = pawns(b, c) & file_bb(File::new(x)) & (Bitboard::from_rank(Rank::new(c.fold_wb(1, 6))) | Bitboard::from_rank(Rank::new(c.fold_wb(2, 5))));
                if near.is_empty() {
                    holes += 1;
                }
            }
            if holes > 0 {
                add("king_cover", -17 * holes * if holes > 1 { 2 } else { 1 }, Some(k), holes as usize);
            }
        }
    }
    if ph == 0 || p.fullmoves().get() < 16 {
        let u = undeveloped(p, c);
        add("undeveloped", -14 * u as i32, None, u);
    }
    for s in us & !b.pawns() & !b.kings() {
        let r = b.role_at(s).unwrap();
        if r == Role::Knight && (4..=6).contains(&rel_rank(s, c)) && pawn_safe_forever(b, s, c) && (attackers(b, s, c) & b.pawns()).any() {
            add("outpost", 30, Some(s), 0);
        }
        if r == Role::Rook {
            if rel_rank(s, c) == 7 {
                add("seventh", 30, Some(s), 0);
            } else if file_open(p, s) {
                add("open_file", 22, Some(s), 0);
            }
        }
    }
    for s in pawns(b, c) {
        let r = rel_rank(s, c) as usize;
        if is_passed(b, s, c) {
            let base = [0, 0, 5, 9, 18, 38, 70, 120, 0][r] * if ph == 2 { 2 } else { 1 };
            add("passed", base, Some(s), 8 - r);
        }
        if (pawns(b, c) & file_bb(s.file()) & ahead(s, c)).any() {
            add("doubled", -13, Some(s), 0);
        }
    }
    if (us & b.bishops()).count() >= 2 && (them & b.bishops()).count() < 2 {
        add("bishop_pair", 24, None, 0);
    }
    v
}

fn sum(t: &[Term], key: &str) -> i32 {
    t.iter().filter(|x| x.key == key).map(|x| x.v).sum()
}

pub struct Reason {
    pub key: &'static str,
    pub head: &'static str,
    pub text: String,
    pub cost: i32,
}

/// The last calm position of a line, not too far out.
pub fn leaf(l: &Line) -> usize {
    let n = l.len().min(4);
    (1..=n).rev().find(|&k| quiet(&l.pos[k])).unwrap_or(n)
}

/// Was this feature on the board before the move? Pawns and rooks count by file, since they move along it.
fn old(x: &Term, before: &[Term]) -> bool {
    before.iter().any(|y| y.key == x.key && match (x.sq, y.sq) {
        (Some(a), Some(b)) if matches!(x.key, "passed" | "isolated" | "doubled" | "open_file") => a.file() == b.file(),
        (Some(_), Some(_)) if matches!(x.key, "seventh" | "king_centre" | "king_cover" | "bishop_pair") => x.v.abs() <= y.v.abs(),
        (a, b) => a.is_some() && a == b,
    })
}

fn poss(v: &Voice, c: Color) -> String {
    if v.me(c) { "your".into() } else { format!("{}'s", v.who(c)) }
}

/// Why `worse` is worse than `better` for `us`, most expensive first.
/// `start` is the position before the move and `now` the one after it: what was there already is no reason.
pub fn reasons(worse: &Chess, better: &Chess, start: &Chess, now: &Chess, us: Color, v: &Voice) -> Vec<Reason> {
    let them = !us;
    let (wu, wt, bu, bt) = (terms(worse, us), terms(worse, them), terms(better, us), terms(better, them));
    let (su, st) = (terms(start, us), terms(start, them));
    let can_castle = |p: &Chess, c: Color| p.castles().has(c, shakmaty::CastlingSide::KingSide) || p.castles().has(c, shakmaty::CastlingSide::QueenSide);
    let pair = |p: &Chess, c: Color| (p.board().by_color(c) & p.board().bishops()).count() >= 2;
    let mut out = vec![];
    let keys = ["king_centre", "king_cover", "undeveloped", "outpost", "seventh", "open_file", "passed", "doubled", "bishop_pair"];
    for key in keys {
        // Ours got worse, or theirs got better.
        for (mine, cost) in [(true, sum(&bu, key) - sum(&wu, key)), (false, sum(&wt, key) - sum(&bt, key))] {
            if cost < 18 {
                continue;
            }
            let c = if mine { us } else { them };
            let here = if mine { &wu } else { &wt };
            let there = if mine { &bu } else { &bt };
            let new: Option<&Term> = here.iter().filter(|x| x.key == key && !there.iter().any(|y| y.key == key && y.sq == x.sq)).filter(|x| !old(x, if mine { &su } else { &st })).max_by_key(|x| x.v.abs());
            let s = new.and_then(|x| x.sq);
            let centre = |p: &Chess| (2..=5).contains(&p.board().king_of(c).unwrap().file().to_u32());
            if key == "king_centre" && centre(better) || key == "king_cover" && worse.board().king_of(c) != better.board().king_of(c) || key == "king_centre" && (can_castle(now, c) || can_castle(worse, c) || !(2..=5).contains(&start.board().king_of(c).unwrap().file().to_u32())) || key == "bishop_pair" && !(pair(start, us) && !pair(now, us) && balance(now, us) == balance(start, us)) {
                continue;
            }
            // They had one before, on whatever file.
            let count = |t: &[Term]| t.iter().filter(|x| x.key == "passed").count();
            if key == "passed" && !mine && count(&wt) <= count(&st) {
                continue;
            }
            let n = new.map_or(0, |x| x.n);
            let whose = poss(v, c);
            let r: Option<(&'static str, String)> = match (key, mine) {
                ("king_centre", true) if new.is_some() => Some(("Leaves the king in the centre", if n > 0 { format!("{whose} king is stuck in the centre with open lines around it") } else { format!("{whose} king is still in the centre") })),
                ("king_cover", true) if new.is_some() => Some(("Weakens the king", if n >= 3 { format!("the pawns in front of {whose} king are gone") } else if n == 2 { format!("there are holes in the pawns in front of {whose} king") } else { format!("there is a hole in the pawns in front of {whose} king") })),
                ("undeveloped", true) if n >= 1 => Some(("Falls behind in development", format!("{} still {} {}", v.who(c), if v.me(c) { "have" } else { "has" }, if n == 1 { "an undeveloped piece".into() } else { format!("{} undeveloped pieces", crate::ideas::small(n)) }))),
                ("passed", false) if s.is_some() => Some(("Allows a passed pawn", format!("{} {} a passed pawn on {}, {} from promoting", v.who(c), if v.me(c) { "have" } else { "has" }, sq(s.unwrap()), if n == 1 { "one step".into() } else { format!("{} steps", crate::ideas::small(n)) }))),
                ("passed", true) => None,
                ("doubled", true) if s.is_some() => Some(("Weakens the pawns", format!("{} left with doubled pawns on the {}-file", v.verb(c, "are", "is"), s.unwrap().file().char()))),
                ("seventh", false) if s.is_some() => Some(("Lets a rook in", format!("{whose} rook gets behind the pawns"))),
                ("open_file", false) if s.is_some_and(|s| (worse.board().rooks() & worse.board().by_color(us) & file_bb(s.file())).is_empty()) => Some(("Lets a rook onto the open file", format!("{whose} rook gets the open {}-file", s.unwrap().file().char()))),
                ("bishop_pair", false) if new.is_some() => Some(("Gives up one of the two bishops", format!("{} both bishops, which work well together", v.verb(c, "keep", "keeps")))),
                _ => None,
            };
            if let Some((head, text)) = r {
                // A passed pawn far from promoting is not what the move was about.
                if cost >= 18 && !(key == "passed" && n > 3) {
                    out.push(Reason { key, head, text, cost });
                }
            }
        }
    }
    out.sort_by_key(|r| -r.cost);
    out
}

/// What the better line gets, when the move itself does not say it.
pub fn gains(better: &Chess, worse: &Chess, start: &Chess, us: Color, v: &Voice) -> Option<String> {
    let them = !us;
    let (su, st) = (terms(start, us), terms(start, them));
    let (bu, wu) = (terms(better, us), terms(worse, us));
    let mut best: Option<(i32, String)> = None;
    let mut put = |c: i32, s: String| {
        if c >= 26 && best.as_ref().is_none_or(|b| c > b.0) {
            best = Some((c, s))
        }
    };
    let whose = poss(v, us);
    let d = |key: &str| sum(&bu, key) - sum(&wu, key);
    let find = |t: &[Term], key: &str| t.iter().filter(|x| x.key == key && !old(x, if std::ptr::eq(t.as_ptr(), bu.as_ptr()) { &su } else { &st })).max_by_key(|x| x.v.abs()).and_then(|x| x.sq);
    if let Some(s) = find(&bu, "passed").filter(|&s| start.board().piece_at(s) != Some(shakmaty::Piece { color: us, role: Role::Pawn })) {
        put(d("passed"), format!("{} a passed pawn on {}", v.verb(us, "get", "gets"), sq(s)));
    }
    // Not a knight that already stands there.
    if let Some(s) = find(&bu, "outpost").filter(|&s| start.board().piece_at(s) != Some(shakmaty::Piece { color: us, role: Role::Knight })) {
        put(d("outpost"), format!("{whose} knight gets to {}, where no pawn can chase it away", sq(s)));
    }
    if let Some(s) = find(&bu, "open_file") {
        put(d("open_file"), format!("{whose} rook gets the open {}-file", s.file().char()));
    }
    // Not when a rook could have gone there right away.
    let direct = start.legal_moves().iter().any(|m| m.role() == Role::Rook && rel_rank(m.to(), us) == 7);
    if find(&bu, "seventh").is_some() && !direct {
        put(d("seventh"), format!("{whose} rook gets behind the pawns"));
    }
    put(d("undeveloped"), format!("{whose} pieces come out faster"));
    best.map(|b| b.1)
}
