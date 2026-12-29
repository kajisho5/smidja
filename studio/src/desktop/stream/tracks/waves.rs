//! Keep only the current page of waveforms. After opening, a single worker
//! scans newly visible assets without blocking the SDL queue on long reads.
use super::*;
use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicBool, Ordering},
};

impl View {
    fn visible_assets(&self) -> BTreeSet<Asset> {
        let mut assets = BTreeSet::new();
        if self.help || self.panel.view != 0 {
            return assets;
        }
        let scale = self.bar.scale(self.len);
        let mut add = |i: usize, clips: &[crate::mix::arrange::Clip]| {
            for c in clips {
                if c.start < scale.start + scale.span
                    && c.end() > scale.start
                    && let Some(asset) = c.asset.or(self.bases[i])
                {
                    assets.insert(asset);
                }
            }
        };
        if let Some((i, j)) = self.lanes {
            add(i, &self.timeline.clips[i]);
            let size = VISIBLE - 1;
            for lane in self.timeline.layout[i]
                .lanes
                .iter()
                .skip(j / size * size)
                .take(size)
            {
                add(i, &lane.clips);
            }
        } else {
            for (i, clips) in self
                .timeline
                .clips
                .iter()
                .enumerate()
                .skip(self.top)
                .take(VISIBLE)
            {
                add(i, clips);
            }
        }
        assets
    }

    // Only immutable asset IDs cross into the worker. SDL stays on the main thread.
    pub(super) fn start_page(&self, path: &Path) -> Result<thread::JoinHandle<Result<Peaks>>> {
        let assets = self.visible_assets();
        let path = path.to_owned();
        Ok(thread::Builder::new()
            .name("smidja-first-page".into())
            .spawn(move || load_page(&path, assets))?)
    }
    pub(super) fn prepare_page(&mut self, path: &Path) -> Result<()> {
        self.peaks = load_page(path, self.visible_assets())?;
        Ok(())
    }
}

fn load_page(path: &Path, assets: BTreeSet<Asset>) -> Result<Peaks> {
    assets
        .into_iter()
        .map(|asset| {
            let peak = crate::mix::multitrack::overview(path, asset, transport::BINS, || false)?;
            Ok((asset, Arc::new(peak)))
        })
        .collect()
}

struct Task {
    asset: Asset,
    cancel: Arc<AtomicBool>,
    worker: thread::JoinHandle<Result<(usize, Vec<f32>)>>,
}
#[derive(Default)]
pub(super) struct Loader {
    task: Option<Task>,
    failed: BTreeSet<Asset>,
}

impl Loader {
    pub(super) fn busy(&self) -> bool {
        self.task.is_some()
    }
    pub(super) fn update(&mut self, view: &mut View, path: &Path, refresh: bool) -> Result<bool> {
        let done = self.task.as_ref().is_some_and(|t| t.worker.is_finished());
        if !refresh && !done {
            return Ok(false);
        }
        let wanted = view.visible_assets();
        view.peaks.retain(|a, _| wanted.contains(a));
        self.failed.retain(|a| wanted.contains(a));
        if let Some(task) = self.task.as_ref() {
            if !done {
                if !wanted.contains(&task.asset) {
                    task.cancel.store(true, Ordering::Relaxed);
                }
                return Ok(refresh);
            }
            let task = self.task.take().unwrap();
            let result = task
                .worker
                .join()
                .map_err(|_| anyhow::anyhow!("waveform worker failed"))?;
            if wanted.contains(&task.asset) && !task.cancel.load(Ordering::Relaxed) {
                match result {
                    Ok(peak) => {
                        view.peaks.insert(task.asset, Arc::new(peak));
                    }
                    Err(e) => {
                        self.failed.insert(task.asset);
                        view.notice = format!("Waveform unavailable: {e}");
                    }
                }
            }
        }
        if let Some(asset) = wanted
            .into_iter()
            .find(|a| !view.peaks.contains_key(a) && !self.failed.contains(a))
        {
            let path = path.to_owned();
            let cancel = Arc::new(AtomicBool::new(false));
            let stop = cancel.clone();
            let worker = thread::Builder::new()
                .name("smidja-waveform".into())
                .spawn(move || {
                    crate::mix::multitrack::overview(&path, asset, transport::BINS, || {
                        stop.load(Ordering::Relaxed)
                    })
                })?;
            self.task = Some(Task {
                asset,
                cancel,
                worker,
            });
        }
        Ok(true)
    }
}
impl Drop for Loader {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.cancel.store(true, Ordering::Relaxed);
            let _ = task.worker.join();
        }
    }
}

#[cfg(test)]
#[test]
fn scrolling_replaces_only_the_visible_waveforms() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("mix.json");
    let mut mix = Mix::empty();
    mix.enable_disk();
    for i in 1..=VISIBLE * 3 {
        mix.add_audio(&path, "row", &[[i as f32 / 32., 0.]; 1025], 0)?;
    }
    let mixer = Mixer::open(&path, &mix, true, &[])?;
    let mut view = View::load(&mix, &path, &mixer, None, &[])?;
    view.prepare_page(&path)?;
    assert_eq!(view.peaks.len(), VISIBLE);
    let first = view.bases[0].unwrap();
    let mut loader = Loader::default();
    view.top = VISIBLE;
    loader.update(&mut view, &path, true)?;
    view.top = 2 * VISIBLE;
    loader.update(&mut view, &path, true)?;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while loader.task.is_some() {
        ensure!(
            std::time::Instant::now() < deadline,
            "waveform load stalled"
        );
        thread::sleep(Duration::from_millis(2));
        loader.update(&mut view, &path, false)?;
    }
    assert!(!view.peaks.contains_key(&first));
    assert_eq!(view.peaks.len(), VISIBLE);
    for i in view.top..mix.nodes.len() {
        assert_eq!(
            view.peaks[&view.bases[i].unwrap()].1[0],
            (i + 1) as f32 / 32.
        );
    }
    Ok(())
}

#[test]
fn first_page_matches_snapshot_across_disk_blocks() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("mix.json");
    let mut mix = Mix::empty();
    mix.enable_disk();
    let mut frames = vec![[0.; 2]; 33_001];
    frames[16_383][1] = -0.75;
    frames[16_384][0] = 0.5;
    frames[33_000][0] = 0.25;
    mix.add_audio(&path, "row", &frames, 0)?;
    let mixer = Mixer::open(&path, &mix, true, &[])?;
    let mut view = View::load(&mix, &path, &mixer, None, &[])?;
    let page = view.start_page(&path)?.join().unwrap()?;
    view.prepare_page(&path)?;
    assert_eq!(page, view.peaks);
    let asset = view.bases[0].unwrap();
    let (step, peaks) = crate::mix::multitrack::overview(&path, asset, 7, || false)?;
    let expected: Vec<_> = frames
        .chunks(step)
        .map(|chunk| chunk.iter().flatten().fold(0f32, |v, x| v.max(x.abs())))
        .collect();
    assert_eq!(peaks, expected);
    Ok(())
}
