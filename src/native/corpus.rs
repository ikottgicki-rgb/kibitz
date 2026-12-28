//! A set of analysed games on disk, for working on the explanations.

use crate::{analysis::*, board::*, game::*, os::{wait, Maia, Pool}};
use std::sync::{mpsc, Arc};

pub fn build(pgn: &str, out: &str, n: usize, pool: &Pool, maia: Option<Arc<Maia>>) {
    std::fs::create_dir_all(out).unwrap();
    let txt = std::fs::read_to_string(pgn).unwrap();
    let mut picked = vec![];
    // Spread over ratings from 600 to 2200, no bullet, a decent length.
    let mut per: std::collections::HashMap<u32, usize> = Default::default();
    for s in split_pgn(&txt) {
        if picked.len() >= n {
            break;
        }
        let Ok(g) = parse_pgn(&s) else { continue };
        let Some(e) = g.elo(true) else { continue };
        if !g.tag("Keep").is_empty() {
            picked.push(g);
            continue;
        }
        let tc = g.tag("TimeControl");
        if tc.split('+').next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(0) < 180 || g.moves.len() < 30 || g.moves.len() > 110 || !(600..2200).contains(&e) {
            continue;
        }
        let k = per.entry(e / 200).or_default();
        if *k * 8 >= n + 7 {
            continue;
        }
        *k += 1;
        picked.push(g);
    }
    let t = std::time::Instant::now();
    let (tx, rx) = mpsc::channel();
    let mut total = 0;
    for (gi, g) in picked.iter().enumerate() {
        let elo = (g.elo(true).unwrap() + g.elo(false).unwrap_or(1500)) / 2;
        for (i, p) in g.line().pos.into_iter().enumerate() {
            let (tx, maia) = (tx.clone(), maia.clone());
            total += 1;
            pool.submit(-(total as i64), move |w| {
                let _ = tx.send((gi, i, wait(look(w, maia.as_deref(), &p, Depth::NORMAL, elo))));
            });
        }
    }
    drop(tx);
    let mut data: Vec<Vec<Option<PosData>>> = picked.iter().map(|g| vec![None; g.moves.len() + 1]).collect();
    let mut done = 0;
    for (gi, i, r) in rx {
        data[gi][i] = Some(r.unwrap());
        done += 1;
        if data[gi].iter().all(|x| x.is_some()) {
            let v: Vec<PosData> = data[gi].iter().map(|x| x.clone().unwrap()).collect();
            std::fs::write(format!("{out}/{gi:03}.json"), serde_json::to_string(&(&picked[gi], v)).unwrap()).unwrap();
            println!("game {gi} done, {done}/{total} positions, {:.0?}", t.elapsed());
        }
    }
}

pub fn load(path: &str) -> (Game, Vec<PosData>) {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Second look: the position after the better move, wherever one was missed.
pub fn extras(dir: &str, pool: &Pool, maia: Option<Arc<Maia>>) {
    use crate::explain::Extra;
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.to_string_lossy().ends_with(".json") && !p.to_string_lossy().contains("extra")).collect();
    files.sort();
    let (tx, rx) = mpsc::channel();
    let mut out: Vec<Vec<Extra>> = vec![];
    let mut names = vec![];
    for f in files {
        let e = f.with_extension("extra.json");
        if e.exists() {
            continue;
        }
        let (g, d) = load(f.to_str().unwrap());
        let l = g.line();
        let gi = out.len();
        out.push(vec![Extra::default(); l.len()]);
        names.push(e);
        let elo = (g.elo(true).unwrap_or(1500) + g.elo(false).unwrap_or(1500)) / 2;
        for i in 0..l.len() {
            for path in crate::review::wants(&l, i, &d[i], &d[i + 1]) {
                let (tx, maia, q) = (tx.clone(), maia.clone(), crate::review::at(&l.pos[i], &path));
                pool.submit(0, move |w| {
                    let _ = tx.send((gi, i, wait(look(w, maia.as_deref(), &q, Depth::QUICK, elo)), path));
                });
            }
        }
    }
    drop(tx);
    let mut n = 0;
    for (g, i, r, path) in rx {
        out[g][i].put(path, r.unwrap());
        n += 1;
    }
    for (o, f) in out.iter().zip(&names) {
        std::fs::write(f, serde_json::to_string(o).unwrap()).unwrap();
    }
    println!("{n} positions");
}

pub fn load_extra(path: &str) -> Vec<crate::explain::Extra> {
    std::fs::read_to_string(path.replace(".json", ".extra.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// How often a bad move gets a real reason, over a folder of games.
pub fn audit(dir: &str, show: Option<&str>) {
    use crate::explain::Class;
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path().to_string_lossy().to_string()).filter(|p| p.ends_with(".json") && !p.contains("extra")).collect();
    files.sort();
    let mut heads: std::collections::BTreeMap<String, usize> = Default::default();
    let mut class: std::collections::BTreeMap<Class, usize> = Default::default();
    let (mut bad, mut weak, mut nobest, mut good, mut mute) = (0, 0, 0, 0, 0);
    for f in files {
        let (g, d) = load(&f);
        let l = g.line();
        let d: Vec<_> = d.into_iter().map(Some).collect();
        let n = crate::review::notes(&g, &l, &d, &load_extra(&f), None, &|_| None);
        for x in &n {
            *class.entry(x.class).or_default() += 1;
            // Good moves that nothing is said about.
            if !crate::review::is_bad(x.class) {
                good += 1;
                mute += x.text.is_empty() as usize;
                if show == Some("mute") && x.text.is_empty() {
                    println!("{} {} {:?} {}", f.rsplit('/').next().unwrap(), x.san, x.class, fen(&l.pos[x.ply]));
                }
            }
            if !matches!(x.class, Class::Inaccuracy | Class::Mistake | Class::Miss | Class::Blunder) {
                continue;
            }
            bad += 1;
            *heads.entry(x.head.clone()).or_default() += 1;
            let w = x.tags.contains(&"positional".to_string());
            let nb = x.head.ends_with("was better") && x.better.is_none() || x.better.as_ref().is_some_and(|t| t.ends_with("was better."));
            weak += w as usize;
            nobest += nb as usize;
            if (show == Some("weak") && w) || (show == Some("nobest") && nb) || show == Some(x.head.as_str()) {
                println!("\n{} {} {:?} -{:.0}\n  {}", f.rsplit('/').next().unwrap(), x.san, x.class, x.loss, fen(&l.pos[x.ply]));
                for t in &x.text {
                    println!("  {t}");
                }
                for s in &x.shows {
                    println!("  > {}: {} => {}", s.label, s.steps.iter().map(|x| x.san.clone()).collect::<Vec<_>>().join(" "), s.end);
                }
            }
        }
    }
    if show.is_none() {
        println!("{class:?}\nbad {bad}, no concrete reason {weak}, better move unexplained {nobest}\ngood {good}, nothing to say about {mute}");
        let mut h: Vec<_> = heads.into_iter().collect();
        h.sort_by_key(|x| -(x.1 as i64));
        for (k, n) in h.iter().take(45) {
            println!("{n:>5} {k}");
        }
    }
}
