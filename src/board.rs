//! Board helpers: exchanges, pins, engine lines, and when a line settles.

use shakmaty::{
    attacks, fen::Fen, san::SanPlus, uci::UciMove, Bitboard, Board, CastlingMode, Chess, Color,
    EnPassantMode, File, Move, Position, Rank, Role, Square,
};

pub fn val(r: Role) -> i32 {
    match r {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 100,
    }
}

pub fn role_name(r: Role) -> &'static str {
    match r {
        Role::Pawn => "pawn",
        Role::Knight => "knight",
        Role::Bishop => "bishop",
        Role::Rook => "rook",
        Role::Queen => "queen",
        Role::King => "king",
    }
}

pub fn parse_fen(s: &str) -> Option<Chess> {
    let f: Fen = s.parse().ok()?;
    f.into_position(CastlingMode::Standard)
        .or_else(|e: shakmaty::PositionError<Chess>| e.ignore_invalid_castling_rights())
        .or_else(|e| e.ignore_invalid_ep_square())
        .ok()
}

pub fn fen(p: &Chess) -> String {
    Fen::from_position(p, EnPassantMode::Legal).to_string()
}

/// Position identity without move counters.
pub fn epd(p: &Chess) -> String {
    fen(p).split(' ').take(4).collect::<Vec<_>>().join(" ")
}

pub fn san(p: &Chess, m: Move) -> String {
    SanPlus::from_move(p.clone(), m).to_string()
}

/// A move mentioned in a text: «Nf3|g1f3».
pub fn mv(p: &Chess, m: Move) -> String {
    format!("«{}|{}»", san(p, m), uci(m))
}

pub fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

pub fn from_uci(p: &Chess, s: &str) -> Option<Move> {
    UciMove::from_ascii(s.as_bytes()).ok()?.to_move(p).ok()
}

/// Where the moving piece starts (the king, when castling).
pub fn orig(m: Move) -> Square {
    m.from().unwrap()
}

/// Where the moving piece ends up (the king, when castling).
pub fn dest(m: Move) -> Square {
    match m {
        Move::Castle { king, rook } => {
            let f = if rook > king { File::G } else { File::C };
            Square::from_coords(f, king.rank())
        }
        _ => m.to(),
    }
}

/// The square a capture removes a piece from.
pub fn victim_sq(m: Move) -> Option<Square> {
    match m {
        Move::EnPassant { from, to } => Some(Square::from_coords(to.file(), from.rank())),
        _ if m.is_capture() => Some(m.to()),
        _ => None,
    }
}

pub fn play(p: &Chess, m: Move) -> Chess {
    let mut q = p.clone();
    q.play_unchecked(m);
    q
}

pub fn material(b: &Board, c: Color) -> i32 {
    [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen]
        .iter()
        .map(|&r| val(r) * (b.by_color(c) & b.by_role(r)).count() as i32)
        .sum()
}

/// Non-pawn material of one side.
pub fn pieces_value(b: &Board, c: Color) -> i32 {
    material(b, c) - (b.by_color(c) & b.pawns()).count() as i32
}

/// Nothing in front of the pawn that keeps it from taking a step.
pub fn can_step(b: &Board, s: Square) -> bool {
    let up = if b.color_at(s) == Some(Color::White) { 8 } else { -8 };
    s.offset(up).is_some_and(|t| b.role_at(t).is_none())
}

pub fn balance(p: &Chess, c: Color) -> i32 {
    material(p.board(), c) - material(p.board(), !c)
}

/// The same position with the other side to move. None when in check.
pub fn pass(p: &Chess) -> Option<Chess> {
    if p.is_check() {
        return None;
    }
    p.clone().swap_turn().ok()
}

fn promo_gain(m: Move) -> i32 {
    m.promotion().map_or(0, |r| val(r) - 1)
}

/// What the side to move wins by starting a capture sequence on `sq` (never negative).
pub fn exchange(p: &Chess, sq: Square) -> i32 {
    let mut best: Option<Move> = None;
    for m in p.legal_moves() {
        if m.is_capture() && m.to() == sq {
            let better = best.is_none_or(|b| (val(m.role()), -promo_gain(m)) < (val(b.role()), -promo_gain(b)));
            if better {
                best = Some(m);
            }
        }
    }
    best.map_or(0, |m| capture_gain(p, m).max(0))
}

