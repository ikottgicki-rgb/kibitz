//! Games, analyses and settings in one SQLite file.

use crate::game::{Game, Row};
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::path::Path;

pub struct Store {
    db: Connection,
}

const COLS: &str = "id, source, url, white, black, white_elo, black_elo, result, ending, tc, played, eco, opening, plies, you, reviewed, summary";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        id: r.get(0)?,
        source: r.get(1)?,
        url: r.get(2)?,
        white: r.get(3)?,
        black: r.get(4)?,
        white_elo: r.get(5)?,
        black_elo: r.get(6)?,
        result: r.get(7)?,
        ending: r.get(8)?,
        tc: r.get(9)?,
        played: r.get(10)?,
        eco: r.get(11)?,
        opening: r.get(12)?,
        plies: r.get::<_, i64>(13)? as usize,
        you: r.get(14)?,
        reviewed: r.get(15)?,
        summary: r.get::<_, String>(16).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null),
    })
}

impl Store {
    pub fn open(p: &Path) -> Result<Store> {
        std::fs::create_dir_all(p.parent().unwrap())?;
        let db = Connection::open(p)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY, v TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS games(
               id INTEGER PRIMARY KEY, key TEXT UNIQUE NOT NULL, source TEXT NOT NULL, url TEXT NOT NULL,
               white TEXT NOT NULL, black TEXT NOT NULL, white_elo INTEGER, black_elo INTEGER,
               result TEXT NOT NULL, ending TEXT NOT NULL, tc TEXT NOT NULL, played INTEGER NOT NULL,
               eco TEXT NOT NULL, opening TEXT NOT NULL, plies INTEGER NOT NULL, you TEXT NOT NULL,
               reviewed INTEGER NOT NULL DEFAULT 0, summary TEXT NOT NULL DEFAULT 'null', game TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS games_played ON games(played DESC);
             CREATE TABLE IF NOT EXISTS analyses(game INTEGER PRIMARY KEY REFERENCES games(id) ON DELETE CASCADE, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS practice(key TEXT PRIMARY KEY, due INTEGER NOT NULL, step INTEGER NOT NULL, tries INTEGER NOT NULL, solved INTEGER NOT NULL);",
        )?;
        db.pragma_update(None, "foreign_keys", true)?;
        Ok(Store { db })
    }
    pub fn setting(&self, k: &str) -> Option<Value> {
        self.db.query_row("SELECT v FROM settings WHERE k=?1", [k], |r| r.get::<_, String>(0)).optional().ok()?.and_then(|s| serde_json::from_str(&s).ok())
    }
    pub fn set(&mut self, k: &str, v: &Value) -> Result<()> {
        self.db.execute("INSERT INTO settings VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2", params![k, v.to_string()])?;
        Ok(())
    }
    /// Adds a game, or returns the one already here. The flag says whether it is new.
    pub fn add(&mut self, key: &str, r: &Row, g: &Game) -> Result<(i64, bool)> {
        if let Some(id) = self.by_key(key) {
            return Ok((id, false));
        }
        self.db.execute(
            "INSERT INTO games(key,source,url,white,black,white_elo,black_elo,result,ending,tc,played,eco,opening,plies,you,game) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
            params![key, r.source, r.url, r.white, r.black, r.white_elo, r.black_elo, r.result, r.ending, r.tc, r.played, r.eco, r.opening, r.plies as i64, r.you, serde_json::to_string(g)?],
        )?;
        Ok((self.db.last_insert_rowid(), true))
    }
    pub fn by_key(&self, key: &str) -> Option<i64> {
        self.db.query_row("SELECT id FROM games WHERE key=?1", [key], |r| r.get(0)).optional().ok()?
    }
    pub fn list(&self, limit: usize, offset: usize) -> Result<Vec<Row>> {
        let mut q = self.db.prepare(&format!("SELECT {COLS} FROM games ORDER BY played DESC, id DESC LIMIT ?1 OFFSET ?2"))?;
        let v = q.query_map(params![limit as i64, offset as i64], row)?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }
    pub fn reviewed(&self, limit: usize) -> Result<Vec<Row>> {
        let mut q = self.db.prepare(&format!("SELECT {COLS} FROM games WHERE reviewed=1 ORDER BY played DESC, id DESC LIMIT ?1"))?;
        let v = q.query_map([limit as i64], row)?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }
    pub fn get(&self, id: i64) -> Result<Option<(Row, Game)>> {
        Ok(self
            .db
            .query_row(&format!("SELECT {COLS}, game FROM games WHERE id=?1"), [id], |r| Ok((row(r)?, r.get::<_, String>(17)?)))
            .optional()?
            .and_then(|(r, g)| serde_json::from_str(&g).ok().map(|g| (r, g))))
    }
    pub fn set_you(&mut self, id: i64, you: &str) -> Result<()> {
        self.db.execute("UPDATE games SET you=?2 WHERE id=?1", params![id, you])?;
        Ok(())
    }
    pub fn save_review(&mut self, id: i64, data: &str, summary: &Value) -> Result<()> {
        self.db.execute("INSERT INTO analyses VALUES(?1,?2) ON CONFLICT(game) DO UPDATE SET data=?2", params![id, data])?;
        self.db.execute("UPDATE games SET reviewed=1, summary=?2 WHERE id=?1", params![id, summary.to_string()])?;
        Ok(())
    }
    pub fn set_summary(&mut self, id: i64, summary: &Value) -> Result<()> {
        self.db.execute("UPDATE games SET summary=?2 WHERE id=?1", params![id, summary.to_string()])?;
        Ok(())
    }
    pub fn analysis(&self, id: i64) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT data FROM analyses WHERE game=?1", [id], |r| r.get(0)).optional()?)
    }
    pub fn delete(&mut self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM games WHERE id=?1", [id])?;
        Ok(())
    }
    pub fn practice(&self, key: &str) -> Option<(i64, i64, i64, i64)> {
        self.db.query_row("SELECT due, step, tries, solved FROM practice WHERE key=?1", [key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional().ok()?
    }
    pub fn set_practice(&mut self, key: &str, due: i64, step: i64, tries: i64, solved: i64) -> Result<()> {
        self.db.execute("INSERT INTO practice VALUES(?1,?2,?3,?4,?5) ON CONFLICT(key) DO UPDATE SET due=?2, step=?3, tries=?4, solved=?5", params![key, due, step, tries, solved])?;
        Ok(())
    }
}
