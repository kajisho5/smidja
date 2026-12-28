//! A single in-flight seek and one replaceable destination. Only processors
//! travel to the worker. Their CLAP owners stay on the host main thread.
use crate::{
    host::Effect,
    mix::graph::Graph,
    playback::{Cursor, Player},
};
use anyhow::{Result, bail};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

type Work = JoinHandle<(Graph, Result<(), &'static str>)>;

pub struct Seek {
    spare: Option<Graph>,
    owners: Vec<Effect>,
    work: Option<Work>,
    cancelled: Arc<AtomicBool>,
    target: Option<(usize, bool)>,
    levels: BTreeMap<usize, f32>,
    params: BTreeMap<(usize, usize, usize), String>,
}

impl Seek {
    pub fn new((graph, owners): (Graph, Vec<Effect>)) -> Self {
        Self {
            spare: Some(graph),
            owners,
            work: None,
            cancelled: Arc::default(),
            target: None,
            levels: BTreeMap::new(),
            params: BTreeMap::new(),
        }
    }
    fn invalidate(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn level(&mut self, row: usize, v: f32) {
        self.levels.insert(row, v);
        self.invalidate();
    }
    pub fn parameter(&mut self, row: usize, slot: usize, index: usize, text: &str) {
        self.params.insert((row, slot, index), text.into());
        self.invalidate();
    }
    pub fn target(&self) -> Option<(usize, bool)> {
        self.target
    }
    pub fn request(&mut self, frame: usize, playing: bool) {
        if self.target.map(|t| t.0) != Some(frame) {
            self.invalidate();
        }
        self.target = Some((frame, playing));
    }
    pub fn cursor(&self, mut c: Cursor) -> Cursor {
        if let Some((frame, playing)) = self.target {
            c.frame = frame;
            c.playing = playing;
        }
        c
    }

    // Called once per event batch. Coalesce drag events and reapply the
    // newest edits to the spare before starting the next history rebuild.
    pub fn poll(&mut self) -> Result<bool> {
        let Some((to, _)) = self.target else {
            return Ok(false);
        };
        if let Some(job) = &self.work {
            if !job.is_finished() {
                return Ok(false);
            }
            let (graph, result) = self
                .work
                .take()
                .unwrap()
                .join()
                .expect("seek worker panicked");
            self.spare = Some(graph);
            if !self.cancelled.load(Ordering::Acquire) {
                if let Err(e) = result {
                    self.target = None;
                    bail!(e)
                }
                return Ok(true);
            }
        }
        let graph = self.spare.as_mut().unwrap();
        for (i, v) in std::mem::take(&mut self.levels) {
            graph.set_level(i, v, false);
        }
        for ((row, slot, i), text) in std::mem::take(&mut self.params) {
            graph.parameter(&mut self.owners, row, slot, i, &text)?;
        }
        let mut graph = self.spare.take().unwrap();
        self.cancelled.store(false, Ordering::Release);
        let cancel = Arc::clone(&self.cancelled);
        self.work = Some(thread::spawn(move || {
            let result = graph.seek_until(to, || cancel.load(Ordering::Acquire));
            (graph, result)
        }));
        Ok(false)
    }

    // O(1) under the SDL lock, with neither allocation nor destruction.
    pub fn commit(&mut self, p: &mut Player, active: &mut Vec<Effect>) {
        let (frame, playing) = self.target.take().unwrap();
        p.end_fade();
        std::mem::swap(&mut self.spare, &mut p.graph);
        std::mem::swap(&mut self.owners, active);
        p.cursor.frame = frame;
        p.cursor.playing = playing && frame < p.graph.as_ref().unwrap().frames;
    }
}

impl Drop for Seek {
    fn drop(&mut self) {
        self.invalidate();
        if let Some(job) = self.work.take() {
            self.spare = Some(job.join().expect("seek worker panicked").0);
        }
        if let Some(graph) = self.spare.take() {
            graph.finish(std::mem::take(&mut self.owners));
        }
    }
}
