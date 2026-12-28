#!/usr/bin/env python3
"""Builds kibitz for the browser, without a server behind it:

  dist/site/         a folder for any web server that hands out files
  dist/kibitz.html   the same in one file, opened with a double click

Needs Rust with the wasm32-unknown-unknown target and wasm-bindgen of the version in Cargo.toml.
Stockfish and ONNX Runtime are downloaded from npm once and checked.
`--maia FILE` puts Maia into the folder, so that visitors get it from there and not from GitHub.
"""
import base64, gzip, hashlib, io, os, pathlib, re, shutil, subprocess, sys, tarfile, urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
OUT = pathlib.Path(os.environ.get("KIBITZ_DIST", ROOT / "dist"))
PACKAGES = {
    "https://registry.npmjs.org/stockfish/-/stockfish-19.0.2.tgz": ("07S8KS41u7LbhlI3cgdl//zeJtBk9/ul3Q2FId9gWXNRXCoNn3D+iURp8DxYDEZtXhrx8lk6MeZR/jg46/eKIA==", {
        "package/bin/stockfish-19-lite-single.js": "engine/stockfish.js",
        "package/bin/stockfish-19-lite-single.wasm": "engine/stockfish.wasm",
        "package/Copying.txt": "engine/STOCKFISH-LICENSE.txt",
    }),
    "https://registry.npmjs.org/onnxruntime-web/-/onnxruntime-web-1.31.1.tgz": ("5GeH+bWQ+HxM10z7erGlsWqryrwMbSvm/1tkIsKTT48g0fI19VXVVC435t4t7VsPdSQeS7NmuZPXrQ73k82URw==", {
        "package/dist/ort.wasm.bundle.min.mjs": "engine/ort.mjs",
        "package/dist/ort-wasm-simd-threaded.wasm": "engine/ort.wasm",
    }),
}
# The page may only talk to these.
CSP = "default-src 'self' blob: data:; script-src 'self' blob: 'wasm-unsafe-eval'{}; style-src 'self' 'unsafe-inline'; connect-src 'self' blob: data: https://api.chess.com https://lichess.org https://raw.githubusercontent.com; form-action 'none'; base-uri 'none'"
MIME = {"js": "text/javascript", "wasm": "application/wasm", "svg": "image/svg+xml", "wav": "audio/wav", "css": "text/css"}


def packages(site):
    keep = TARGET / "browser-packages"
    keep.mkdir(parents=True, exist_ok=True)
    for url, (sha, files) in PACKAGES.items():
        f = keep / url.rsplit("/", 1)[1]
        if not f.exists():
            print("downloading", f.name)
            with urllib.request.urlopen(url) as r:
                f.write_bytes(r.read())
        data = f.read_bytes()
        if base64.b64encode(hashlib.sha512(data).digest()).decode() != sha:
            f.unlink()
            sys.exit(f"{f.name} is not the file it should be, try again")
        with tarfile.open(fileobj=io.BytesIO(data)) as t:
            for a, b in files.items():
                (site / b).parent.mkdir(parents=True, exist_ok=True)
                (site / b).write_bytes(t.extractfile(a).read())


def rust(site):
    subprocess.run(["cargo", "build", "--profile", "browser", "--target", "wasm32-unknown-unknown", *os.environ.get("CARGO_ARGS", "").split()], cwd=ROOT, check=True)
    out = TARGET / "browser-bindgen"
    subprocess.run([os.environ.get("WASM_BINDGEN", "wasm-bindgen"), "--target", "no-modules", "--no-typescript", "--out-dir", out, TARGET / "wasm32-unknown-unknown/browser/kibitz.wasm"], check=True)
    shutil.copy(out / "kibitz_bg.wasm", site / "js/kibitz.wasm")
    return (out / "kibitz.js").read_text()


def workers(site, app):
    """Each worker is one plain script: a page opened from disk may not start any other kind."""
    ort = (site / "engine/ort.mjs").read_text().split("//# sourceMappingURL")[0].replace("import.meta.url", "self.location.href")
    names = dict(reversed(x.split(" as ")) for x in re.search(r"export\{([^}]*)\};?\s*$", ort)[1].split(","))
    ort = "const ort = (() => {" + re.sub(r"export\{[^}]*\};?\s*$", "return {" + ", ".join(f"{n}: {names[n]}" for n in ("InferenceSession", "Tensor", "env")) + "};", ort) + "})();\n"
    for name, parts in {
        "brain": [app, None],
        "maia": [ort, None],
        "engine": [None, (site / "engine/stockfish.js").read_text()],
    }.items():
        own = (ROOT / f"browser/js/{name}.js").read_text()
        (site / f"js/{name}.js").write_text("\n".join(own if p is None else p for p in parts))
    (site / "engine/ort.mjs").unlink()
    (site / "engine/stockfish.js").unlink()


def about(page, site, url):
    """What search engines and link previews show. Only a site with an address has that."""
    title, text = "Chess game review: kibitz", "Review your chess.com and Lichess games for free. See why a move was good or bad, with the moves that prove it. Runs in your browser, no account needed."
    shutil.copy(ROOT / "browser/card.png", site / "card.png")
    tags = f"""<title>{title}</title>
<meta name="description" content="{text}">
<link rel="canonical" href="{url}">
<meta property="og:type" content="website">
<meta property="og:url" content="{url}">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{text}">
<meta property="og:image" content="{url}card.png">
<meta name="twitter:card" content="summary_large_image">"""
    page.write_text(page.read_text().replace("<title>Game review</title>", tags))


