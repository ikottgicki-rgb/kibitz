//! Stockfish on this computer: a pool of processes, one thread each, started when needed and stopped when idle.

use crate::{
    analysis::{look, Depth, PosData},
    engine::*,
    os::{wait, Maia},
};
use anyhow::{anyhow, bail, Context, Result};
use shakmaty::Chess;
use std::{
    collections::BinaryHeap,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex,
    },
    time::Duration,
};

pub struct Engine {
    child: Child,
    tx: ChildStdin,
    rx: BufReader<ChildStdout>,
    multipv: usize,
}

impl Engine {
    pub fn start(path: &Path, hash_mb: u32) -> Result<Engine> {
        let mut cmd = Command::new(path);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            unsafe {
                cmd.pre_exec(|| {
                    libc::setpriority(libc::PRIO_PROCESS, 0, 12);
                    #[cfg(target_os = "linux")]
                    libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                    Ok(())
                });
            }
        }
        let mut child = cmd.spawn().with_context(|| format!("starting {}", path.display()))?;
        let tx = child.stdin.take().unwrap();
        let rx = BufReader::new(child.stdout.take().unwrap());
        let mut e = Engine { child, tx, rx, multipv: 1 };
        e.send("uci")?;
        e.until("uciok")?;
        e.send(&format!("setoption name Hash value {hash_mb}"))?;
        e.send("setoption name Threads value 1")?;
        e.ready()?;
        Ok(e)
    }
    fn send(&mut self, s: &str) -> Result<()> {
        writeln!(self.tx, "{s}")?;
        self.tx.flush()?;
        Ok(())
    }
    fn line(&mut self) -> Result<String> {
        let mut s = String::new();
        if self.rx.read_line(&mut s)? == 0 {
            bail!("the engine stopped");
        }
        Ok(s)
    }
    fn until(&mut self, what: &str) -> Result<()> {
        while !self.line()?.starts_with(what) {}
        Ok(())
    }
    fn ready(&mut self) -> Result<()> {
        self.send("isready")?;
        self.until("readyok")
    }
    pub fn search(&mut self, fen: &str, l: &Limits) -> Result<Vec<PvLine>> {
        let mpv = l.multipv.max(1);
        if mpv != self.multipv {
            self.send(&format!("setoption name MultiPV value {mpv}"))?;
            self.multipv = mpv;
        }
        self.send(&format!("position fen {fen}"))?;
        self.send(&l.go())?;
        let mut r = Reader::new(mpv);
        loop {
            let s = self.line()?;
            if s.starts_with("bestmove") {
                return Ok(r.done());
            }
            r.feed(&s);
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.send("quit");
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

type Work = Box<dyn FnOnce(&mut Worker) + Send>;

struct Job {
    prio: i64,
    seq: u64,
    run: Work,
}
impl PartialEq for Job {
    fn eq(&self, o: &Job) -> bool {
        self.seq == o.seq
    }
}
impl Eq for Job {}
impl PartialOrd for Job {
    fn partial_cmp(&self, o: &Job) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Job {
    fn cmp(&self, o: &Job) -> std::cmp::Ordering {
        (self.prio, std::cmp::Reverse(self.seq)).cmp(&(o.prio, std::cmp::Reverse(o.seq)))
    }
}

pub struct Worker {
    path: PathBuf,
    engine: Option<Engine>,
}

impl Worker {
    /// Async only in name: on this side the thread waits for its own engine.
    pub async fn search(&mut self, fen: &str, l: &Limits) -> Result<Vec<PvLine>> {
        for attempt in 0..2 {
            if self.engine.is_none() {
                self.engine = Some(Engine::start(&self.path, 32)?);
            }
            match self.engine.as_mut().unwrap().search(fen, l) {
                Ok(v) => return Ok(v),
                Err(e) => {
                    self.engine = None;
                    if attempt == 1 {
                        return Err(e);
                    }
                }
            }
        }
        Err(anyhow!("no engine"))
    }
}

struct Queue {
    jobs: Mutex<(BinaryHeap<Job>, u64)>,
    bell: Condvar,
}

#[derive(Clone)]
pub struct Pool {
    q: Arc<Queue>,
}

impl Pool {
    pub fn new(path: PathBuf, size: usize) -> Pool {
        let q = Arc::new(Queue { jobs: Mutex::new((BinaryHeap::new(), 0)), bell: Condvar::new() });
        for _ in 0..size {
            let q = q.clone();
            let path = path.clone();
            std::thread::spawn(move || {
                let mut w = Worker { path, engine: None };
                loop {
                    let job = {
                        let mut g = q.jobs.lock().unwrap();
                        loop {
                            if let Some(j) = g.0.pop() {
                                break j;
                            }
                            if w.engine.is_some() {
                                let (g2, t) = q.bell.wait_timeout(g, Duration::from_secs(45)).unwrap();
                                g = g2;
                                if t.timed_out() && g.0.is_empty() {
                                    w.engine = None;
                                }
                            } else {
                                g = q.bell.wait(g).unwrap();
                            }
                        }
                    };
                    (job.run)(&mut w);
                }
            });
        }
        Pool { q }
    }
    pub fn submit(&self, prio: i64, f: impl FnOnce(&mut Worker) + Send + 'static) {
        let mut g = self.q.jobs.lock().unwrap();
        g.1 += 1;
        let seq = g.1;
        g.0.push(Job { prio, seq, run: Box::new(f) });
        self.q.bell.notify_one();
    }
    /// Look at a position when a worker is free. The place in the queue is taken right away, not when the answer is awaited.
    /// Nothing comes back when `stop` was set before the turn came.
    pub fn look(&self, prio: i64, maia: Option<Arc<Maia>>, p: Chess, d: Depth, elo: u32, stop: Option<Arc<AtomicBool>>) -> impl Future<Output = Option<Result<PosData>>> + use<> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.submit(prio, move |w| {
            if !stop.is_some_and(|s| s.load(Ordering::Relaxed)) {
                let _ = tx.send(wait(look(w, maia.as_deref(), &p, d, elo)));
            }
        });
        async move { rx.await.ok() }
    }
}
