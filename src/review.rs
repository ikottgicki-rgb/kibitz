//! A whole game: notes for every move, accuracy, and the moments that decided it.

use crate::{analysis::PosData, board::*, explain::*, game::*};
use serde::Serialize;
use shakmaty::Color;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Side {
    pub accuracy: f64,
    pub counts: std::collections::BTreeMap<Class, usize>,
}

/// One number for a side's play. The curve is fitted to the accuracies chess.com publishes with its games
/// (46 of them, on average within 5 points); lichess's formula was further off.
pub fn game_accuracy(notes: &[Note], side: Color) -> f64 {
    let l: Vec<f64> = notes.iter().filter(|n| (n.ply % 2 == 0) == side.is_white()).map(|n| n.loss.min(40.0)).collect();
    if l.is_empty() {
        return 100.0;
    }
    let mean = l.iter().sum::<f64>() / l.len() as f64;
    (1000.0 * (-0.1 * mean.powf(0.9)).exp()).round() / 10.0
}

pub fn notes(g: &Game, l: &Line, data: &[Option<PosData>], extra: &[Extra], you: Option<Color>, book: &dyn Fn(usize) -> Option<String>) -> Vec<Note> {
    let sp = spent(g);
    let none = Extra::default();
    let mut out = vec![];
    for i in 0..l.len() {
        let (Some(Some(dp)), Some(Some(dq))) = (data.get(i), data.get(i + 1)) else { break };
        let white = l.pos[i].is_white_turn();
        let elo = g.elo(white).unwrap_or(1500);
        let b = book(i);
        out.push(note(&Input {
            line: l,
            i,
            before: if i > 0 { data[i - 1].as_ref() } else { None },
            dp,
            dq,
            extra: extra.get(i).unwrap_or(&none),
            you,
            elo,
            book: b.as_deref(),
            spent: sp.get(i).copied().flatten(),
            clock: g.clocks.get(i).copied().flatten(),
        }));
    }
    out
}

/// Positions that need a second look to explain move `i`, each as the moves that lead there from
/// before the move: the better move, and captures that look possible but are not.
pub fn wants(l: &Line, i: usize, dp: &PosData, dq: &PosData) -> Vec<Vec<String>> {
    let (p, q, m) = (&l.pos[i], &l.pos[i + 1], l.mv[i]);
    let u = uci(m);
    let mut out = vec![];
    let Some(b) = dp.lines.first() else { return out };
    let loss = b.score.win() - dq.score().map_or(50.0, |s| 100.0 - s.win());
    let pick = |z: &shakmaty::Chess, at, next: Option<&String>| tempting(z, at).map(uci).filter(|c| Some(c) != next);
    if let Some(bm) = b.pv.first().filter(|x| **x != u && loss >= 2.5).and_then(|x| from_uci(p, x)) {
        out.push(vec![uci(bm)]);
        if let Some(c) = pick(&play(p, bm), dest(bm), b.pv.get(1)) {
            out.push(vec![uci(bm), c]);
        }
    }
    if loss >= 4.0 {
        if let Some((r, pv)) = dq.lines.first().and_then(|x| Some((from_uci(q, x.pv.first()?)?, &x.pv))) {
            // The defences against the reply, to see whether a loss can be avoided.
            out.push(vec![u.clone(), uci(r)]);
            // The same reply after the better move.
            if let Some(bm) = b.pv.first().filter(|x| **x != u).and_then(|x| from_uci(p, x)) {
                let bq = play(p, bm);
                if shakmaty::Position::legal_moves(&bq).iter().any(|&x| uci(x) == uci(r)) && !out.contains(&vec![uci(bm), uci(r)]) {
                    out.push(vec![uci(bm), uci(r)]);
                }
            }
            if let Some(c) = pick(&play(q, r), dest(r), pv.get(1)) {
                out.push(vec![u, uci(r), c]);
            }
        }
    } else if loss < 2.0 {
        if let Some(s) = sacrifice(p, m, q).filter(|s| dq.line_for(&uci(s.take)).is_none()) {
            out.push(vec![u, uci(s.take)]);
        }
    }
    out
}

/// The position a second look is about.
pub fn at(p: &shakmaty::Chess, path: &[String]) -> shakmaty::Chess {
    Line::from_uci(p, path).last().clone()
}

trait WhiteTurn {
    fn is_white_turn(&self) -> bool;
}
impl WhiteTurn for shakmaty::Chess {
    fn is_white_turn(&self) -> bool {
        use shakmaty::Position;
        self.turn().is_white()
    }
}

