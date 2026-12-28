//! Maia-3: what would a person of this rating play here? The board as the network wants it, and its answer as moves.

use shakmaty::{Chess, Color, Move, Position, Role};

/// 64 squares with 12 kinds of piece each, always seen from the side to move.
pub fn encode(p: &Chess) -> Vec<f32> {
    let mut x = vec![0.0; 64 * 12];
    for (sq, pc) in p.board().iter() {
        let s = if p.turn() == Color::Black { sq.flip_vertical() } else { sq };
        x[s.to_usize() * 12 + pc.role as usize - 1 + if pc.color == p.turn() { 0 } else { 6 }] = 1.0;
    }
    x
}

/// The ratings it was trained on.
pub fn strength(elo: u32) -> f32 {
    (elo as f32).clamp(600.0, 2600.0)
}

/// Every legal move with the share of players who would choose it, most likely first.
pub fn decode(p: &Chess, at: impl Fn(usize) -> f32) -> Vec<(Move, f32)> {
    let mut r: Vec<(Move, f32)> = p
        .legal_moves()
        .iter()
        .map(|&m| {
            let (mut f, mut t) = (crate::board::orig(m), crate::board::dest(m));
            if p.turn() == Color::Black {
                f = f.flip_vertical();
                t = t.flip_vertical();
            }
            let i = match m.promotion() {
                Some(r) => {
                    let k = match r {
                        Role::Queen => 0,
                        Role::Rook => 1,
                        Role::Bishop => 2,
                        _ => 3,
                    };
                    4096 + f.file().to_usize() * 32 + t.file().to_usize() * 4 + k
                }
                None => f.to_usize() * 64 + t.to_usize(),
            };
            (m, at(i))
        })
        .collect();
    let max = r.iter().map(|x| x.1).fold(f32::MIN, f32::max);
    let mut sum = 0.0;
    for x in &mut r {
        x.1 = (x.1 - max).exp();
        sum += x.1;
    }
    for x in &mut r {
        x.1 /= sum;
    }
    r.sort_by(|a, b| b.1.total_cmp(&a.1));
    r
}
