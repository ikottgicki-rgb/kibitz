//! The same app inside a web page. Stockfish, Maia, the games and the network are on the page's side
//! (`browser/js/brain.js`), reached through the functions of `host`.

mod store;

pub use store::Store;

use crate::{
    analysis::{look, Depth, PosData},
    app,
    engine::{Limits, PvLine, Reader},
    maia,
};
use anyhow::{anyhow, Result};
use serde_json::Value;
use shakmaty::{Chess, Move};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tokio::sync::{broadcast::error::RecvError, oneshot};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// One search by engine `slot`; gives back the engine's `info` lines.
    #[wasm_bindgen(js_namespace = host, catch)]
    async fn search(slot: usize, fen: &str, go: &str, multipv: usize) -> Result<JsValue, JsValue>;
    /// The network's answer, or nothing when it could not be had.
    #[wasm_bindgen(js_namespace = host, catch)]
    async fn maia(board: Vec<f32>, elo: f32) -> Result<JsValue, JsValue>;
    /// The status and the text of a page.
    #[wasm_bindgen(js_namespace = host, js_name = fetch, catch)]
    async fn load(url: &str, accept: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = host, catch)]
    async fn read(table: &str, key: &str) -> Result<JsValue, JsValue>;
    /// Keep something, or forget it when there is no value.
    #[wasm_bindgen(js_namespace = host)]
    fn write(table: &str, key: &str, value: Option<String>);
    /// The app broke and cannot go on.
    #[wasm_bindgen(js_namespace = host)]
    fn broke(why: &str);
}

fn said(e: JsValue) -> anyhow::Error {
    let s = e.as_string().or_else(|| js_sys::Reflect::get(&e, &"message".into()).ok()?.as_string());
    anyhow!(s.unwrap_or("something broke in the browser".into()))
}

pub fn main() {
    std::panic::set_hook(Box::new(|p| broke(&p.to_string())));
}

pub fn spawn<F: Future<Output = ()> + 'static>(f: impl FnOnce() -> F) {
    wasm_bindgen_futures::spawn_local(f());
}

pub fn now() -> i64 {
    (js_sys::Date::now() / 1000.0) as i64
}

pub fn random() -> f64 {
    js_sys::Math::random()
}

pub async fn analysis(_: &Mutex<Store>, id: i64) -> Result<Option<String>> {
    Ok(read("analyses", &id.to_string()).await.map_err(said)?.as_string())
}

pub async fn fetch(url: &str, accept: &str) -> Result<String> {
    let r = load(url, accept).await.map_err(said)?;
    let at = |k: &str| js_sys::Reflect::get(&r, &k.into()).unwrap_or(JsValue::UNDEFINED);
    match at("status").as_f64().unwrap_or(0.0) as u16 {
        200 => Ok(at("text").as_string().unwrap_or_default()),
        c => crate::import::refused(c),
    }
}

pub struct Maia;

impl Maia {
    /// Nothing when Maia could not be loaded: reviews do without it then.
    pub async fn moves(&self, p: &Chess, elo: u32) -> Result<Vec<(Move, f32)>> {
        let r = maia(maia::encode(p), maia::strength(elo)).await.map_err(said)?;
        if r.is_null() || r.is_undefined() {
            return Ok(vec![]);
        }
        let v = js_sys::Float32Array::new(&r).to_vec();
        Ok(maia::decode(p, |i| v[i]))
    }
}

/// One engine, held until dropped.
pub struct Worker {
    slot: usize,
    pool: Pool,
}

impl Worker {
    pub async fn search(&mut self, fen: &str, l: &Limits) -> Result<Vec<PvLine>> {
        let s = search(self.slot, fen, &l.go(), l.multipv.max(1)).await.map_err(said)?;
        let mut r = Reader::new(l.multipv);
        s.as_string().unwrap_or_default().lines().for_each(|x| r.feed(x));
        Ok(r.done())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.pool.free(self.slot);
    }
}

