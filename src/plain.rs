//! The last step before a text is shown. The rules name every piece as "the knight on {f3}" with a mark
//! for its owner; here that becomes "your knight", and the rest is put the way people say it.

use crate::{board::is_king, explain::{upper, Note, Voice}};
use shakmaty::{Board, Color, Square};

const MARKS: [&str; 4] = ["\u{e001}", "\u{e002}", "\u{e003}", "\u{e004}"];

/// Whose piece it is, and whether that side has only one of them.
pub fn mark(b: &Board, s: Square) -> &'static str {
    let Some(p) = b.piece_at(s) else { return "" };
    let one = is_king(b, s) || (b.by_color(p.color) & b.by_role(p.role)).count() == 1;
    MARKS[p.color.fold_wb(0, 1) + if one { 2 } else { 0 }]
}

/// The mark for a side's pieces in general.
pub fn of(c: Color) -> &'static str {
    MARKS[c.fold_wb(2, 3)]
}

struct Named {
    at: usize,
    end: usize,
    big: bool,
    adj: String,
    role: String,
    sq: Option<String>,
    color: Color,
    one: bool,
}

/// The next marked piece: "the knight on {f3}" or "the king", with the mark behind it.
fn next(t: &str) -> Option<Named> {
    let (i, k) = MARKS.iter().enumerate().filter_map(|(k, m)| t.find(m).map(|i| (i, k))).min()?;
    let head = &t[..i];
    let end = i + MARKS[k].len();
    let (color, one) = (if k % 2 == 0 { Color::White } else { Color::Black }, k >= 2);
    let at = head.rfind("the ").max(head.rfind("The "))?;
    let big = head[at..].starts_with('T');
    let body = &head[at + 4..];
    let (words, sq) = match body.rfind(" on {") {
        Some(j) => (&body[..j], Some(body[j + 5..].trim_end_matches('}').to_string())),
        None => (body, None),
    };
    let (adj, role) = words.rsplit_once(' ').map_or((String::new(), words.to_string()), |(a, r)| (a.to_string(), r.to_string()));
    Some(Named { at, end, big, adj, role, sq, color, one })
}

/// Says whose piece it is, the first time in a sentence.
fn owners(t: &str, v: &Voice, own: Option<Color>) -> String {
    let mut out = String::new();
    let mut rest = t;
    let mut said: Vec<Color> = vec![];
    let mut fresh = false;
    while let Some(n) = next(rest) {
        let lead = &rest[..n.at];
        // "your rook on d7 and bishop on a4": in a list the owner is said once.
        let joined = fresh && matches!(lead, " and " | ", ") && said.last() == Some(&n.color);
        out.push_str(lead);
        if lead.contains(". ") {
            said.clear();
        }
        rest = &rest[n.end..];
        let whose = if said.contains(&n.color) || own == Some(n.color) && !v.me(n.color) { "the".to_string() } else if v.me(n.color) { "your".into() } else { format!("{}'s", n.color.fold_wb("White", "Black")) };
        said.push(n.color);
        let mut adj = n.adj.replace("unprotected", "undefended");
        let mut tail = "";
        if let Some(r) = rest.strip_prefix(", which nothing protects") {
            rest = r;
            if lead.ends_with("takes ") || lead.ends_with("take ") || lead.ends_with("taking ") { tail = " for free" } else { adj = "undefended".into() }
        }
        if !joined {
            out.push_str(&if n.big { upper(&whose) } else { whose });
            out.push(' ');
        }
        fresh = tail.is_empty();
        if !adj.is_empty() {
            out.push_str(&adj);
            out.push(' ');
        }
        out.push_str(&match n.sq {
            None => n.role,
            Some(s) if n.one => format!("{{{s}:{}}}", n.role),
            Some(s) => format!("{{{s}}} {}", n.role),
        });
        out.push_str(tail);
    }
    out.push_str(rest);
    out
}

/// "your {e3} pawn and the {h3} pawn" is "your {e3} and {h3} pawns".
fn pairs(t: &str) -> String {
    for role in ["pawn", "knight", "bishop", "rook"] {
        let link = format!("}} {role} and {{");
        let Some(i) = t.find(&link) else { continue };
        let rest = &t[i + link.len()..];
        if let Some(tail) = rest.get(2..).and_then(|r| r.strip_prefix(&format!("}} {role}"))) {
            return format!("{}}} and {{{}}} {role}s{tail}", &t[..i], &rest[..2]);
        }
    }
    t.to_string()
}

