//! Getting games in: chess.com, Lichess, links and pasted PGN.

use crate::{board::*, book, game::*, os::fetch};
use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;

/// What a site's refusal means.
pub fn refused(code: u16) -> Result<String> {
    match code {
        404 => bail!("not found"),
        429 => bail!("the site asks to slow down, try again in a minute"),
        c => bail!("the site answered with error {c}"),
    }
}

fn unix(date: &str, time: &str) -> i64 {
    // Days from civil date, Howard Hinnant's method.
    let d: Vec<i64> = date.split(['.', '-']).filter_map(|x| x.parse().ok()).collect();
    let t: Vec<i64> = time.split(':').filter_map(|x| x.parse().ok()).collect();
    if d.len() < 3 {
        return 0;
    }
    let (y, m, dd) = (if d[1] <= 2 { d[0] - 1 } else { d[0] }, d[1], d[2]);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + dd - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    days * 86400 + t.first().unwrap_or(&0) * 3600 + t.get(1).unwrap_or(&0) * 60 + t.get(2).unwrap_or(&0)
}

pub struct Names {
    pub chesscom: String,
    pub lichess: String,
}

fn you(g: &Game, site: &str, n: &Names) -> &'static str {
    let mine: Vec<&str> = match site {
        "chess.com" => vec![&n.chesscom],
        "lichess" => vec![&n.lichess],
        _ => vec![&n.chesscom, &n.lichess],
    };
    let is = |x: &str| mine.iter().any(|m| !m.is_empty() && m.eq_ignore_ascii_case(x));
    if is(g.tag("White")) {
        "w"
    } else if is(g.tag("Black")) {
        "b"
    } else {
        ""
    }
}

fn ending(g: &Game) -> String {
    let t = g.tag("Termination").to_lowercase();
    let l = g.line();
    use shakmaty::Position;
    if l.last().is_checkmate() {
        return "checkmate".into();
    }
    for (a, b) in [
        ("resign", "resignation"),
        ("on time", "time"),
        ("time forfeit", "time"),
        ("abandon", "abandoned"),
        ("stalemate", "stalemate"),
        ("repetition", "repetition"),
        ("insufficient", "not enough material"),
        ("agreement", "agreement"),
        ("50", "50-move rule"),
    ] {
        if t.contains(a) {
            return b.into();
        }
    }
    if g.tag("Result") == "1/2-1/2" { "draw".into() } else if t == "normal" { "resignation".into() } else { String::new() }
}

pub fn describe(g: &Game, site: &str, url: &str, names: &Names) -> Row {
    let l = g.line();
    let (eco, opening) = book::opening(&l).unwrap_or((g.tag("ECO").into(), String::new()));
    let date = [g.tag("UTCDate"), g.tag("Date")].into_iter().find(|x| !x.is_empty() && !x.starts_with('?')).unwrap_or("").to_string();
    let time = [g.tag("UTCTime"), g.tag("StartTime")].into_iter().find(|x| !x.is_empty()).unwrap_or("").to_string();
    let name = |s: &str, alt: &str| if s.is_empty() || s == "?" { alt.to_string() } else { s.to_string() };
    Row {
        id: 0,
        source: site.into(),
        url: url.into(),
        white: name(g.tag("White"), "White"),
        black: name(g.tag("Black"), "Black"),
        white_elo: g.elo(true),
        black_elo: g.elo(false),
        result: g.tag("Result").into(),
        ending: ending(g),
        tc: g.tag("TimeControl").into(),
        played: unix(&date, &time),
        eco,
        opening,
        plies: g.moves.len(),
        you: you(g, site, names).into(),
        reviewed: false,
        summary: Value::Null,
    }
}

fn key(site: &str, url: &str, g: &Game) -> String {
    if url.is_empty() {
        format!("pgn:{}:{}:{}:{}", g.tag("White"), g.tag("Black"), g.tag("Date"), g.moves.join(""))
    } else {
        format!("{site}:{}", url.trim_end_matches('/').rsplit('/').next().unwrap_or(url))
    }
}

pub type Found = (String, Row, Game);

fn pack(g: Game, site: &str, url: &str, n: &Names) -> Found {
    (key(site, url, &g), describe(&g, site, url, n), g)
}

/// Where chess.com keeps the months a player has games in, the latest first.
async fn months(user: &str) -> Result<Vec<String>> {
    let u = user.trim().to_lowercase();
    if u.is_empty() || !u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        bail!("that is not a chess.com username");
    }
    let a: Value = serde_json::from_str(&fetch(&format!("https://api.chess.com/pub/player/{u}/games/archives"), "application/json").await.map_err(|e| if e.to_string() == "not found" { anyhow!("chess.com has no player called {user}") } else { e })?)?;
    Ok(a["archives"].as_array().into_iter().flatten().rev().take(12).filter_map(|m| m.as_str().map(|s| s.to_string())).collect())
}