/// Plain text of a review, for reading in a terminal.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn print(l: &Line, notes: &[Note], only_marked: bool) {
    let strip = |s: &str| {
        let mut o = String::new();
        let mut skip = false;
        for c in crate::plain::flat(s).chars() {
            match c {
                '{' | '}' | '«' => {}
                '|' => skip = true,
                '»' => skip = false,
                _ if skip => {}
                _ => o.push(c),
            }
        }
        o
    };
    for n in notes {
        let plain = matches!(n.class, Class::Best | Class::Excellent | Class::Good | Class::Book | Class::Forced);
        if only_marked && plain {
            continue;
        }
        let num = format!("{}{}", n.ply / 2 + 1, if n.ply % 2 == 0 { "." } else { "..." });
        println!("{num} {} [{:?} -{:.0}% win {:.0} p{:.2}]  {}", n.san, n.class, n.loss, n.win, n.chance.unwrap_or(-1.0), strip(&n.head));
        println!("      fen {}", fen(&l.pos[n.ply]));
        for t in n.text.iter().chain(&n.better).chain(&n.aside) {
            println!("      {}", strip(t));
        }
        for s in &n.shows {
            let st: Vec<String> = s.steps.iter().map(|x| if x.say.is_empty() { x.san.clone() } else { format!("{} ({})", x.san, strip(&x.say)) }).collect();
            println!("      > {}: {} => {}", s.label, st.join("  "), s.end);
        }
    }
    println!("accuracy: white {:.1} black {:.1}", game_accuracy(notes, Color::White), game_accuracy(notes, Color::Black));
}

/// Raised whenever the wording or the verdicts change, so stored summaries are made again.
pub const VERSION: u32 = 4;

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn is_bad(c: Class) -> bool {
    matches!(c, Class::Inaccuracy | Class::Mistake | Class::Miss | Class::Blunder)
}

/// The few moves that decided the game, in order.
pub fn moments(notes: &[Note], you: Option<Color>) -> Vec<usize> {
    let mut v: Vec<(f64, usize)> = notes
        .iter()
        .filter_map(|n| {
            let mover = if n.ply % 2 == 0 { Color::White } else { Color::Black };
            let mine = if you == Some(mover) { 1.25 } else { 1.0 };
            let w = match n.class {
                Class::Brilliant => 60.0,
                Class::Great => 24.0,
                Class::Tricky => 14.0,
                Class::Blunder | Class::Mistake | Class::Miss => n.loss,
                _ => return None,
            };
            Some((w * mine, n.ply))
        })
        .collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.truncate(7);
    let mut p: Vec<usize> = v.into_iter().map(|x| x.1).collect();
    p.sort();
    p
}

/// What kind of slip a set of tags points at. One label per move.
pub fn lesson(tags: &[String]) -> Option<&'static str> {
    let has = |t: &str| tags.iter().any(|x| x == t);
    Some(if has("missed_mate") {
        "missed_mate"
    } else if has("allows_mate") {
        "allowed_mate"
    } else if has("fell_for_trap") {
        "trap"
    } else if has("missed_material") {
        "missed_win"
    } else if has("loses_material") {
        if has("ignored_threat") {
            "threat"
        } else if ["fork", "pin", "skewer", "discovered", "discovered_check", "double_check", "trapped", "deflection", "overload", "attraction", "allows_double"].iter().any(|t| has(t)) {
            "tactic"
        } else if has("en_prise") || has("bad_capture") || has("left_guard") || has("hanging") || has("blocked_guard") {
            "hanging"
        } else {
            "tactic"
        }
    } else if has("allows_double") {
        "tactic"
    } else if ["missed_defends", "missed_prevents"].iter().any(|t| has(t)) {
        "threat"
    } else if ["left_guard", "blocked_guard", "greedy", "missed_only"].iter().any(|t| has(t)) {
        "hanging"
    } else if ["missed_threatens", "missed_wins", "missed_pin", "missed_takes", "missed_double"].iter().any(|t| has(t)) {
        "missed_win"
    } else if ["wrong_capture", "missed_recapture", "missed_trade", "trades_behind"].iter().any(|t| has(t)) {
        "captures"
    } else if ["lost_castling", "weak_king", "opens_king", "king_centre", "king_cover", "king_attacked", "king_chased", "missed_castle"].iter().any(|t| has(t)) {
        "king"
    } else if ["moved_twice", "early_queen", "slow_pawn", "undeveloped", "loses_time", "missed_develop", "missed_center", "missed_attacks"].iter().any(|t| has(t)) {
        "development"
    } else if ["gives_passer", "passed", "king_away", "missed_passer", "missed_push_passer", "missed_king_active", "missed_king_hunts", "missed_king_stops", "missed_rook_behind"].iter().any(|t| has(t)) {
        "endgame"
    } else if ["doubled", "isolated", "gives_outpost", "outpost", "gives_file", "open_file", "bishop_pair", "stuck", "room", "passive", "centre", "seventh", "rim", "shut_in_bishop", "left_square", "opened_line", "released_pin", "missed_outpost", "missed_open_file", "missed_seventh"].iter().any(|t| has(t)) {
        "position"
    } else {
        return None;
    })
}

