//! The local web server: hands out the page and passes its requests on to `app`.

use crate::{app, os};
use anyhow::{anyhow, Result};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path as P, Query, State},
    http::{header, HeaderMap, Method, StatusCode, Uri},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{any, get},
    Json, Router,
};
use serde_json::{json, Value};
use std::{collections::HashMap, convert::Infallible, path::PathBuf, sync::Arc};
use tokio_stream::{wrappers::BroadcastStream, Stream, StreamExt};

#[derive(rust_embed::RustEmbed)]
#[folder = "web/"]
struct Web;

struct Site {
    app: app::Shared,
    /// Read the page from here instead of the copy inside the program.
    web_dir: Option<PathBuf>,
}

type Shared = Arc<Site>;

fn oops(c: StatusCode, s: &str) -> Response {
    (c, Json(json!({ "error": s }))).into_response()
}

async fn api(State(s): State<Shared>, method: Method, P(path): P<String>, Query(q): Query<HashMap<String, String>>, h: HeaderMap, body: Bytes) -> Response {
    let json = h.get(header::CONTENT_TYPE).and_then(|x| x.to_str().ok()).is_some_and(|x| x.starts_with("application/json"));
    // A form on another site cannot send this type without asking first.
    if method == Method::POST && !json {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    let v = if body.is_empty() { Value::Null } else { match serde_json::from_slice(&body) { Ok(v) => v, Err(_) => return oops(StatusCode::BAD_REQUEST, "that request could not be read") } };
    let a = s.app.clone();
    match tokio::task::spawn_blocking(move || os::wait(app::call(&a, method.as_str(), &path, &q, v))).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => oops(StatusCode::BAD_REQUEST, &e.to_string()),
        Err(_) => oops(StatusCode::INTERNAL_SERVER_ERROR, "something broke while working on that"),
    }
}

async fn events(State(s): State<Shared>, P(id): P<i64>) -> Sse<impl Stream<Item = std::result::Result<Event, Infallible>>> {
    let (first, rx) = app::listen(&s.app, id);
    let live: std::pin::Pin<Box<dyn Stream<Item = String> + Send>> = match rx {
        // Someone too slow to follow starts again.
        Some(r) => Box::pin(BroadcastStream::new(r).map(|x| x.unwrap_or_else(|_| json!({ "t": "reload" }).to_string()))),
        None => Box::pin(tokio_stream::empty()),
    };
    Sse::new(tokio_stream::iter(first).chain(live).map(|x| Ok(Event::default().data(x)))).keep_alive(KeepAlive::default())
}

async fn asset(State(a): State<Shared>, uri: Uri, headers: HeaderMap) -> Response {
    let mut path = uri.path().trim_start_matches('/').to_string();
    if path.is_empty() || !path.contains('.') {
        path = "index.html".into();
    }
    if path.split('/').any(|x| x == "..") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let (bytes, tag, mime) = if let Some(d) = &a.web_dir {
        match std::fs::read(d.join(&path)) {
            Ok(b) => {
                let m = mime(&path);
                (b, String::new(), m)
            }
            Err(_) => return StatusCode::NOT_FOUND.into_response(),
        }
    } else {
        match Web::get(&path) {
            Some(f) => {
                let h: String = f.metadata.sha256_hash()[..8].iter().map(|b| format!("{b:02x}")).collect();
                (f.data.into_owned(), format!("\"{h}\""), mime(&path))
            }
            None => return StatusCode::NOT_FOUND.into_response(),
        }
    };
    if !tag.is_empty() && headers.get(header::IF_NONE_MATCH).is_some_and(|x| x.as_bytes() == tag.as_bytes()) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let mut r = ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "no-cache")], bytes).into_response();
    if !tag.is_empty() {
        r.headers_mut().insert(header::ETAG, tag.parse().unwrap());
    }
    r
}

fn mime(p: &str) -> &'static str {
    match p.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "webmanifest" | "json" => "application/json",
        "ogg" => "audio/ogg",
        "mp3" => "audio/mpeg",
        "woff2" => "font/woff2",
        "png" => "image/png",
        _ => "application/octet-stream",
    }
}

/// Only pages served from here may change anything: other sites in the same browser may not.
/// localhost, an address, or a name that only exists on the own network.
fn local_name(host: &str) -> bool {
    let name = if host.starts_with('[') { host.split(']').next().unwrap_or("").trim_start_matches('[') } else { host.rsplit_once(':').map_or(host, |x| x.0) };
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    name.parse::<std::net::IpAddr>().is_ok() || !name.contains('.') || [".ts.net", ".local", ".lan", ".home.arpa", ".localhost"].iter().any(|e| name.ends_with(e))
}

async fn same_site(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let h = req.headers();
    let host = h.get(header::HOST).and_then(|x| x.to_str().ok()).unwrap_or("").to_string();
    let foreign = h.get(header::ORIGIN).and_then(|x| x.to_str().ok()).is_some_and(|o| o.split("://").nth(1) != Some(host.as_str()));
    // A public name that points at this machine is a website trying to get in.
    let foreign = foreign || !local_name(&host);
    if foreign && req.uri().path().starts_with("/api/") {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(req).await
}

pub fn serve(app: app::App, web_dir: Option<PathBuf>, addr: &str) -> Result<()> {
    let site = Router::new()
        .route("/api/game/{id}/events", get(events))
        .route("/api/{*path}", any(api))
        .fallback(asset)
        .layer(DefaultBodyLimit::max(8 << 20))
        .layer(axum::middleware::from_fn(same_site))
        .with_state(Arc::new(Site { app: Arc::new(app), web_dir }));
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    rt.block_on(async move {
        let l = tokio::net::TcpListener::bind(addr).await.map_err(|e| anyhow!("cannot listen on {addr}: {e}"))?;
        println!("http://{}", l.local_addr()?);
        axum::serve(l, site).await?;
        Ok(())
    })
}