/// One game of such a month.
fn from_month(g: &Value, n: &Names) -> Option<Found> {
    let mut p = g["pgn"].as_str().and_then(|s| parse_pgn(s).ok()).filter(|p| p.moves.len() >= 2 && g["rules"].as_str() == Some("chess"))?;
    for (side, tag) in [("white", "WhiteAccuracy"), ("black", "BlackAccuracy")] {
        if let Some(x) = g["accuracies"][side].as_f64() {
            p.tags.insert(tag.into(), format!("{x:.1}"));
        }
    }
    let mut f = pack(p, "chess.com", g["url"].as_str().unwrap_or_default(), n);
    if let Some(t) = g["end_time"].as_i64() {
        f.1.played = t;
    }
    Some(f)
}

/// The latest games of a chess.com player.
pub async fn chesscom(user: &str, want: usize, n: &Names) -> Result<Vec<Found>> {
    let mut out = vec![];
    for m in months(user).await? {
        let v: Value = serde_json::from_str(&fetch(&m, "application/json").await?)?;
        out.extend(v["games"].as_array().into_iter().flatten().rev().filter_map(|g| from_month(g, n)).take(want - out.len()));
        if out.len() >= want {
            break;
        }
    }
    Ok(out)
}

pub async fn lichess(user: &str, want: usize, n: &Names) -> Result<Vec<Found>> {
    let u = user.trim();
    if u.is_empty() || !u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        bail!("that is not a Lichess username");
    }
    let s = fetch(&format!("https://lichess.org/api/games/user/{u}?max={want}&clocks=true&opening=true&perfType=ultraBullet,bullet,blitz,rapid,classical,correspondence"), "application/x-chess-pgn")
        .await
        .map_err(|e| if e.to_string() == "not found" { anyhow!("Lichess has no player called {user}") } else { e })?;
    Ok(split_pgn(&s).iter().filter_map(|x| parse_pgn(x).ok()).filter(|g| g.moves.len() >= 2).map(|g| { let u = g.tag("Site").to_string(); pack(g, "lichess", &u, n) }).collect())
}

fn chesscom_id(url: &str) -> Option<String> {
    let id: String = url.split('?').next()?.trim_end_matches('/').rsplit('/').next()?.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!id.is_empty()).then_some(id)
}

fn lichess_id(url: &str) -> Option<String> {
    let id: String = url.split("lichess.org/").nth(1)?.trim_start_matches("game/").chars().take_while(|c| c.is_ascii_alphanumeric()).take(8).collect();
    (id.len() == 8).then_some(id)
}

fn is_link(t: &str) -> bool {
    !t.contains(char::is_whitespace) && (t.contains("chess.com/") || t.contains("lichess.org/"))
}

/// What a game is filed under when all there is is a link to it.
pub fn link_key(text: &str) -> Option<String> {
    let t = Some(text.trim()).filter(|t| is_link(t))?;
    if t.contains("lichess.org/") { lichess_id(t).map(|i| format!("lichess:{i}")) } else { chesscom_id(t).map(|i| format!("chess.com:{i}")) }
}

/// chess.com shows single games to its own pages only, so in a browser the link has to be to one of the user's games.
#[cfg(target_arch = "wasm32")]
async fn chesscom_link(url: &str, n: &Names) -> Result<Vec<Found>> {
    let id = chesscom_id(url).context("no game number in that chess.com link")?;
    if n.chesscom.is_empty() {
        bail!("chess.com does not let a web page open a game by its link. Paste its PGN, or enter your username and pick it from the list");
    }
    for m in months(&n.chesscom).await? {
        let v: Value = serde_json::from_str(&fetch(&m, "application/json").await?)?;
        if let Some(f) = v["games"].as_array().into_iter().flatten().find(|g| g["url"].as_str().is_some_and(|u| u.ends_with(&format!("/{id}")))).and_then(|g| from_month(g, n)) {
            return Ok(vec![f]);
        }
    }
    bail!("that is not one of {}'s games of the last months, and chess.com does not let a web page open others by their link. Paste its PGN instead", n.chesscom)
}