def folder(site, maia, url=None):
    if site.exists():
        shutil.rmtree(site)
    shutil.copytree(ROOT / "web", site, ignore=shutil.ignore_patterns("package.json"))
    shutil.copytree(ROOT / "browser/js", site / "js", dirs_exist_ok=True)
    shutil.copy(ROOT / "LICENSE", site / "LICENSE.txt")
    with open(site / "app.css", "a") as f:
        f.write((ROOT / "browser/app.css").read_text())
    packages(site)
    workers(site, rust(site))
    page = site / "index.html"
    page.write_text(page.read_text().replace('<meta charset="utf-8">', f'<meta charset="utf-8">\n<meta http-equiv="Content-Security-Policy" content="{CSP.format("")}">'))
    files = sorted(str(p.relative_to(site)).replace(os.sep, "/") for p in site.rglob("*") if p.is_file() and p.suffix != ".txt")
    if url:
        about(page, site, url.rstrip("/") + "/")
    version = hashlib.sha256(b"".join((site / f).read_bytes() for f in files)).hexdigest()[:12]
    sw = (ROOT / "browser/sw.js").read_text().replace("VERSION", version).replace("FILES = []", "FILES = " + str(["./", *files]).replace("'", '"'))
    (site / "sw.js").write_text(sw)
    if maia:
        shutil.copy(maia, site / "engine/maia3.onnx")


BOOT = """
const files = (globalThis.kibitz_files = {});
for (const e of [...document.querySelectorAll("script[data-file]")]) {
  const path = e.dataset.file, raw = Uint8Array.from(atob(e.textContent), c => c.charCodeAt(0));
  e.remove();
  let b = await new Response(new Blob([raw]).stream().pipeThrough(new DecompressionStream("gzip"))).arrayBuffer();
  // Imports point at files that came before, which are addresses in memory by now.
  if (path.startsWith("js/") && path.endsWith("js")) b = new TextDecoder().decode(b).replace(/from\\s*"(\\.[^"]+)"/g, (_, p) => `from "${files[new URL(p, "http://x/" + path).pathname.slice(1)]}"`);
  files[path] = URL.createObjectURL(new Blob([b], { type: e.dataset.type }));
}
await import(files["js/app.js"]);
"""


def one_file(site, out):
    done, order = set(), []

    def visit(p):
        if p in done:
            return
        done.add(p)
        if p.startswith("js/") and p.endswith(".js"):
            for m in re.findall(r'^import[^"]*from\s*"(\.[^"]+)"', (site / p).read_text(), re.M):
                visit(os.path.normpath(os.path.join(os.path.dirname(p), m)).replace(os.sep, "/"))
        order.append(p)

    for f in sorted(p for d in ("engine", "pieces", "sounds") for p in (site / d).rglob("*") if p.suffix[1:] in MIME):
        visit(str(f.relative_to(site)).replace(os.sep, "/"))
    for p in ("js/kibitz.wasm", "js/brain.js", "js/maia.js", "js/engine.js", "js/app.js"):
        visit(p)
    b64 = lambda b: base64.b64encode(b).decode()
    css = re.sub(r"url\((fonts/[^)]+)\)", lambda m: "url(data:font/woff2;base64," + b64((site / m[1]).read_bytes()) + ")", (site / "app.css").read_text())
    parts = "".join(f'<script type="text/plain" data-file="{p}" data-type="{MIME[p.rsplit(".", 1)[1]]}">{b64(gzip.compress((site / p).read_bytes(), 9, mtime=0))}</script>\n' for p in order)
    page = (site / "index.html").read_text()
    page = re.sub(r"<title>.*?</title>", "<title>Game review</title>", page)
    page = re.sub(r'<(meta (name="(description|twitter:card)"|property="og:)|link rel="canonical")[^>]*>\n', "", page)
    sha = "'sha256-" + b64(hashlib.sha256(BOOT.encode()).digest()) + "'"
    page = page.replace(CSP.format(""), CSP.format(" " + sha))
    page = re.sub(r'<link rel="(manifest|preload)"[^>]*>\n', "", page)
    page = page.replace('href="icon.svg"', 'href="data:image/svg+xml;base64,' + b64((site / "icon.svg").read_bytes()) + '"')
    page = page.replace('<link rel="stylesheet" href="app.css">', f"<style>{css}</style>")
    page = page.replace('<script type="module" src="js/app.js"></script>', parts + f'<script type="module">{BOOT}</script>')
    out.write_text(page)


if __name__ == "__main__":
    option = lambda name: sys.argv[sys.argv.index(name) + 1] if name in sys.argv else None
    if "--pack" not in sys.argv:
        folder(OUT / "site", option("--maia"), option("--url"))
    one_file(OUT / "site", OUT / "kibitz.html")
    size = lambda p: sum(f.stat().st_size for f in ([p] if p.is_file() else p.rglob("*")) if f.is_file()) / 1e6
    print(f"{OUT / 'site'}: {size(OUT / 'site'):.1f} MB\n{OUT / 'kibitz.html'}: {size(OUT / 'kibitz.html'):.1f} MB")
