//! The things that are done differently on a computer and in a browser. `browser/mod.rs` is the other half.

use anyhow::{anyhow, Result};
use std::{
    pin::pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Wake, Waker},
    thread::Thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

mod bench;
mod cli;
pub mod corpus;
mod maia;
mod pool;
mod server;
mod setup;
mod store;

pub use cli::main;
pub use maia::Maia;
pub use pool::{Pool, Worker};
pub use store::Store;

struct Bell(Thread);
impl Wake for Bell {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Run something to its end on this thread.
pub fn wait<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let w = Waker::from(Arc::new(Bell(std::thread::current())));
    let mut c = Context::from_waker(&w);
    loop {
        if let Poll::Ready(x) = f.as_mut().poll(&mut c) {
            return x;
        }
        std::thread::park();
    }
}

/// Run something on its own.
pub fn spawn<F: Future<Output = ()>>(f: impl FnOnce() -> F + Send + 'static) {
    std::thread::spawn(move || wait(f()));
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// From 0 to 1, for choices nobody needs to be unable to guess.
pub fn random() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| (d.as_nanos() / 97 % 1_000_000) as f64 / 1e6)
}

pub async fn analysis(s: &Mutex<Store>, id: i64) -> Result<Option<String>> {
    s.lock().unwrap().analysis(id)
}

fn get(url: &str, accept: &str) -> Result<String> {
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(25))).user_agent(concat!("kibitz/", env!("CARGO_PKG_VERSION"))).build().into();
    match a.get(url).header("Accept", accept).call() {
        Ok(mut r) => Ok(r.body_mut().with_config().limit(60_000_000).read_to_string()?),
        Err(ureq::Error::StatusCode(c)) => crate::import::refused(c),
        Err(e) => Err(anyhow!("no connection: {e}")),
    }
}

pub async fn fetch(url: &str, accept: &str) -> Result<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let (u, a) = (url.to_string(), accept.to_string());
    std::thread::spawn(move || {
        let _ = tx.send(get(&u, &a));
    });
    rx.await.map_err(|_| anyhow!("reading the games failed"))?
}