#[cfg(not(target_arch = "wasm32"))]
async fn chesscom_link(url: &str, n: &Names) -> Result<Vec<Found>> {
    let id = chesscom_id(url).context("no game number in that chess.com link")?;
    // Live and daily games are numbered separately, so a link that says which it is gets only that one.
    let kinds: &[&str] = if url.contains("/daily/") || url.contains("/daily-") { &["daily"] } else if url.contains("/live/") { &["live"] } else { &["live", "daily"] };
    let mut last = anyhow!("not found");
    for k in kinds {
        match fetch(&format!("https://www.chess.com/callback/{k}/game/{id}"), "application/json").await {
            Ok(s) => {
                let v: Value = serde_json::from_str(&s).context("chess.com sent something unexpected")?;
                let g = &v["game"];
                if g["isFinished"].as_bool() == Some(false) {
                    bail!("that game is still being played");
                }
                let mut out = Game::default();
                for (k, x) in g["pgnHeaders"].as_object().into_iter().flatten() {
                    out.tags.insert(k.clone(), x.as_str().map(|s| s.to_string()).unwrap_or(x.to_string()));
                }
                if let Some(f) = out.tags.get("FEN").cloned().filter(|f| !f.is_empty()) {
                    out.fen = Some(f);
                }
                let mv = decode_tcn(g["moveList"].as_str().unwrap_or_default());
                let l = Line::from_uci(&out.start(), &mv);
                if l.len() != mv.len() || l.is_empty() {
                    bail!("could not read the moves of that game");
                }
                out.moves = l.mv.iter().map(|m| uci(*m)).collect();
                if let Some(t) = g["moveTimestamps"].as_str() {
                    let c: Vec<Option<f32>> = t.split(',').map(|x| x.parse::<f32>().ok().map(|d| d / 10.0)).collect();
                    if c.len() >= out.moves.len() {
                        out.clocks = c[..out.moves.len()].to_vec();
                    }
                }
                if let (Some(b), true) = (g["baseTime1"].as_f64(), !out.tags.contains_key("TimeControl")) {
                    out.tags.insert("TimeControl".into(), format!("{}+{}", b / 10.0, g["timeIncrement1"].as_f64().unwrap_or(0.0) / 10.0));
                }
                if let Some(m) = g["resultMessage"].as_str() {
                    out.tags.insert("Termination".into(), m.into());
                }
                let mut f = pack(out, "chess.com", &format!("https://www.chess.com/game/{k}/{id}"), n);
                if let Some(t) = g["endTime"].as_i64() {
                    f.1.played = t;
                }
                return Ok(vec![f]);
            }
            Err(e) if e.to_string() == "not found" => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(if last.to_string() == "not found" { anyhow!("chess.com does not have that game") } else { last })
}

async fn lichess_link(url: &str, n: &Names) -> Result<Vec<Found>> {
    let id = lichess_id(url).context("no game in that Lichess link")?;
    let s = fetch(&format!("https://lichess.org/game/export/{id}?clocks=true&evals=false"), "application/x-chess-pgn").await.map_err(|e| if e.to_string() == "not found" { anyhow!("Lichess does not have that game") } else { e })?;
    let g = parse_pgn(&s).map_err(|e| anyhow!(e))?;
    Ok(vec![pack(g, "lichess", &format!("https://lichess.org/{id}"), n)])
}

pub enum Input {
    Games(Vec<Found>),
    Position(String),
}

/// Whatever was pasted: a link, one or more games, or a position.
pub async fn read(text: &str, n: &Names) -> Result<Input> {
    let t = text.trim();
    if t.is_empty() {
        bail!("nothing to read");
    }
    if is_link(t) {
        return Ok(Input::Games(if t.contains("lichess.org/") { lichess_link(t, n).await? } else { chesscom_link(t, n).await? }));
    }
    if t.lines().count() == 1 && t.matches('/').count() == 7 {
        let full = if t.split_whitespace().count() == 1 { format!("{t} w - - 0 1") } else { t.to_string() };
        if let Some(p) = parse_fen(&full) {
            return Ok(Input::Position(fen(&p)));
        }
        bail!("that position is not legal");
    }
    let mut out = vec![];
    let mut err = None;
    for s in split_pgn(t) {
        match parse_pgn(&s) {
            Ok(g) => {
                let site = g.tag("Site").to_string();
                let link = g.tag("Link").to_string();
                let (src, url) = if link.contains("chess.com") { ("chess.com", link) } else if site.contains("lichess.org/") { ("lichess", site) } else { ("pgn", String::new()) };
                out.push(pack(g, src, &url, n));
            }
            Err(e) => err = Some(e),
        }
    }
    if out.is_empty() {
        bail!(err.unwrap_or("no moves found in that text".into()));
    }
    Ok(Input::Games(out))
}
