//! Everything the page can ask for: games, live reviews, explanations of any move, practice.
//! The same code runs behind the web server and inside the browser; what differs is in `os`, `Pool`, `Maia` and `Store`.

use crate::{analysis::*, board::*, book, explain::*, game::*, ideas, import, os::{self, Maia, Pool, Store}, review, tactics};
use anyhow::{anyhow, bail, Result};
use futures_util::stream::{FuturesUnordered, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use shakmaty::{Chess, Color, Position};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tokio::sync::broadcast;

pub struct App {
    pub store: Mutex<Store>,
    pub pool: Pool,
    pub maia: Option<Arc<Maia>>,
    pub engine_ok: bool,
    jobs: Mutex<HashMap<i64, Arc<Job>>>,
    seen: Mutex<HashMap<String, Arc<PosData>>>,
    queue: Mutex<Queue>,
}

/// Games waiting to be reviewed while nobody is looking.
#[derive(Default)]
struct Queue {
    waiting: std::collections::VecDeque<i64>,
    now: Option<i64>,
    running: bool,
}

struct Job {
    state: Mutex<JobState>,
    tx: broadcast::Sender<String>,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
struct JobState {
    done: usize,
    total: usize,
    /// Everything sent so far, for someone who joins late.
    notes: Vec<Value>,
    lines: Vec<Value>,
    finished: bool,
    error: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    depth: String,
    data: Vec<PosData>,
    extra: Vec<Extra>,
}

pub type Shared = Arc<App>;

fn color(s: &str) -> Option<Color> {
    match s {
        "w" => Some(Color::White),
        "b" => Some(Color::Black),
        _ => None,
    }
}

impl App {
    pub fn new(store: Store, pool: Pool, maia: Option<Arc<Maia>>, engine_ok: bool) -> App {
        App { store: Mutex::new(store), pool, maia, engine_ok, jobs: Default::default(), seen: Default::default(), queue: Default::default() }
    }
    fn names(&self) -> import::Names {
        let s = self.store.lock().unwrap().setting("prefs").unwrap_or(Value::Null);
        let f = |k: &str| s[k].as_str().unwrap_or_default().trim().to_string();
        import::Names { chesscom: f("chesscom"), lichess: f("lichess") }
    }
    fn remember(&self, p: &Chess, elo: u32, d: PosData) -> Arc<PosData> {
        let a = Arc::new(d);
        let mut g = self.seen.lock().unwrap();
        if g.len() > 6000 {
            g.clear();
        }
        g.insert(format!("{} {}", epd(p), elo / 200), a.clone());
        a
    }
    fn known(&self, p: &Chess, elo: u32) -> Option<Arc<PosData>> {
        self.seen.lock().unwrap().get(&format!("{} {}", epd(p), elo / 200)).cloned()
    }
    /// Data for several positions at once, from memory when possible.
    async fn look_all(&self, ps: &[&Chess], d: Depth, elo: u32, prio: i64) -> Result<Vec<Arc<PosData>>> {
        let jobs: Vec<_> = ps
            .iter()
            .map(|p| match self.known(p, elo) {
                Some(d) => Ok(d),
                None => Err(self.pool.look(prio, self.maia.clone(), (*p).clone(), d, elo, None)),
            })
            .collect();
        let mut out = vec![];
        for (p, j) in ps.iter().zip(jobs) {
            out.push(match j {
                Ok(d) => d,
                Err(f) => self.remember(p, elo, f.await.ok_or_else(|| anyhow!("the engine is not running"))??),
            });
        }
        Ok(out)
    }
    fn needs_engine(&self) -> Result<()> {
        if !self.engine_ok {
            bail!("Stockfish is not installed. Run: kibitz setup");
        }
        Ok(())
    }
}

/// The engine's top lines in readable form.
fn lines_json(p: &Chess, d: &PosData, voice: &Voice) -> Value {
    let us = p.turn();
    let v: Vec<Value> = d
        .lines
        .iter()
        .map(|l| {
            let li = Line::from_uci(p, &l.pv[..l.pv.len().min(8)]);
            let sans: Vec<String> = (0..li.len()).map(|k| san(&li.pos[k], li.mv[k])).collect();
            json!({ "san": sans, "uci": li.mv.iter().map(|m| uci(*m)).collect::<Vec<_>>(), "cp": us.fold_wb(1, -1) * l.score.cp(), "mate": l.score.mate().map(|m| us.fold_wb(1, -1) * m), "depth": l.depth })
        })
        .collect();
    let human: Vec<Value> = d.human.iter().take(5).filter_map(|(u, c)| from_uci(p, u).map(|m| json!({ "san": san(p, m), "uci": u, "p": c }))).collect();
    json!({ "lines": v, "human": human, "threat": threat_json(p, d, voice) })
}

/// The threat in a position as something to play through.
fn threat_json(p: &Chess, d: &PosData, v: &Voice) -> Value {
    let now = d.score().map_or(50.0, |s| 100.0 - s.win());
    match ideas::threat(p, d, now) {
        Some(t) => {
            let tac = tactics::find(&t.line, t.line.len());
            json!({ "fen": fen(&t.line.pos[0]), "steps": steps(&t.line, tac.as_ref(), v, None), "end": outcome(&t.line, v, None, None), "uci": uci(t.line.mv[0]) })
        }
        None => Value::Null,
    }
}

fn full(row: &Row, g: &Game, s: &Saved) -> Value {
    let l = g.line();
    let data: Vec<Option<PosData>> = s.data.iter().cloned().map(Some).collect();
    let bk = book::follow(&l);
    let notes = review::notes(g, &l, &data, &s.extra, color(&row.you), &|i| bk.get(i).cloned().flatten());
    let sum = review::summary(g, &l, &notes, &data, color(&row.you));
    let lines: Vec<Value> = l.pos.iter().zip(&s.data).map(|(p, d)| lines_json(p, d, &Voice { you: color(&row.you) })).collect();
    json!({ "notes": notes, "lines": lines, "summary": sum, "depth": s.depth })
}

fn game_json(row: &Row, g: &Game) -> Value {
    let l = g.line();
    let moves: Vec<Value> = (0..l.len()).map(|k| json!({ "uci": uci(l.mv[k]), "san": san(&l.pos[k], l.mv[k]), "fen": fen(&l.pos[k + 1]) })).collect();
    json!({ "game": row, "start": fen(&l.pos[0]), "moves": moves, "clocks": g.clocks, "spent": spent(g), "book": book::follow(&l) })
}

/// One request of the page, answered the same way everywhere.
pub async fn call(a: &Shared, method: &str, path: &str, query: &HashMap<String, String>, body: Value) -> Result<Value> {
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let id = || parts.get(1).and_then(|x| x.parse::<i64>().ok()).ok_or_else(|| anyhow!("that game is not here any more"));
    let n = |k: &str| query.get(k).and_then(|x| x.parse::<usize>().ok());
    match (method, parts[0], parts.get(2).copied().unwrap_or("")) {
        ("GET", "status", _) => Ok(status(a)),
        ("POST", "prefs", _) => put_prefs(a, body),
        ("GET", "games", _) => Ok(json!(a.store.lock().unwrap().list(n("limit").unwrap_or(60).min(500), n("offset").unwrap_or(0))?)),
        ("POST", "sync", _) => sync(a).await,
        ("POST", "add", _) => add(a, body["text"].as_str().unwrap_or_default()).await,
        ("GET", "game", "") => game(a, id()?).await,
        ("DELETE", "game", "") => remove(a, id()?),
        ("POST", "game", "you") => set_you(a, id()?, body["you"].as_str().unwrap_or_default()).await,
        ("POST", "game", "review") => start(a, id()?, body["depth"].as_str().unwrap_or("normal")),
        ("POST", "explore", _) => explore(a, serde_json::from_value(body)?).await,
        ("POST", "reply", _) => reply(a, serde_json::from_value(body)?).await,
        ("GET", "habits", _) => habits(a).await,
        ("GET", "queue", _) => Ok(queue_state(a)),
        ("POST", "queue", _) => enqueue(a, &body),
        ("GET", "practice", _) => practice(a).await,
        ("POST", "practice", _) => practised(a, body["key"].as_str().unwrap_or_default(), body["ok"].as_bool() == Some(true)),
        _ => bail!("there is nothing here"),
    }
}

fn status(a: &App) -> Value {
    let prefs = a.store.lock().unwrap().setting("prefs").unwrap_or(json!({}));
    json!({ "prefs": prefs, "engine": a.engine_ok, "maia": a.maia.is_some(), "version": env!("CARGO_PKG_VERSION") })
}

fn put_prefs(a: &App, v: Value) -> Result<Value> {
    let mut s = a.store.lock().unwrap();
    let mut cur = s.setting("prefs").unwrap_or(json!({}));
    if let (Some(c), Some(n)) = (cur.as_object_mut(), v.as_object()) {
        for (k, x) in n {
            c.insert(k.clone(), x.clone());
        }
    }
    s.set("prefs", &cur)?;
    Ok(cur)
}

/// Fetch new games for the saved usernames.
async fn sync(a: &Shared) -> Result<Value> {
    let n = a.names();
    let (c, l) = futures_util::join!(
        async { if n.chesscom.is_empty() { Ok(vec![]) } else { import::chesscom(&n.chesscom, 60, &n).await } },
        async { if n.lichess.is_empty() { Ok(vec![]) } else { import::lichess(&n.lichess, 40, &n).await } },
    );
    let mut errors = vec![];
    let mut new = 0;
    let auto = {
        let mut s = a.store.lock().unwrap();
        for r in [c, l] {
            match r {
                Ok(v) => {
                    for (k, r, g) in &v {
                        new += s.add(k, r, g)?.1 as usize;
                    }
                }
                Err(e) if errors.contains(&e.to_string()) => {}
                Err(e) => errors.push(e.to_string()),
            }
        }
        s.setting("prefs").is_some_and(|p| p["auto"].as_bool() == Some(true))
    };
    if auto && new > 0 && a.engine_ok {
        fill(a, new.min(20))?;
    }
    Ok(json!({ "new": new, "errors": errors }))
}

async fn add(a: &App, text: &str) -> Result<Value> {
    // A link to a game that is already here needs no visit to the site.
    if let Some(id) = import::link_key(text).and_then(|k| a.store.lock().unwrap().by_key(&k)) {
        return Ok(json!({ "ids": [id] }));
    }
    match import::read(text, &a.names()).await? {
        import::Input::Position(f) => Ok(json!({ "fen": f })),
        import::Input::Games(v) => {
            let mut s = a.store.lock().unwrap();
            let mut ids = vec![];
            for (k, r, g) in &v {
                ids.push(s.add(k, r, g)?.0);
            }
            Ok(json!({ "ids": ids }))
        }
    }
}

fn load(a: &App, id: i64) -> Result<(Row, Game)> {
    a.store.lock().unwrap().get(id)?.ok_or_else(|| anyhow!("that game is not here any more"))
}

async fn saved(a: &App, id: i64) -> Result<Option<Saved>> {
    Ok(os::analysis(&a.store, id).await?.and_then(|s| serde_json::from_str(&s).ok()))
}

fn avg_elo(g: &Game) -> u32 {
    match (g.elo(true), g.elo(false)) {
        (Some(a), Some(b)) => (a + b) / 2,
        (Some(a), None) | (None, Some(a)) => a,
        _ => 1500,
    }
}

async fn game(a: &App, id: i64) -> Result<Value> {
    let (row, g) = load(a, id)?;
    let mut v = game_json(&row, &g);
    let elo = avg_elo(&g);
    if let Some(s) = saved(a, id).await? {
        for (p, d) in g.line().pos.iter().zip(&s.data) {
            if a.known(p, elo).is_none() {
                a.remember(p, elo, d.clone());
            }
        }
        v["review"] = full(&row, &g, &s);
    }
    v["elo"] = json!(elo);
    Ok(v)
}

async fn set_you(a: &App, id: i64, you: &str) -> Result<Value> {
    a.store.lock().unwrap().set_you(id, if matches!(you, "w" | "b") { you } else { "" })?;
    let (row, g) = load(a, id)?;
    if let Some(s) = saved(a, id).await? {
        a.store.lock().unwrap().set_summary(id, &full(&row, &g, &s)["summary"])?;
    }
    Ok(json!({}))
}

fn remove(a: &App, id: i64) -> Result<Value> {
    if let Some(j) = a.jobs.lock().unwrap().get(&id) {
        j.stop.store(true, Ordering::Relaxed);
    }
    a.store.lock().unwrap().delete(id)?;
    Ok(json!({}))
}

fn start(a: &Shared, id: i64, depth: &str) -> Result<Value> {
    a.needs_engine()?;
    let (row, g) = load(a, id)?;
    if let Some(job) = claim(a, id) {
        let (a, depth) = (a.clone(), depth.to_string());
        os::spawn(move || async move { work(&a, &job, row, g, &depth, 0).await });
    }
    Ok(json!({ "running": true }))
}

/// One review per game at a time.
fn claim(a: &App, id: i64) -> Option<Arc<Job>> {
    let mut jobs = a.jobs.lock().unwrap();
    if jobs.get(&id).is_some_and(|j| !j.state.lock().unwrap().finished) {
        return None;
    }
    jobs.retain(|_, j| !j.state.lock().unwrap().finished);
    let j = Arc::new(Job { state: Default::default(), tx: broadcast::channel(512).0, stop: Arc::new(AtomicBool::new(false)) });
    jobs.insert(id, j.clone());
    Some(j)
}

async fn work(a: &App, job: &Job, row: Row, g: Game, depth: &str, prio: i64) {
    let r = run(a, job, row, g, depth, prio).await;
    let mut st = job.state.lock().unwrap();
    st.finished = true;
    let msg = match r {
        Ok(v) => json!({ "t": "done", "review": v }),
        Err(e) => {
            st.error = Some(e.to_string());
            json!({ "t": "error", "error": e.to_string() })
        }
    };
    // Kept short: whoever joins later asks for the whole review.
    st.notes = vec![];
    st.lines = vec![];
    let _ = job.tx.send(msg.to_string());
}

/// Reviews queued games one after the other.
fn drain(a: &Shared) {
    {
        let mut q = a.queue.lock().unwrap();
        if q.running {
            return;
        }
        q.running = true;
    }
    let a = a.clone();
    os::spawn(move || async move {
        while let Some(id) = next(&a) {
            let depth = a.store.lock().unwrap().setting("prefs").and_then(|p| p["depth"].as_str().map(|s| s.to_string())).unwrap_or("normal".into());
            if let (Ok((row, g)), Ok(None)) = (load(&a, id), saved(&a, id).await) {
                if let Some(job) = claim(&a, id) {
                    work(&a, &job, row, g, &depth, -1).await;
                }
            }
        }
    });
}

fn next(a: &App) -> Option<i64> {
    let mut q = a.queue.lock().unwrap();
    q.now = q.waiting.pop_front();
    q.running = q.now.is_some();
    q.now
}

fn queue_state(a: &App) -> Value {
    let q = a.queue.lock().unwrap();
    json!({ "waiting": q.waiting.len(), "now": q.now })
}

fn enqueue(a: &Shared, e: &Value) -> Result<Value> {
    if e["stop"].as_bool() == Some(true) {
        let now = {
            let mut q = a.queue.lock().unwrap();
            q.waiting.clear();
            q.now
        };
        if let Some(j) = now.and_then(|i| a.jobs.lock().unwrap().get(&i).cloned()) {
            j.stop.store(true, Ordering::Relaxed);
        }
    } else if a.engine_ok {
        fill(a, e["count"].as_u64().unwrap_or(20) as usize)?;
    }
    Ok(queue_state(a))
}

/// Put the latest games of the user that have no review yet in the queue.
fn fill(a: &Shared, n: usize) -> Result<()> {
    let ids: Vec<i64> = a.store.lock().unwrap().list(300, 0)?.into_iter().filter(|r| !r.reviewed && !r.you.is_empty()).take(n).map(|r| r.id).collect();
    {
        let mut q = a.queue.lock().unwrap();
        for i in ids {
            if q.now != Some(i) && !q.waiting.contains(&i) {
                q.waiting.push_back(i);
            }
        }
    }
    drain(a);
    Ok(())
}

async fn run(a: &App, job: &Job, row: Row, g: Game, depth: &str, prio: i64) -> Result<Value> {
    let d = match depth {
        "quick" => Depth::QUICK,
        "deep" => Depth::DEEP,
        _ => Depth::NORMAL,
    };
    let l = g.line();
    let elo = avg_elo(&g);
    let n = l.pos.len();
    job.state.lock().unwrap().total = n;
    // Asked for in order, taken as they come.
    let look = |p: &Chess, d, prio| a.pool.look(prio, a.maia.clone(), p.clone(), d, elo, Some(job.stop.clone()));
    let mut answers: FuturesUnordered<_> = l.pos.iter().enumerate().map(|(i, p)| { let f = look(p, d, prio); async move { (i, f.await) } }).collect();
    let mut data: Vec<Option<PosData>> = vec![None; n];
    let mut said = 0;
    let bk = book::follow(&l);
    while let Some((i, r)) = answers.next().await {
        let Some(r) = r else { continue };
        let r = r?;
        a.remember(&l.pos[i], elo, r.clone());
        data[i] = Some(r);
        let ready = data.iter().take_while(|x| x.is_some()).count();
        let mut st = job.state.lock().unwrap();
        st.done += 1;
        let mut msg = json!({ "t": "progress", "done": st.done, "total": st.total });
        if ready > said + 1 {
            // Notes for the moves whose positions on both sides are known by now.
            let part = review::notes(&g, &l, &data[..ready], &[], color(&row.you), &|i| bk.get(i).cloned().flatten());
            let new: Vec<Value> = part[said..].iter().map(|n| json!(n)).collect();
            let ln: Vec<Value> = (st.lines.len()..ready).map(|k| lines_json(&l.pos[k], data[k].as_ref().unwrap(), &Voice { you: color(&row.you) })).collect();
            msg["from"] = json!(said);
            msg["notes"] = json!(new);
            msg["lines_from"] = json!(st.lines.len());
            msg["lines"] = json!(ln);
            said = part.len();
            st.notes.extend(new);
            st.lines.extend(ln);
        }
        let _ = job.tx.send(msg.to_string());
    }
    if job.stop.load(Ordering::Relaxed) {
        bail!("stopped");
    }
    let data: Vec<PosData> = data.into_iter().map(|x| x.ok_or_else(|| anyhow!("the engine stopped halfway"))).collect::<Result<_>>()?;
    // A second look at the moves that were missed.
    let mut extra = vec![Extra::default(); l.len()];
    let mut answers = FuturesUnordered::new();
    for i in 0..l.len() {
        for path in review::wants(&l, i, &data[i], &data[i + 1]) {
            let f = look(&review::at(&l.pos[i], &path), Depth::QUICK, prio + 1);
            answers.push(async move { (i, path, f.await) });
        }
    }
    while let Some((i, path, r)) = answers.next().await {
        if let Some(Ok(d)) = r {
            extra[i].put(path, d);
        }
    }
    if job.stop.load(Ordering::Relaxed) {
        bail!("stopped");
    }
    let s = Saved { depth: depth.into(), data, extra };
    let v = full(&row, &g, &s);
    a.store.lock().unwrap().save_review(row.id, &serde_json::to_string(&s)?, &v["summary"])?;
    Ok(v)
}

/// What has been said about a running review so far, and the rest as it comes.
pub fn listen(a: &App, id: i64) -> (Vec<String>, Option<broadcast::Receiver<String>>) {
    let Some(j) = a.jobs.lock().unwrap().get(&id).cloned() else { return (vec![json!({ "t": "none" }).to_string()], None) };
    let st = j.state.lock().unwrap();
    if st.finished {
        let v = match &st.error {
            Some(e) => json!({ "t": "error", "error": e }),
            None => json!({ "t": "reload" }),
        };
        return (vec![v.to_string()], None);
    }
    let v = json!({ "t": "progress", "done": st.done, "total": st.total, "from": 0, "notes": st.notes, "lines_from": 0, "lines": st.lines });
    (vec![v.to_string()], Some(j.tx.subscribe()))
}

#[derive(Deserialize)]
struct Explore {
    start: Option<String>,
    moves: Vec<String>,
    you: Option<String>,
    elo: Option<u32>,
}

impl Explore {
    fn line(&self) -> Result<Line> {
        let s = match &self.start {
            Some(f) => parse_fen(f).ok_or_else(|| anyhow!("that position is not legal"))?,
            None => Chess::default(),
        };
        let l = Line::from_uci(&s, &self.moves);
        if l.len() != self.moves.len() {
            bail!("that move is not legal");
        }
        Ok(l)
    }
}

/// Explain the last move of any line, or just look at the position when there is none.
async fn explore(a: &App, e: Explore) -> Result<Value> {
    a.needs_engine()?;
    let l = e.line()?;
    let elo = e.elo.unwrap_or(1500);
    let you = color(e.you.as_deref().unwrap_or(""));
    let v = Voice { you };
    if l.is_empty() {
        let p = &l.pos[0];
        let d = a.look_all(&[p], Depth::NORMAL, elo, 100).await?;
        let sc = d[0].score().map(|s| (p.turn().fold_wb(1, -1) * s.cp(), s.mate().map(|m| p.turn().fold_wb(1, -1) * m), p.turn().fold_wb(s.win(), 100.0 - s.win())));
        return Ok(json!({ "lines": lines_json(p, &d[0], &v), "cp": sc.map(|x| x.0), "mate": sc.and_then(|x| x.1), "win": sc.map(|x| x.2) }));
    }
    let q = l.last();
    let (n, d) = explain(a, &l, elo, you).await?;
    Ok(json!({ "note": n, "fen": fen(q), "lines": lines_json(q, &d, &v) }))
}

/// The note for the last move of a line.
async fn explain(a: &App, l: &Line, elo: u32, you: Option<Color>) -> Result<(Note, Arc<PosData>)> {
    let i = l.len() - 1;
    let (p, q) = (&l.pos[i], &l.pos[i + 1]);
    let d = a.look_all(&[p, q], Depth::NORMAL, elo, 100).await?;
    let mut extra = Extra::default();
    let paths = review::wants(l, i, &d[0], &d[1]);
    let ps: Vec<Chess> = paths.iter().map(|x| review::at(p, x)).collect();
    for (path, r) in paths.into_iter().zip(a.look_all(&ps.iter().collect::<Vec<_>>(), Depth::QUICK, elo, 100).await?) {
        extra.put(path, (*r).clone());
    }
    let before = if i > 0 { a.known(&l.pos[i - 1], elo) } else { None };
    let b = book::follow(l)[i].clone();
    let n = note(&Input { line: l, i, before: before.as_deref(), dp: &d[0], dq: &d[1], extra: &extra, you, elo, book: b.as_deref(), spent: None, clock: None });
    Ok((n, d[1].clone()))
}

/// A move by someone of about this strength, for playing a position out.
async fn reply(a: &App, e: Explore) -> Result<Value> {
    let l = e.line()?;
    let p = l.last();
    if p.legal_moves().is_empty() {
        bail!("there is no move to make");
    }
    let elo = e.elo.unwrap_or(1500);
    let mut pick = None;
    if let Some(m) = &a.maia {
        // People do not always play the most likely move, but the rare ones are mostly noise.
        let all: Vec<_> = m.moves(p, elo).await?.into_iter().take(8).filter(|x| x.1 >= 0.05).collect();
        let mut x = os::random() * all.iter().map(|x| x.1 as f64).sum::<f64>();
        pick = all.iter().find(|m| { x -= m.1 as f64; x <= 0.0 }).or(all.first()).map(|m| m.0);
    }
    let m = match pick {
        Some(m) => m,
        None => {
            let d = a.look_all(&[p], Depth::QUICK, elo, 100).await?;
            d[0].lines.first().and_then(|l| from_uci(p, l.pv.first()?)).unwrap_or(p.legal_moves()[0])
        }
    };
    Ok(json!({ "uci": uci(m) }))
}

/// Reviewed games of the user, with fresh summaries.
async fn mine(a: &App) -> Result<Vec<(Row, Value)>> {
    let rows = a.store.lock().unwrap().reviewed(400)?;
    let mut out = vec![];
    for r in rows {
        let mut sum = r.summary.clone();
        if sum["v"].as_u64() != Some(review::VERSION as u64) {
            let (row, g) = load(a, r.id)?;
            if let Some(s) = saved(a, r.id).await? {
                sum = full(&row, &g, &s)["summary"].clone();
                a.store.lock().unwrap().set_summary(r.id, &sum)?;
            }
        }
        out.push((r, sum));
    }
    Ok(out)
}

async fn habits(a: &App) -> Result<Value> {
    let mut kinds: HashMap<String, Vec<Value>> = HashMap::new();
    let mut games = vec![];
    let (mut slips, mut rushed) = (0, 0);
    for (r, s) in mine(a).await? {
        if r.you.is_empty() {
            continue;
        }
        let w = r.you == "w";
        let me = if w { &s["white"] } else { &s["black"] };
        games.push(json!({ "id": r.id, "played": r.played, "accuracy": me["accuracy"], "elo": if w { r.white_elo } else { r.black_elo }, "won": (r.result == "1-0") == w && r.result != "1/2-1/2", "result": r.result, "counts": me["counts"] }));
        for x in s["lessons"].as_array().into_iter().flatten() {
            if (x["ply"].as_u64().unwrap_or(0) % 2 == 0) != w {
                continue;
            }
            slips += 1;
            rushed += x["rushed"].as_bool().unwrap_or(false) as usize;
            let k = x["kind"].as_str().unwrap_or("other").to_string();
            let mut y = x.clone();
            y["game"] = json!(r.id);
            y["against"] = json!(if w { &r.black } else { &r.white });
            y["you"] = json!(r.you);
            y["played"] = json!(r.played);
            kinds.entry(k).or_default().push(y);
        }
    }
    let mut k: Vec<Value> = kinds.into_iter().map(|(k, v)| json!({ "kind": k, "name": review::lesson_name(&k), "count": v.len(), "loss": v.iter().map(|x| x["loss"].as_f64().unwrap_or(0.0)).sum::<f64>().round(), "examples": v })).collect();
    k.sort_by_key(|x| (-x["count"].as_i64().unwrap_or(0), -x["loss"].as_f64().unwrap_or(0.0) as i64, x["kind"].to_string()));
    Ok(json!({ "games": games, "kinds": k, "slips": slips, "rushed": rushed }))
}

/// Positions from the user's own games where one move was clearly best and they missed it.
async fn practice(a: &App) -> Result<Value> {
    let mut out = vec![];
    for (r, s) in mine(a).await? {
        if r.you.is_empty() {
            continue;
        }
        let g = load(a, r.id)?.1;
        for x in s["lessons"].as_array().into_iter().flatten() {
            let ply = x["ply"].as_u64().unwrap_or(0) as usize;
            if (ply % 2 == 0) != (r.you == "w") || x["gap"].as_f64().unwrap_or(0.0) < 9.0 || x["loss"].as_f64().unwrap_or(0.0) < 10.0 {
                continue;
            }
            let key = format!("{}:{ply}", r.id);
            let (due, step, tries, solved) = a.store.lock().unwrap().practice(&key).unwrap_or((0, 0, 0, 0));
            out.push(json!({ "key": key, "game": r.id, "ply": ply, "start": fen(&g.start()), "moves": &g.moves[..ply], "played": x["san"], "head": x["head"], "kind": x["kind"], "you": r.you, "against": if r.you == "w" { &r.black } else { &r.white }, "when": r.played, "elo": avg_elo(&g), "due": due, "step": step, "tries": tries, "solved": solved }));
        }
    }
    out.sort_by_key(|x| (x["due"].as_i64().unwrap_or(0), -x["when"].as_i64().unwrap_or(0)));
    Ok(json!({ "items": out, "now": os::now() }))
}

fn practised(a: &App, key: &str, ok: bool) -> Result<Value> {
    let mut s = a.store.lock().unwrap();
    let (_, step, tries, solved) = s.practice(key).unwrap_or((0, 0, 0, 0));
    let step = if ok { step + 1 } else { 0 };
    let days = [0, 1, 3, 8, 21, 60, 150][step.clamp(0, 6) as usize];
    let due = os::now() + if ok { days * 86400 - 3600 * 4 } else { 600 };
    s.set_practice(key, due, step, tries + 1, solved + ok as i64)?;
    Ok(json!({ "due": due, "step": step, "days": days }))
}
