//! `kibitz setup`: fetches the two things that are too big to ship in the binary.

use anyhow::{anyhow, bail, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::Path,
    process::Command,
    time::Duration,
};

const STOCKFISH: &str = "https://github.com/official-stockfish/Stockfish/releases/download/sf_19/";
const MAIA: &str = "https://raw.githubusercontent.com/CSSLab/maia-platform-frontend/f096dbbae217993153566b64b79b0cdcd6c36540/public/maia3/maia3_simplified.onnx";
const MAIA_SHA: &str = "47172964fecdc8ee8018e15059dc679baef550766bc7adacec227ada1288624b";

fn package() -> Result<&'static str> {
    Ok(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "stockfish-linux-x86-64-universal.tar.gz",
        ("linux", "aarch64") => "stockfish-linux-arm64-universal.tar.gz",
        ("linux", "riscv64") => "stockfish-linux-riscv64-universal.tar.gz",
        ("macos", _) => "stockfish-macos-universal.tar.gz",
        ("windows", "x86_64") => "stockfish-windows-x86-64-universal.zip",
        ("windows", "aarch64") => "stockfish-windows-arm64-universal.zip",
        (os, arch) => bail!("there is no ready-made Stockfish for {os} on {arch}. Install it yourself and set KIBITZ_ENGINE to its path."),
    })
}

fn download(what: &str, url: &str, to: &Path) -> Result<()> {
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(20))).user_agent(concat!("kibitz/", env!("CARGO_PKG_VERSION"))).build().into();
    let mut r = a.get(url).call().with_context(|| format!("could not download {what}"))?;
    let total = r.headers().get("content-length").and_then(|x| x.to_str().ok()).and_then(|x| x.parse::<u64>().ok());
    let part = to.with_extension("part");
    let mut f = std::fs::File::create(&part)?;
    let mut s = r.body_mut().as_reader();
    let mut buf = vec![0; 1 << 16];
    let (mut done, mut said) = (0u64, 0);
    loop {
        let n = s.read(&mut buf)?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n])?;
        done += n as u64;
        if let Some(t) = total {
            let p = done * 100 / t;
            if p >= said + 10 {
                said = p;
                eprint!("\r{what}: {p}%");
            }
        }
    }
    eprintln!("\r{what}: {} MB", done / 1_000_000);
    if total.is_some_and(|t| t != done) {
        bail!("the download of {what} stopped early, try again");
    }
    f.sync_all()?;
    std::fs::rename(part, to)?;
    Ok(())
}

fn find(dir: &Path) -> Option<std::path::PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(x) = find(&p) {
                return Some(x);
            }
        } else if p.file_name()?.to_str()?.starts_with("stockfish-") && !p.extension().is_some_and(|x| x == "gz" || x == "zip" || x == "txt") {
            return Some(p);
        }
    }
    None
}

pub fn run(data: &Path) -> Result<()> {
    std::fs::create_dir_all(data.join("bin"))?;
    let engine = data.join(if cfg!(windows) { "bin/stockfish.exe" } else { "bin/stockfish" });
    if engine.exists() {
        println!("Stockfish is already here.");
    } else {
        let name = package()?;
        let tmp = data.join("unpack");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp)?;
        let file = tmp.join(name);
        download("Stockfish 19", &format!("{STOCKFISH}{name}"), &file)?;
        // tar also reads zip files on Windows and macOS.
        let ok = Command::new("tar").arg("-xf").arg(&file).arg("-C").arg(&tmp).status().context("could not run tar")?.success();
        if !ok {
            bail!("could not unpack Stockfish");
        }
        let bin = find(&tmp).ok_or_else(|| anyhow!("the Stockfish download has no program in it"))?;
        std::fs::rename(&bin, &engine)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&engine, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::remove_dir_all(&tmp)?;
    }
    let net = data.join("maia3.onnx");
    if net.exists() {
        println!("Maia is already here.");
    } else {
        download("Maia 3", MAIA, &net)?;
        let sum: String = Sha256::digest(std::fs::read(&net)?).iter().map(|b| format!("{b:02x}")).collect();
        if sum != MAIA_SHA {
            std::fs::remove_file(&net)?;
            bail!("the Maia download is damaged, try again");
        }
    }
    println!("Ready.");
    Ok(())
}