pub fn lesson_name(k: &str) -> &'static str {
    match k {
        "missed_mate" => "Missed mates",
        "allowed_mate" => "Allowed mate",
        "trap" => "Fell for traps",
        "missed_win" => "Missed a chance to win material",
        "threat" => "Did not see the threat",
        "hanging" => "Left something unprotected",
        "tactic" => "Walked into a tactic",
        "king" => "King safety",
        "development" => "Lost time in the opening or middlegame",
        "captures" => "Took back or traded the wrong way",
        "endgame" => "Endgame technique",
        "position" => "Gave up good squares and lines",
        _ => "Other",
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Summary {
    pub v: u32,
    pub white: Side,
    pub black: Side,
    pub moments: Vec<usize>,
    pub story: Vec<String>,
    /// Win chances for White after each move, for the small graph in lists.
    pub graph: Vec<u8>,
    pub lessons: Vec<serde_json::Value>,
}

pub fn summary(g: &Game, l: &Line, notes: &[Note], data: &[Option<PosData>], you: Option<Color>) -> Summary {
    let side = |c: Color| {
        let mut s = Side { accuracy: game_accuracy(notes, c), ..Default::default() };
        for n in notes.iter().filter(|n| (n.ply % 2 == 0) == c.is_white()) {
            *s.counts.entry(n.class).or_default() += 1;
        }
        s
    };
    let lessons = notes
        .iter()
        .filter(|n| matches!(n.class, Class::Mistake | Class::Miss | Class::Blunder))
        .map(|n| {
            let d = data[n.ply].as_ref();
            // Good for practice: one clearly best move.
            let gap = d.map_or(0.0, |d| match (d.lines.first(), d.lines.get(1)) {
                (Some(a), Some(b)) => a.score.win() - b.score.win(),
                _ => 0.0,
            });
            serde_json::json!({ "ply": n.ply, "class": n.class, "kind": lesson(&n.tags), "head": n.head, "san": n.san, "loss": n.loss, "gap": gap.round(), "rushed": n.tags.iter().any(|t| t == "rushed"), "fen": fen(&l.pos[n.ply]) })
        })
        .collect();
    Summary {
        v: VERSION,
        white: side(Color::White),
        black: side(Color::Black),
        moments: moments(notes, you),
        story: story(g, l, notes, you),
        graph: notes.iter().map(|n| n.win.round() as u8).collect(),
        lessons,
    }
}

fn move_no(ply: usize) -> String {
    format!("{}{}", ply / 2 + 1, if ply % 2 == 0 { "." } else { "..." })
}

/// The game in two or three sentences.
fn story(g: &Game, l: &Line, notes: &[Note], you: Option<Color>) -> Vec<String> {
    let v = Voice { you };
    let mut out = vec![];
    if notes.is_empty() {
        return out;
    }
    // "Loses a pawn" reads on from the move, "The king stays in the centre" does not.
    let why = |n: &Note| {
        let first = n.head.split(' ').next().unwrap_or("");
        let verb = first.len() > 3 && first.ends_with('s') && !matches!(first, "This" | "Its" | "Pieces" | "Pawns" | "Rooks" | "Knights" | "Bishops" | "Queens" | "Kings") || first == "Does";
        if verb { format!(", which {}{}", n.head[..1].to_lowercase(), &n.head[1..]) } else if n.head.starts_with('«') { format!(". {}", n.head) } else { format!(": {}{}", n.head[..1].to_lowercase(), &n.head[1..]) }
    };
    let mark = |n: &Note| format!("{}«{}|{}|{}»", move_no(n.ply), n.san, n.uci, n.ply);
    let winner = match g.tag("Result") {
        "1-0" => Some(Color::White),
        "0-1" => Some(Color::Black),
        _ => None,
    };
    let side = |n: &Note| if n.ply % 2 == 0 { Color::White } else { Color::Black };
    let for_w = |w: f64, c: Color| if c.is_white() { w } else { 100.0 - w };
    // How many times the lead changed hands.
    let mut lead = 0i32;
    let mut turns = 0;
    for n in notes {
        let now = if n.win > 72.0 { 1 } else if n.win < 28.0 { -1 } else { 0 };
        if now != 0 {
            if lead != 0 && now != lead {
                turns += 1;
            }
            lead = now;
        }
    }
    if let Some(w) = winner {
        // The slip after which the winner was never in doubt again.
        let mut last_ok = None;
        for n in notes {
            if for_w(n.win, w) < 68.0 {
                last_ok = Some(n.ply);
            }
        }
        let turn = notes.iter().find(|n| last_ok.is_none_or(|k| n.ply == k + 1));
        match turn {
            Some(n) if side(n) != w && n.loss >= 9.0 => out.push(format!("The game was decided by {}{}.", mark(n), why(n))),
            Some(n) if last_ok.is_some() && side(n) == w => {
                // The winner's own move finished it; name the slip that allowed it.
                match notes[..n.ply].iter().rev().take(3).find(|x| side(x) != w && x.loss >= 6.0) {
                    Some(x) => out.push(format!("The game was decided by {}{}.", mark(x), why(x))),
                    None => out.push(format!("{} in front for good with {}.", v.verb_cap(w, "were", "was"), mark(n))),
                }
            }
            _ => {}
        }
        if last_ok == notes.last().map(|n| n.ply) {
            let end = for_w(notes.last().unwrap().win, w);
            if g.tag("Termination").to_lowercase().contains("time") && end < 40.0 {
                out.push(format!("{} won on time from a worse position.", v.cap(w)));
            } else if end < 45.0 {
                out.push(format!("{} won from a position that was not winning.", v.cap(w)));
            }
        }
    }
    if turns >= 2 {
        out.push(format!("The lead changed hands {}.", ["", "", "twice", "three times", "four times", "five times", "six times"].get(turns).unwrap_or(&"many times")));
    }
    // The biggest missed chance on the side that did not win.
    if let Some(c) = you.or(winner.map(|w| !w)) {
        if winner != Some(c) {
            if let Some(n) = notes.iter().filter(|n| side(n) == c && for_w(n.win, c) + n.loss >= 72.0 && n.loss >= 15.0).max_by(|a, b| a.loss.total_cmp(&b.loss)) {
                if !out.iter().any(|s| s.contains(&mark(n))) {
                    out.push(format!("{} best chance slipped away with {}{}.", if v.me(c) { "Your".to_string() } else { format!("{}'s", v.who(c)) }, mark(n), why(n)));
                }
            }
        }
    }
    if let Some(n) = notes.iter().find(|n| n.class == Class::Brilliant) {
        out.push(format!("{} found the brilliant {}.", v.cap(side(n)), mark(n)));
    }
    // A pattern worth knowing about.
    if let Some(c) = you {
        let mine: Vec<&'static str> = notes.iter().filter(|n| side(n) == c && matches!(n.class, Class::Mistake | Class::Miss | Class::Blunder)).filter_map(|n| lesson(&n.tags)).collect();
        let mut best = ("", 0);
        for k in &mine {
            let n = mine.iter().filter(|x| *x == k).count();
            if n > best.1 {
                best = (k, n);
            }
        }
        if best.1 >= 2 && best.1 * 2 >= mine.len() {
            let what = match best.0 {
                "hanging" => "left something unprotected",
                "threat" => "overlooked a threat that was already there",
                "tactic" => "walked into a tactic",
                "missed_win" => "passed up a chance to win material",
                "king" => "came from an unsafe king",
                "development" => "lost time",
                "captures" => "were captures or trades the wrong way round",
                "endgame" => "came in the endgame",
                "position" => "gave up good squares or lines",
                "missed_mate" => "missed a mate",
                "allowed_mate" => "allowed mate",
                _ => "were the same kind",
            };
            let n = |x: usize| crate::ideas::small(x);
            let part = if best.1 < mine.len() { format!("{} of your {}", n(best.1), n(mine.len())) } else if best.1 == 2 { "both of your".into() } else { format!("all {} of your", n(best.1)) };
            out.push(format!("{} mistakes {what}.", upper(&part)));
        }
    }
    let _ = l;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::Position;

    static WRONG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);
    macro_rules! want {
        ($c:expr, $($t:tt)+) => { if !$c { WRONG.lock().unwrap().push(format!($($t)+)); } };
    }

    /// Every move and square named in a text, with the text itself checked for slips.
    fn check(text: &str, ctx: &str) {
        want!(!text.contains("  ") && !text.contains(" ,") && !text.contains("..") && !text.contains(" ."), "{ctx}: {text}");
        for bad in ["You does", "You has", "You is", "You wins", "You goes", "you is", "you has", "you goes", "You was", "yous", "You's", "None", "Some("] {
            want!(!text.contains(bad), "{ctx}: {text}");
        }
        want!(!text.contains(['\u{e001}', '\u{e002}', '\u{e003}', '\u{e004}']), "{ctx}: a mark is left in {text}");
        for bad in ["your your", "the the", "the your", "the White's", "the Black's", "a the ", "your White", "your Black", "It it", " it it ", "and and", "for free for free", "on  "] {
            want!(!text.contains(bad), "{ctx}: {text}");
        }
        for part in text.split('«').skip(1) {
            let (m, _) = part.split_once('»').unwrap_or_else(|| panic!("{ctx}: open move in {text}"));
            let (name, code) = m.split_once('|').unwrap_or_else(|| panic!("{ctx}: move without a code in {text}"));
            // The name and the code have to be the same move. Whether it is legal is checked on the lines.
            let plain = name.trim_end_matches(['+', '#']).split('=').next().unwrap();
            want!(plain.starts_with("O-O") || plain.ends_with(&code[2..4]), "{ctx}: {name} is not {code}");
        }
        for part in text.split('{').skip(1) {
            let (s, _) = part.split_once('}').unwrap_or_else(|| panic!("{ctx}: open square in {text}"));
            let (s, word) = s.split_once(':').unwrap_or((s, "-"));
            want!(s.parse::<shakmaty::Square>().is_ok() && !word.is_empty(), "{ctx}: {s}");
        }
    }

    fn whole(path: &str) -> usize {
        let (g, d) = crate::os::corpus::load(path);
        let l = g.line();
        let d: Vec<_> = d.into_iter().map(Some).collect();
        let ex = crate::os::corpus::load_extra(path);
        let mut n = 0;
        for you in [None, Some(Color::White), Some(Color::Black)] {
            for x in notes(&g, &l, &d, &ex, you, &|_| None) {
                let ctx = format!("{path} {} {}", x.ply + 1, x.san);
                want!(!x.head.is_empty() || !is_bad(x.class), "{ctx}: no headline");
                want!(!is_bad(x.class) || !x.text.is_empty() || x.better.is_some() || !x.shows.is_empty(), "{ctx}: nothing said about a bad move");
                let bare = |t: &str| crate::plain::flat(t).trim_end_matches('.').to_lowercase();
                want!(x.text.iter().chain(&x.better).all(|t| bare(t) != bare(&x.head) && bare(t) != format!("it {}", bare(&x.head))), "{ctx}: {} is said twice", x.head);
                check(&x.head, &ctx);
                for t in x.text.iter().chain(&x.better).chain(&x.aside) {
                    check(t, &ctx);
                    want!(t.ends_with('.') && !t.starts_with(|c: char| c.is_lowercase()), "{ctx}: {t}");
                }
                for s in &x.shows {
                    let start = parse_fen(&s.fen).unwrap();
                    let u: Vec<String> = s.steps.iter().map(|x| x.uci.clone()).collect();
                    let li = Line::from_uci(&start, &u);
                    want!(li.len() == u.len(), "{ctx}: {} has an illegal move", s.label);
                    for (k, st) in s.steps.iter().enumerate() {
                        want!(st.san == san(&li.pos[k], li.mv[k]), "{ctx}: {}", st.san);
                        check(&st.say, &ctx);
                    }
                    check(&s.end, &ctx);
                    // What the button promises has to be what the line shows.
                    if s.end.starts_with("Checkmate") {
                        want!(li.last().is_checkmate(), "{ctx}: no mate at the end");
                    }
                    if s.label.contains("mate") && s.kind != "trap" && s.kind != "threat" && s.kind != "stopped" {
                        want!(li.last().is_checkmate() || li.len() >= 12, "{ctx}: {} does not end in mate", s.label);
                    }
                }
                n += 1;
            }
        }
        n
    }

    #[test]
    fn explanations_hold_together() {
        let here = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/reviews");
        let mut dirs = vec![here.to_string()];
        // A bigger pile of games, when there is one.
        dirs.extend(std::env::var("KIBITZ_CORPUS"));
        let mut n = 0;
        for d in dirs {
            for f in std::fs::read_dir(d).unwrap().flatten() {
                let p = f.path().to_string_lossy().to_string();
                if p.ends_with(".json") && !p.contains("extra") {
                    n += whole(&p);
                }
            }
        }
        let all = WRONG.lock().unwrap();
        for w in all.iter().take(60) {
            println!("{w}");
        }
        assert!(n > 100 && all.is_empty(), "{} problems", all.len());
    }
}