/// The moves at the start of a text: "«Nxe5|d7e5» «fxe5|f4e5», ..."
fn moves_at(t: &str) -> (Vec<(&str, &str)>, &str) {
    let mut v = vec![];
    let mut rest = t;
    loop {
        let r = if v.is_empty() { rest } else { rest.strip_prefix(' ').unwrap_or(rest) };
        let Some((m, after)) = r.strip_prefix('«').and_then(|x| x.split_once('»')) else { return (v, rest) };
        v.push(m.split_once('|').unwrap_or((m, "")));
        rest = after;
    }
}

fn target<'a>(m: &(&str, &'a str)) -> &'a str {
    m.1.get(2..4).unwrap_or("")
}

/// Is a piece really had for nothing? Not when the other side has just taken something itself.
fn honest(t: &str, paid: &[&str]) -> String {
    let (m, rest) = moves_at(t);
    let (Some(y), Some(what)) = (m.first().filter(|_| m.len() == 1), rest.strip_prefix(" takes the ")) else { return t.to_string() };
    let Some((what, tail)) = what.split_once(", which nothing protects") else { return t.to_string() };
    if what.contains(". ") || paid.is_empty() {
        return t.to_string();
    }
    let head = &t[..t.len() - rest.len()];
    if paid.contains(&target(y)) { format!("{head} takes back{tail}") } else { format!("{head} takes the {what}{tail}") }
}

/// A string of bare moves is hard to read: two are joined with "and", more become "a few moves later".
fn chain(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = ["After «", "after «", "If «"].iter().filter_map(|w| rest.find(w)).min() {
        let word = &rest[i..i + rest[i..].find('«').unwrap()];
        let (m, after) = moves_at(&rest[i + word.len()..]);
        out.push_str(&rest[..i]);
        let taken: Vec<&str> = m.iter().rev().step_by(2).filter(|x| x.0.contains('x')).map(target).collect();
        let raw = |x: &(&str, &str)| format!("«{}|{}»", x.0, x.1);
        match (m.len(), after.strip_prefix(", ")) {
            (3.., Some(_)) => out.push_str(if word.starts_with('A') { "A few moves later" } else { "a few moves later" }),
            (2, _) => out.push_str(&format!("{word}{} and the reply {}", raw(&m[0]), raw(&m[1]))),
            _ => out.push_str(&rest[i..rest.len() - after.len()]),
        }
        let next = after.strip_prefix(", ").map(|x| format!(", {}", honest(x, &taken)));
        // The text goes on behind this lead; what was rewritten there holds no other lead before its end.
        if let Some(n) = next {
            return out + &chain_tail(&n);
        }
        rest = after;
    }
    out + rest
}

fn chain_tail(t: &str) -> String {
    match t.find(". ") {
        Some(i) => format!("{}{}", &t[..i + 2], chain(&t[i + 2..])),
        None => t.to_string(),
    }
}

/// "Nxe5 was better. After Nxe5, ..." names two different moves with the same letters.
fn echo(t: &str, v: &Voice, us: Color) -> String {
    for (i, _) in t.match_indices("After «") {
        let (m, after) = moves_at(&t[i + "After ".len()..]);
        let [(san, uci)] = m[..] else { continue };
        let before = &t[..i];
        let twin = before.match_indices(&format!("«{san}|")).any(|(k, x)| !before[k + x.len()..].starts_with(uci.split('|').next().unwrap_or(uci)));
        if twin && san.contains('x') {
            let who = if t.starts_with("It lets ") { us } else { !us };
            return format!("{before}If {}{after}", v.verb(who, "take back", "takes back"));
        }
    }
    t.to_string()
}

const ROLES: [&str; 6] = ["pawn", "knight", "bishop", "rook", "queen", "king"];

