//! Games and settings in memory. Every change also goes to the browser's own database, which the page keeps;
//! the analyses are big and stay there until asked for.

use super::write;
use crate::game::{Game, Row};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
pub struct Store {
    settings: HashMap<String, Value>,
    /// The key a game is filed under, how the list shows it, and its moves.
    games: BTreeMap<i64, (String, Row, Game)>,
    practice: HashMap<String, (i64, i64, i64, i64)>,
}

impl Store {
    /// Take over what is already kept, without keeping it again.
    pub fn put(&mut self, table: &str, key: &str, v: Option<&str>) {
        let id = key.parse::<i64>().unwrap_or(0);
        match (table, v) {
            ("settings", Some(v)) => drop(serde_json::from_str(v).map(|v| self.settings.insert(key.into(), v))),
            ("games", Some(v)) => drop(serde_json::from_str(v).map(|v| self.games.insert(id, v))),
            ("practice", Some(v)) => drop(serde_json::from_str(v).map(|v| self.practice.insert(key.into(), v))),
            ("games", None) => drop(self.games.remove(&id)),
            _ => {}
        }
    }
    fn keep(&self, id: i64) -> Result<()> {
        let g = self.games.get(&id).ok_or_else(|| anyhow!("that game is not here any more"))?;
        write("games", &id.to_string(), Some(serde_json::to_string(g)?));
        Ok(())
    }
    pub fn setting(&self, k: &str) -> Option<Value> {
        self.settings.get(k).cloned()
    }
    pub fn set(&mut self, k: &str, v: &Value) -> Result<()> {
        self.settings.insert(k.into(), v.clone());
        write("settings", k, Some(v.to_string()));
        Ok(())
    }
    pub fn by_key(&self, key: &str) -> Option<i64> {
        self.games.iter().find(|g| g.1.0 == key).map(|g| *g.0)
    }
    /// Adds a game, or returns the one already here. The flag says whether it is new.
    pub fn add(&mut self, key: &str, r: &Row, g: &Game) -> Result<(i64, bool)> {
        if let Some(id) = self.by_key(key) {
            return Ok((id, false));
        }
        let id = self.games.last_key_value().map_or(1, |x| x.0 + 1);
        self.games.insert(id, (key.into(), Row { id, ..r.clone() }, g.clone()));
        self.keep(id)?;
        Ok((id, true))
    }
    fn sorted(&self) -> Vec<&Row> {
        let mut v: Vec<&Row> = self.games.values().map(|g| &g.1).collect();
        v.sort_by_key(|r| std::cmp::Reverse((r.played, r.id)));
        v
    }
    pub fn list(&self, limit: usize, offset: usize) -> Result<Vec<Row>> {
        Ok(self.sorted().into_iter().skip(offset).take(limit).cloned().collect())
    }
    pub fn reviewed(&self, limit: usize) -> Result<Vec<Row>> {
        Ok(self.sorted().into_iter().filter(|r| r.reviewed).take(limit).cloned().collect())
    }
    pub fn get(&self, id: i64) -> Result<Option<(Row, Game)>> {
        Ok(self.games.get(&id).map(|g| (g.1.clone(), g.2.clone())))
    }
    fn change(&mut self, id: i64, f: impl FnOnce(&mut Row)) -> Result<()> {
        if let Some(g) = self.games.get_mut(&id) {
            f(&mut g.1);
            self.keep(id)?;
        }
        Ok(())
    }
    pub fn set_you(&mut self, id: i64, you: &str) -> Result<()> {
        self.change(id, |r| r.you = you.into())
    }
    pub fn save_review(&mut self, id: i64, data: &str, summary: &Value) -> Result<()> {
        if self.games.contains_key(&id) {
            write("analyses", &id.to_string(), Some(data.into()));
        }
        self.change(id, |r| {
            r.reviewed = true;
            r.summary = summary.clone();
        })
    }
    pub fn set_summary(&mut self, id: i64, summary: &Value) -> Result<()> {
        self.change(id, |r| r.summary = summary.clone())
    }
    pub fn delete(&mut self, id: i64) -> Result<()> {
        self.games.remove(&id);
        write("games", &id.to_string(), None);
        write("analyses", &id.to_string(), None);
        Ok(())
    }
    pub fn practice(&self, key: &str) -> Option<(i64, i64, i64, i64)> {
        self.practice.get(key).copied()
    }
    pub fn set_practice(&mut self, key: &str, due: i64, step: i64, tries: i64, solved: i64) -> Result<()> {
        self.practice.insert(key.into(), (due, step, tries, solved));
        write("practice", key, Some(json!([due, step, tries, solved]).to_string()));
        Ok(())
    }
}