#[derive(Default)]
struct Line {
    idle: Vec<usize>,
    /// Who waits for an engine, the most urgent first.
    waiting: BTreeMap<(i64, u64), oneshot::Sender<Worker>>,
    count: u64,
}

#[derive(Clone)]
pub struct Pool(Rc<RefCell<Line>>);

impl Pool {
    fn new(size: usize) -> Pool {
        Pool(Rc::new(RefCell::new(Line { idle: (0..size).rev().collect(), ..Default::default() })))
    }
    fn free(&self, slot: usize) {
        loop {
            let next = self.0.borrow_mut().waiting.pop_first();
            match next {
                Some((_, w)) if w.is_closed() => {}
                Some((_, w)) => return drop(w.send(Worker { slot, pool: self.clone() })),
                None => return self.0.borrow_mut().idle.push(slot),
            }
        }
    }
    /// Look at a position when an engine is free. The place in the queue is taken right away, not when the answer is awaited.
    /// Nothing comes back when `stop` was set before the turn came.
    pub fn look(&self, prio: i64, maia: Option<Arc<Maia>>, p: Chess, d: Depth, elo: u32, stop: Option<Arc<AtomicBool>>) -> impl Future<Output = Option<Result<PosData>>> + use<> {
        let (tx, rx) = oneshot::channel();
        let idle = {
            let mut l = self.0.borrow_mut();
            l.count += 1;
            let at = (-prio, l.count);
            l.waiting.insert(at, tx);
            l.idle.pop()
        };
        if let Some(s) = idle {
            self.free(s);
        }
        async move {
            let mut w = rx.await.ok()?;
            if stop.is_some_and(|s| s.load(Ordering::Relaxed)) {
                return None;
            }
            Some(look(&mut w, maia.as_deref(), &p, d, elo).await)
        }
    }
}

/// The app as the page's worker sees it.
#[wasm_bindgen]
pub struct Brain(app::Shared);

#[wasm_bindgen]
impl Brain {
    /// `kept` is what was written before: `[table, key, value]` each.
    #[wasm_bindgen(constructor)]
    pub fn new(kept: &str, engines: usize) -> Result<Brain, String> {
        let mut s = Store::default();
        for (t, k, v) in serde_json::from_str::<Vec<(String, String, String)>>(kept).map_err(|e| e.to_string())? {
            s.put(&t, &k, Some(&v));
        }
        #[allow(clippy::arc_with_non_send_sync)]
        Ok(Brain(Arc::new(app::App::new(s, Pool::new(engines), Some(Arc::new(Maia)), true))))
    }
    /// Something another tab wrote.
    pub fn heard(&self, table: &str, key: &str, value: Option<String>) {
        self.0.store.lock().unwrap().put(table, key, value.as_deref());
    }
    pub async fn call(&self, method: String, path: String, body: Option<String>) -> Result<String, String> {
        let (path, q) = path.split_once('?').unwrap_or((&path, ""));
        let q = q.split('&').filter_map(|x| x.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let b = body.and_then(|b| serde_json::from_str(&b).ok()).unwrap_or(Value::Null);
        app::call(&self.0, &method, path, &q, b).await.map(|v| v.to_string()).map_err(|e| e.to_string())
    }
    /// Tells `say` how a review goes, until it ends or `say` answers `false`.
    pub async fn listen(&self, id: i32, say: js_sys::Function) {
        let tell = |s: &str| say.call1(&JsValue::NULL, &s.into()).is_ok_and(|x| x != JsValue::FALSE);
        let (first, rx) = app::listen(&self.0, id as i64);
        if !first.iter().all(|s| tell(s)) {
            return;
        }
        let Some(mut rx) = rx else { return };
        loop {
            match rx.recv().await {
                Ok(s) => {
                    if !tell(&s) {
                        return;
                    }
                }
                Err(RecvError::Lagged(_)) => {
                    tell(r#"{"t":"reload"}"#);
                }
                Err(RecvError::Closed) => return,
            }
        }
    }
}