/// "attacks your bishop, and that wins a bishop" is "attacks your bishop and wins it".
fn prize(t: &str) -> String {
    let Some((i, len)) = [", winning ", ", and that wins "].iter().filter_map(|x| t.find(x).map(|i| (i, x.len()))).min() else { return t.to_string() };
    let start = t[..i].rfind(". ").map_or(0, |k| k + 2);
    let before = &t[start..i];
    let got = &t[i + len..];
    let Some((role, rest)) = ROLES.iter().find_map(|r| got.strip_prefix(&format!("a {r}")).or_else(|| got.strip_prefix(&format!("the {r}"))).map(|x| (*r, x))) else { return t.to_string() };
    // "takes the knight with a discovered check ..., and that wins a knight"
    if before.contains(&format!("» takes the {role}")) || before.starts_with(&format!("It takes the {role}")) {
        return format!("{}{rest}", &t[..i]);
    }
    if before.ends_with(" falls") {
        let end = got.find('.').unwrap_or(got.len());
        return format!("{}{}", &t[..i], &got[end..]);
    }
    let last = ROLES.iter().filter_map(|r| before.rfind(r).map(|k| (k, *r))).max();
    let what = if before.contains(&format!("{role}s")) {
        "one of them".to_string()
    } else if !before.contains(role) {
        return t.to_string();
    } else if (last.is_some_and(|l| l.1 == role) || before.contains(" pins ") && before.ends_with("to the king")) && !before.contains("forks ") && !before.contains(" at the same time") {
        "it".into()
    } else {
        format!("the {role}")
    };
    format!("{} and wins {what}{rest}", &t[..i])
}

/// "After Qxg7+, Qxg7 takes back." says nothing worth reading.
fn pointed(t: &str) -> String {
    let v: Vec<&str> = t.split_inclusive(". ").filter(|x| !((x.starts_with("After «") || x.contains("few moves later, «")) && x.trim_end().ends_with("» takes back."))).collect();
    v.concat().trim_end().to_string()
}

/// Two texts in a row that name the same piece or move: "... protecting the knight on {f3}. Now Rxf3 takes it for free."
fn merge(texts: &mut Vec<String>, head: &str) {
    let mut k = 0;
    while k + 1 < texts.len() {
        let (a, b) = (texts[k].clone(), texts[k + 1].clone());
        let Some((m, rest)) = b.strip_prefix('«').and_then(|x| x.split_once("» ")).map(|(m, r)| (format!("«{m}»"), r.to_string())) else {
            k += 1;
            continue;
        };
        // "The bishop can just take the queen. Bxf6 takes the queen with just a bishop."
        if let (Some((_, x)), Some(y)) = (a.split_once(" can just take the ").or_else(|| a.split_once(" can take the ")), rest.strip_prefix("takes the ")) {
            let one = |s: &str| s.split([' ', '\u{e001}', '\u{e002}', '\u{e003}', '\u{e004}', '.']).next().unwrap_or("").to_string();
            if one(x) == one(y) {
                texts.remove(k);
                continue;
            }
        }
        if let Some(what) = rest.strip_prefix("takes the ") {
            let (what, how) = what.split_once(", which nothing protects.").map_or((what.trim_end_matches('.').to_string(), "."), |x| (x.0.to_string(), if x.1.is_empty() { " for free." } else { "?" }));
            if how != "?" && a.ends_with(&format!("the {what}.")) {
                texts[k + 1] = format!("Now {m} takes it{how}");
            } else if how == " for free." && a.contains(&format!(" threatening {m},")) {
                texts.remove(k + 1);
                continue;
            }
        } else if let Some(prize) = rest.strip_prefix("wins ") {
            if head.ends_with(prize.trim_end_matches('.')) && a.contains(&m) {
                texts.remove(k + 1);
                continue;
            }
        }
        k += 1;
    }
}

/// One text, ready to be read.
/// `own`: the side whose move it is about, when that goes without saying.
pub fn say(t: &str, v: &Voice, own: Option<Color>) -> String {
    let t = &chain(&t.replace(", which nothing protects. When the trades", ". When the trades"));
    let mut s = prize(&pairs(&owners(t, v, own)));
    if let Some((a, b)) = s.split_once("moves out of the way, and now ") {
        if let Some((x, y)) = b.split_once(" attacks ") {
            s = format!("{a}opens the way for {x} to attack {y}");
        }
    }
    if let Some((a, b)) = s.split_once("» promotes on {").filter(|x| x.0.rsplit('«').next().is_some_and(|m| m.contains('='))) {
        s = format!("{a}» makes a new queen{}", &b[3..]);
    }
    // "threatens to take the c4 bishop and stops the c4 bishop from reaching f7"
    if let Some((a, b)) = s.split_once(" and stops ") {
        if let Some((what, to)) = b.split_once(" from reaching ") {
            let last = what.rsplit(['}', ' ']).next().unwrap_or(what);
            let at = what.find('{').map(|k| &what[k..]);
            if ROLES.contains(&last) && at.is_some_and(|w| a.contains(w)) {
                s = format!("{a} and blocks its path to {to}");
            }
        }
    }
    if let Some((a, b)) = s.split_once(" avoids it. It ") {
        s = if b.contains(" and ") { format!("{a} avoids this. It {b}") } else { format!("{a} avoids this and {b}") };
    }
    for (a, b) in [
        (" avoids it.", " avoids this."), (" with just a ", " for just a "),
        (" cannot ", " can't "), (" does not ", " doesn't "), (" do not ", " don't "), (" is not ", " isn't "), (" are not ", " aren't "),
        ("It is ", "It's "), (", which nothing protects", " for free"),
    ] {
        s = s.replace(a, b);
    }
    if let Some(r) = s.strip_prefix("It lets ") {
        if let Some((who, what)) = r.split_once(" play ") {
            s = format!("{} can play {what}", upper(who));
        }
    }
    s
}