/// Net gain of making this particular capture when both sides keep taking on that square.
pub fn capture_gain(p: &Chess, m: Move) -> i32 {
    let got = m.capture().map_or(0, val) + promo_gain(m);
    let q = play(p, m);
    if q.is_checkmate() {
        return 100;
    }
    got - exchange(&q, dest(m))
}

/// Pieces of `c` that the other side can win by plain captures right now, best first.
pub fn en_prise(p: &Chess, c: Color) -> Vec<(Square, i32)> {
    let q = if p.turn() == c {
        match pass(p) {
            Some(q) => q,
            None => return vec![],
        }
    } else {
        p.clone()
    };
    let mut v: Vec<(Square, i32)> = (q.board().by_color(c) & !q.board().kings())
        .into_iter()
        .map(|s| (s, exchange(&q, s)))
        .filter(|x| x.1 > 0)
        .collect();
    v.sort_by_key(|x| -x.1);
    v
}

/// Squares of `c`'s pieces that attack `sq` through the current occupancy.
pub fn attackers(b: &Board, sq: Square, c: Color) -> Bitboard {
    b.attacks_to(sq, c, b.occupied())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin {
    pub pinned: Square,
    pub pinner: Square,
    pub behind: Square,
}

/// Every line where a slider of `!c` looks through one piece of `c` at a more valuable one (or the king).
pub fn pins(b: &Board, c: Color) -> Vec<Pin> {
    let mut out = vec![];
    let us = b.by_color(c);
    for s in b.by_color(!c) & b.sliders() {
        let role = b.role_at(s).unwrap();
        for first in b.attacks_from(s) & us {
            let br = b.role_at(first).unwrap();
            if br == Role::King {
                continue;
            }
            let occ = b.occupied().without(first);
            let through = match role {
                Role::Bishop => attacks::bishop_attacks(s, occ),
                Role::Rook => attacks::rook_attacks(s, occ),
                _ => attacks::queen_attacks(s, occ),
            } & !b.attacks_from(s)
                & attacks::ray(s, first);
            for behind in through & us {
                let r2 = b.role_at(behind).unwrap();
                if r2 == Role::King || (val(r2) > val(br) && val(r2) > val(role)) {
                    out.push(Pin { pinned: first, pinner: s, behind });
                }
            }
        }
    }
    out
}

pub fn is_king(b: &Board, s: Square) -> bool {
    b.role_at(s) == Some(Role::King)
}

/// Nothing to win at once, not in check, no pawn about to queen for free.
pub fn quiet(p: &Chess) -> bool {
    if p.is_checkmate() || p.is_stalemate() {
        return true;
    }
    if p.is_check() {
        return false;
    }
    for m in p.legal_moves() {
        if (m.is_capture() || m.is_promotion()) && capture_gain(p, m) > 0 {
            return false;
        }
    }
    true
}

/// A sequence of moves with every position along it.
#[derive(Clone, Debug)]
pub struct Line {
    pub pos: Vec<Chess>,
    pub mv: Vec<Move>,
}

impl Line {
    pub fn new(start: Chess) -> Line {
        Line { pos: vec![start], mv: vec![] }
    }
    pub fn from_uci<S: AsRef<str>>(start: &Chess, moves: &[S]) -> Line {
        let mut l = Line::new(start.clone());
        for u in moves {
            match from_uci(l.last(), u.as_ref()) {
                Some(m) => l.push(m),
                None => break,
            }
        }
        l
    }
    pub fn push(&mut self, m: Move) {
        let q = play(self.last(), m);
        self.pos.push(q);
        self.mv.push(m);
    }
    pub fn with(start: &Chess, m: Move, rest: &[String]) -> Line {
        let mut l = Line::new(start.clone());
        l.push(m);
        for u in rest {
            match from_uci(l.last(), u) {
                Some(m) => l.push(m),
                None => break,
            }
        }
        l
    }
    pub fn last(&self) -> &Chess {
        self.pos.last().unwrap()
    }
    pub fn len(&self) -> usize {
        self.mv.len()
    }
    pub fn is_empty(&self) -> bool {
        self.mv.is_empty()
    }
    pub fn tail(&self, k: usize) -> Line {
        Line { pos: self.pos[k..].to_vec(), mv: self.mv[k..].to_vec() }
    }
    pub fn cut(&self, k: usize) -> Line {
        let k = k.min(self.len());
        Line { pos: self.pos[..=k].to_vec(), mv: self.mv[..k].to_vec() }
    }
    pub fn mates(&self) -> bool {
        self.last().is_checkmate()
    }
}

/// What a line comes to in material, for one side.
#[derive(Clone, Debug, Default)]
pub struct Haul {
    /// Number of moves after which the result stands.
    pub ply: usize,
    /// Net points for the side asked about.
    pub net: i32,
    /// Pieces that side took, and pieces it gave, with equal trades left in.
    pub won: Vec<Role>,
    pub lost: Vec<Role>,
    /// It made a new queen along the way (and the other side did).
    pub promoted: bool,
    pub promoted_opp: bool,
}

/// Follow the line to the point where the material result stops changing.
pub fn haul(l: &Line, who: Color, horizon: usize) -> Haul {
    // Do not stop in the middle of an exchange if the line goes on.
    let mut n = l.len().min(horizon);
    while n < l.len() && !quiet(&l.pos[n]) {
        n += 1;
    }
    if n == 0 {
        return Haul::default();
    }
    let b0 = balance(&l.pos[0], who);
    let mut bal: Vec<i32> = l.pos[..=n].iter().map(|p| balance(p, who) - b0).collect();
    let mut q: Vec<usize> = (1..=n).filter(|&k| quiet(&l.pos[k])).collect();
    if q.last() != Some(&n) {
        // The line itself ends mid-exchange: count what is still to be taken.
        let p = &l.pos[n];
        let pending = if p.is_check() {
            0
        } else {
            p.board().by_color(!p.turn()).into_iter().filter(|&s| !is_king(p.board(), s)).map(|s| exchange(p, s)).max().unwrap_or(0)
        };
        bal[n] += if p.turn() == who { pending } else { -pending };
        q.push(n);
    }
    let fin = bal[n];
    let holds = |k: usize| q.iter().filter(|&&j| j >= k).all(|&j| if fin >= 0 { bal[j] >= fin } else { bal[j] <= fin });
    let ply = q.iter().copied().find(|&k| bal[k] == fin && (fin == 0 || holds(k))).unwrap_or(n);
    let mut h = Haul { ply, net: fin, ..Default::default() };
    tally(l, ply, who, &mut h);
    h
}

/// Who took what along a line. A pawn that queens and is taken at once was only ever a pawn.
pub fn tally(l: &Line, upto: usize, who: Color, h: &mut Haul) {
    let mut fresh: Vec<Square> = vec![];
    for k in 0..upto.min(l.len()) {
        let (m, mine) = (l.mv[k], l.pos[k].turn() == who);
        if let Some(r) = m.capture() {
            let at = victim_sq(m).unwrap();
            let r = if fresh.contains(&at) {
                fresh.retain(|&s| s != at);
                if mine { h.promoted_opp = false } else { h.promoted = false }
                Role::Pawn
            } else {
                r
            };
            if mine { h.won.push(r) } else { h.lost.push(r) }
        }
        for s in fresh.iter_mut().filter(|s| **s == orig(m)) {
            *s = dest(m);
        }
        if m.is_promotion() {
            fresh.push(dest(m));
            if mine { h.promoted = true } else { h.promoted_opp = true }
        }
    }
}

/// The line up to the point where `who` gives something up without having to.
/// What is offered freely is not what the other side "wins".
/// `small`: a pawn pushed where it can be taken counts too.
pub fn unforced(l: &Line, who: Color, small: bool) -> Line {
    for k in 1..l.len() {
        let (p, m) = (&l.pos[k], l.mv[k]);
        if p.turn() != who || p.is_check() || m.is_promotion() {
            continue;
        }
        let cost = if m.is_capture() { -capture_gain(p, m) } else { exchange(&l.pos[k + 1], dest(m)) };
        let taken = l.mv.get(k + 1).is_some_and(|x| x.is_capture() && x.to() == dest(m));
        let hung = en_prise(p, who).first().map_or(0, |x| x.1);
        let gift = small && m.role() == Role::Pawn && !m.is_capture() && cost >= 1;
        if (cost >= 2 || gift) && taken && hung < cost {
            return l.cut(k);
        }
    }
    l.clone()
}

/// The first point where the side has lost (or won) something for good, if that comes early.
pub fn haul_early(l: &Line, who: Color, horizon: usize) -> Haul {
    let h = haul(l, who, horizon);
    if h.ply <= 6 || h.net == 0 {
        return h;
    }
    let sign = h.net.signum();
    let b0 = balance(&l.pos[0], who);
    let n = l.len().min(horizon);
    let at = |calm: &dyn Fn(&Chess) -> bool| -> Vec<(usize, i32)> { (1..=n).filter(|&k| calm(&l.pos[k])).map(|k| (k, balance(&l.pos[k], who) - b0)).collect() };
    let first = |q: &[(usize, i32)], least: i32, by: usize| {
        q.iter().enumerate().find(|(i, x)| x.0 <= by && x.1 * sign >= least && q[*i..].iter().all(|y| y.1 * sign >= x.1 * sign - i32::from(least > 1))).map(|x| x.1.0)
    };
    // The bulk of it, when that falls soon, rather than the pawn that went first. A pawn still hanging does not matter then.
    let calm = |p: &Chess| !p.is_check() && p.legal_moves().iter().all(|&m| !m.is_promotion() && (!m.is_capture() || capture_gain(p, m) <= 1));
    let big = h.net * sign - 1;
    let small = first(&at(&quiet), 1, 6);
    let pawn = small.is_none_or(|k| (balance(&l.pos[k], who) - b0).abs() <= 1);
    // A whole piece within a move or two says it all.
    let quick = if big >= 2 && pawn { first(&at(&calm), 3, 3) } else { None };
    let k = quick.or_else(|| if big >= 2 && pawn { first(&at(&calm), big, 9) } else { None }).or(small);
    if let Some(k) = k {
        // A pawn that is taken back at once belongs to the count.
        let back = k < l.len() && k > 0 && l.mv[k].is_capture() && l.mv[k].to() == dest(l.mv[k - 1]);
        let mut e = haul(&l.cut(k), who, k);
        if back {
            let f = haul(&l.cut(k + 1), who, k + 1);
            if f.net * sign >= 1 {
                e = f;
            }
        }
        e.ply = k;
        return e;
    }
    h
}

fn count_name(r: &str, n: usize, article: &str) -> String {
    let num = ["", "", "two", "three", "four", "five", "six"];
    if n == 1 { format!("{article} {r}") } else { format!("{} {r}s", num.get(n).unwrap_or(&"several")) }
}

/// Name a list of pieces: "a knight and two pawns".
pub fn name_pieces(v: &[Role], b_article: bool) -> String {
    let mut parts = vec![];
    for r in [Role::Queen, Role::Rook, Role::Bishop, Role::Knight, Role::Pawn] {
        let n = v.iter().filter(|&&x| x == r).count();
        if n > 0 {
            let art = if r == Role::Queen && b_article { "the" } else { "a" };
            parts.push(count_name(role_name(r), n, art));
        }
    }
    match parts.len() {
        0 => String::new(),
        1 => parts.remove(0),
        _ => {
            let l = parts.pop().unwrap();
            format!("{} and {l}", parts.join(", "))
        }
    }
}

/// Name what was won net of equal trades: "a pawn", "a rook for a knight", "the queen for a rook".
pub fn name_haul(h: &Haul) -> String {
    let mut w = h.won.clone();
    let mut l = h.lost.clone();
    // Cancel equal trades; a knight for a bishop counts as equal.
    for r in [Role::Queen, Role::Rook, Role::Bishop, Role::Knight, Role::Pawn] {
        while let (Some(i), Some(j)) = (w.iter().position(|&x| x == r), l.iter().position(|&x| x == r)) {
            w.remove(i);
            l.remove(j);
        }
    }
    let minor = |x: &Role| matches!(x, Role::Bishop | Role::Knight);
    while let (Some(i), Some(j)) = (w.iter().position(minor), l.iter().position(minor)) {
        w.remove(i);
        l.remove(j);
    }
    if w.contains(&Role::Rook) && l.iter().filter(|x| minor(x)).count() == 1 {
        let (mut w2, mut l2) = (w.clone(), l.clone());
        w2.remove(w2.iter().position(|&x| x == Role::Rook).unwrap());
        let gave = role_name(l2.remove(l2.iter().position(minor).unwrap()));
        if l2.is_empty() {
            return if w2.is_empty() { format!("a rook for a {gave}") } else { format!("{} for a {gave}", name_pieces(&w, true)) };
        }
        if w2.is_empty() && l2.iter().all(|&x| x == Role::Pawn) {
            return format!("a rook for a {gave} and {}", name_pieces(&l2, false));
        }
    }
    if h.promoted && !h.promoted_opp {
        let rest = name_pieces(&w, true);
        let gave = if l.is_empty() || l == [Role::Pawn] { String::new() } else { format!(" for {}", name_pieces(&l, false)) };
        return if rest.is_empty() { format!("a new queen{gave}") } else { format!("a new queen and {rest}{gave}") };
    }
    if w.is_empty() {
        return match h.net {
            1 => "a pawn".into(),
            _ => "material".into(),
        };
    }
    // A whole army: the biggest piece says enough.
    if w.len() >= 3 && w.iter().map(|&r| val(r)).sum::<i32>() - l.iter().map(|&r| val(r)).sum::<i32>() >= 13 {
        let top = *w.iter().max_by_key(|&&r| val(r)).unwrap();
        return format!("{} and much more", name_pieces(&[top], true));
    }
    let mut s = name_pieces(&w, true);
    if !l.is_empty() {
        s = format!("{s} for {}", name_pieces(&l, false));
    }
    s
}

pub fn home_rank(c: Color) -> Rank {
    c.fold_wb(Rank::First, Rank::Eighth)
}

/// Rank counted from a side's own back rank, 1 to 8.
pub fn rel_rank(s: Square, c: Color) -> u32 {
    let r = s.rank().to_u32() + 1;
    c.fold_wb(r, 9 - r)
}

pub fn pawns(b: &Board, c: Color) -> Bitboard {
    b.pawns() & b.by_color(c)
}

pub fn file_bb(f: File) -> Bitboard {
    Bitboard::from_file(f)
}

pub fn adjacent_files(f: File) -> Bitboard {
    let mut b = Bitboard::EMPTY;
    for d in [-1, 1] {
        if let Some(g) = f.offset(d) {
            b |= Bitboard::from_file(g);
        }
    }
    b
}

/// Squares ahead of `s` from `c`'s side, on any file.
pub fn ahead(s: Square, c: Color) -> Bitboard {
    let mut b = Bitboard::EMPTY;
    for r in 0..8u32 {
        let me = s.rank().to_u32();
        if (c.is_white() && r > me) || (c.is_black() && r < me) {
            b |= Bitboard::from_rank(Rank::new(r));
        }
    }
    b
}

pub fn is_passed(b: &Board, s: Square, c: Color) -> bool {
    let span = (file_bb(s.file()) | adjacent_files(s.file())) & ahead(s, c);
    (pawns(b, !c) & span).is_empty() && (pawns(b, c) & file_bb(s.file()) & ahead(s, c)).is_empty()
}

pub fn is_isolated(b: &Board, s: Square, c: Color) -> bool {
    (pawns(b, c) & adjacent_files(s.file())).is_empty()
}

pub fn is_doubled(b: &Board, s: Square, c: Color) -> bool {
    (pawns(b, c) & file_bb(s.file())).count() > 1
}

/// No enemy pawn can ever attack this square.
pub fn pawn_safe_forever(b: &Board, s: Square, c: Color) -> bool {
    (pawns(b, !c) & adjacent_files(s.file()) & ahead(s, c)).is_empty()
}

/// 0 = opening, 1 = middlegame, 2 = endgame.
pub fn phase(p: &Chess) -> u8 {
    let b = p.board();
    let heavy = pieces_value(b, Color::White) + pieces_value(b, Color::Black);
    if heavy <= 26 || (b.queens().is_empty() && heavy <= 32) {
        return 2;
    }
    let home: usize = Color::ALL
        .iter()
        .map(|&c| (b.by_color(c) & Bitboard::from_rank(home_rank(c)) & (b.knights() | b.bishops())).count())
        .sum();
    if p.fullmoves().get() <= 12 && home >= 3 { 0 } else { 1 }
}
