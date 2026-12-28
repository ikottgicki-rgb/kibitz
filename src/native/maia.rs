//! Maia on this computer.

use crate::maia::*;
use anyhow::Result;
use shakmaty::{Chess, Move};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tract_onnx::prelude::*;

type Plan = Arc<TypedRunnableModel>;

pub struct Maia {
    path: PathBuf,
    model: Mutex<(Option<Plan>, Instant)>,
}

fn load(p: &PathBuf) -> Result<Plan> {
    let m = tract_onnx::onnx()
        .with_ignore_value_info(true)
        .with_ignore_output_shapes(true)
        .model_for_path(p)
        .and_then(|m| m.with_input_fact(0, f32::fact([1, 64, 12]).into()))
        .and_then(|m| m.with_input_fact(1, f32::fact([1]).into()))
        .and_then(|m| m.with_input_fact(2, f32::fact([1]).into()))
        .and_then(|m| m.into_optimized())
        .and_then(|m| m.into_runnable())
        .map_err(|e| anyhow::anyhow!("{e:#}"))?;
    Ok(m)
}

impl Maia {
    pub fn new(path: PathBuf) -> Option<Arc<Maia>> {
        if !path.exists() {
            return None;
        }
        let m = Arc::new(Maia { path, model: Mutex::new((None, Instant::now())) });
        let weak = Arc::downgrade(&m);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(30));
            let Some(m) = weak.upgrade() else { break };
            let mut g = m.model.lock().unwrap();
            if g.0.is_some() && g.1.elapsed() > Duration::from_secs(90) {
                g.0 = None;
            }
        });
        Some(m)
    }

    fn plan(&self) -> Result<Plan> {
        let mut g = self.model.lock().unwrap();
        g.1 = Instant::now();
        if g.0.is_none() {
            g.0 = Some(load(&self.path)?);
        }
        Ok(g.0.clone().unwrap())
    }

    /// Every legal move with the share of players who would choose it, most likely first.
    pub async fn moves(&self, p: &Chess, elo: u32) -> Result<Vec<(Move, f32)>> {
        let plan = self.plan()?;
        let x: Tensor = tract_ndarray::Array3::from_shape_vec((1, 64, 12), encode(p))?.into();
        let e = strength(elo);
        let out = plan.run(tvec!(x.into(), tensor1(&[e]).into(), tensor1(&[e]).into())).map_err(|e| anyhow::anyhow!("{e:#}"))?;
        let v = out[0].to_plain_array_view::<f32>().map_err(|e| anyhow::anyhow!("{e:#}"))?;
        Ok(decode(p, |i| v[[0, i]]))
    }
}