/// Headlines that say no more than that something else was better.
const SOFT: [&str; 27] = [
    "Makes a hard position harder", "Lets the game slip away", "Gives the other side the edge", "Lets the advantage slip", "Gives back part of the advantage", "Gives up some ground",
    "Leaves a weak pawn alone", "Misses a chance to gain time", "Misses a strong threat", "Misses a strong square", "Misses a passed pawn", "Misses the seventh rank", "Misses the open file",
    "Puts off castling", "Puts off development", "Leaves the centre alone", "Leaves the passed pawn alone", "Passes up a good trade", "The king should come closer", "Leaves a square open",
    "Takes away protection", "Opens a line", "Lets go of a pin", "A slow pawn move", "Too passive", "Trades while behind", "Gives away the centre",
];

/// Puts every text of a note into words, and sets apart what the better move does.
pub fn finish(n: &mut Note, v: &Voice, us: Color) {
    // "Loses the queen for two knights" and "takes the queen with just a knight" do not add up.
    if let Some((_, price)) = n.head.split_once(" for ") {
        for t in &mut n.text {
            if let Some((a, b)) = t.split_once(" with just a ") {
                let (what, rest) = b.split_at(b.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(b.len()));
                if price.contains(&format!("two {what}s")) {
                    *t = format!("{a}{rest}");
                }
            }
        }
    }
    // "which takes back on {d4} and attacks ..."
    for t in &mut n.text {
        if let Some((a, b)) = t.split_once(", which takes back on {") {
            if let Some(b) = b.get(3..).filter(|b| b.starts_with(" and ")) {
                *t = format!("{a}, which takes back{b}");
            }
        }
    }
    // What the move played has just taken makes the piece that took it anything but free.
    if n.san.contains('x') {
        let at = n.uci[2..4].to_string();
        for t in &mut n.text {
            let Some((lead, rest)) = t.split_once("» takes the ") else { continue };
            let Some((what, tail)) = rest.split_once(", which nothing protects") else { continue };
            let Some(k) = lead.rfind('«').filter(|_| !what.contains(". ")) else { continue };
            if target(&(("", lead[k + '«'.len_utf8()..].split_once('|').map_or("", |x| x.1)))) == at {
                *t = format!("{lead}» takes the {what}{tail}");
            }
        }
    }
    // "... now Qb3 goes after the pawn. Qb3 wins a pawn within three moves."
    for k in (1..n.text.len()).rev() {
        let twice = n.text[k - 1].split_once(" and now «").and_then(|(_, r)| {
            let (m, r) = r.split_once("» goes after the ")?;
            Some(n.text[k].starts_with(&format!("«{m}» wins a {}", r.trim_end_matches('.'))) && !n.text[k].contains(" for "))
        });
        if twice == Some(true) {
            n.text.remove(k);
        }
    }
    merge(&mut n.text, &n.head);
    for t in &mut n.text {
        *t = echo(t, v, us);
    }
    let bad = matches!(n.class, crate::explain::Class::Inaccuracy | crate::explain::Class::Mistake | crate::explain::Class::Miss | crate::explain::Class::Blunder);
    let name = n.best.as_ref().zip(n.best_uci.as_ref()).filter(|b| *b.1 != n.uci).map(|(s, u)| format!("«{s}|{u}»"));
    if let Some(name) = &name {
        let about = |t: &String| t.strip_prefix(name.as_str()).is_some_and(|r| [" was better", " was a little stronger", " was stronger", " avoids it", " holds out longest", " wins.", " wins. ", " keeps the game going"].iter().any(|l| r.starts_with(l))) || t.starts_with(&format!("Only {name} "));
        if let Some(k) = n.text.iter().position(about) {
            n.better = Some(n.text.remove(k));
        }
        if let Some(t) = &mut n.better {
            if t.contains(" was a little stronger. ") {
                if t.contains("the only move that avoids mate") {
                    *t = format!("{name} held out longer.");
                } else if [" wins ", " winning ", "mate", "takes the queen", "takes the rook"].iter().any(|x| t.contains(x)) {
                    *t = t.replacen(" was a little stronger. ", " was stronger. ", 1);
                }
            }
        }
        if bad && (SOFT.contains(&n.head.as_str()) || n.head == format!("{name} was better")) {
            let lead = format!("{name} was better");
            // The headline names the move; what is left is what it does.
            n.better = n.better.take().and_then(|t| {
                let r = t.strip_prefix(&lead)?.trim_start_matches('.').trim_start().to_string();
                if r.is_empty() { None } else if let Some(r) = r.strip_prefix("It ") { Some(format!("{name} {r}")) } else if let Some(r) = r.strip_prefix("It's ") { Some(format!("{name} is {r}")) } else if let Some(r) = r.strip_prefix("That way ") { Some(format!("After {name}, {r}")) } else {
                    // A sentence of its own.
                    let first = r.split([' ', ',']).next().unwrap_or("");
                    let low = if matches!(first, "The" | "You" | "After" | "On" | "Your") { r[..1].to_lowercase() + &r[1..] } else { r.strip_prefix("Then ").map_or(r.clone(), |x| x.to_string()) };
                    Some(if let Some(x) = r.strip_prefix("After «") { format!("After {name} «{x}") } else if first == "If" { format!("{name} was better. {r}") } else { format!("After {name}, {low}") })
                }
            });
            n.head = lead;
        }
    }
    n.head = say(&n.head, v, Some(us));
    for t in &mut n.text {
        let first = t.split(' ').next().unwrap_or("");
        if matches!(first, "Threatens" | "Takes" | "Forces" | "Wins" | "Attacks" | "Traps" | "Pins" | "Stops" | "Forks" | "Gives" | "Opens") {
            *t = format!("It {}{}", t[..1].to_lowercase(), &t[1..]);
        }
    }
    for t in n.text.iter_mut().chain(n.aside.iter_mut()) {
        *t = say(t, v, Some(us).filter(|_| t.starts_with("It ") && !t.starts_with("It lets ") && !t.starts_with("It doesn't stop")));
    }
    if let Some(t) = &mut n.better {
        *t = say(t, v, Some(us));
        // A long line starts later: the move itself still has to be named.
        if let (Some(name), Some(x)) = (&name, t.strip_prefix("A few moves later, ")) {
            *t = format!("{name} was better: a few moves later, {x}");
        }
    }
    for t in n.text.iter_mut().chain(&mut n.better) {
        *t = pointed(t);
    }
    n.text.retain(|t| !t.is_empty());
    n.better = n.better.take().filter(|t| !t.is_empty());
    n.text.dedup();
    // A knight and a bishop count the same, so say the one the text is about.
    let all = n.text.join(" ");
    for (x, y) in [("knight", "bishop"), ("bishop", "knight")] {
        let said = format!("a {x}");
        if n.head.contains(&said) && !n.head.contains(y) && !all.contains(x) && all.contains(&format!(" {y}")) && all.contains("takes") {
            n.head = n.head.replace(&said, &format!("a {y}"));
            for s in &mut n.shows {
                s.label = s.label.replace(&said, &format!("a {y}"));
                s.end = s.end.replace(&said, &format!("a {y}"));
            }
        }
    }
    for s in &mut n.shows {
        s.label = flat(&say(&s.label, v, None));
        s.end = flat(&say(&s.end, v, None));
        for x in &mut s.steps {
            x.say = say(&x.say, v, None).replace("Is the only move that avoids mate", "The only move that avoids mate");
        }
    }
}

/// Without the marks for squares, where a text is shown as it is.
pub fn flat(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let end = rest[i..].find('}').map_or(rest.len(), |j| i + j);
        let body = &rest[i + 1..end];
        out.push_str(body.split_once(':').map_or(body, |x| x.1));
        rest = rest.get(end + 1..).unwrap_or("");
    }
    out.push_str(rest);
    out
}
