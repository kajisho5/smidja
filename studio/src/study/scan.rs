//! Conservative first-pass optical transcription of level treble staves.
//! Nothing enters a session until each measure has been reviewed.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    io::Cursor,
    process::{Command, Stdio},
};
const BAR: usize = 4 * midi::PPQ;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Measure {
    checked: bool,
    notes: Vec<Note>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    page_sha256: String,
    bpm: u16,
    bars: Vec<Measure>,
}

fn raster(path: &Path, page: usize) -> Result<Vec<u8>> {
    let bytes = project::read_file(path, 32 * 1024 * 1024)?;
    if bytes.starts_with(b"%PDF-") {
        ensure!((1..=999).contains(&page), "choose a page");
        let tmp = tempfile::tempdir()?;
        fs::write(tmp.path().join("page.pdf"), bytes)?;
        let number = page.to_string();
        let status = Command::new("pdftocairo")
            .current_dir(tmp.path())
            .args([
                "-png",
                "-singlefile",
                "-scale-to",
                "2400",
                "-f",
                &number,
                "-l",
                &number,
                "page.pdf",
                "page",
            ])
            .stdin(Stdio::null())
            .status()
            .context("install Poppler for PDF input")?;
        ensure!(status.success(), "could not read PDF page");
        return project::read_file(&tmp.path().join("page.png"), 32 * 1024 * 1024);
    }
    ensure!(page == 1, "PNG has one page");
    Ok(bytes)
}
fn ink(bytes: &[u8]) -> Result<(usize, Vec<bool>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let (w, h) = (reader.info().width as usize, reader.info().height as usize);
    ensure!(
        (80..=6000).contains(&w) && (40..=6000).contains(&h) && w * h <= 12_000_000,
        "use a smaller score image"
    );
    let mut raw = vec![0; reader.output_buffer_size().context("image too large")?];
    let frame = reader.next_frame(&mut raw)?;
    ensure!(
        frame.width as usize == w && frame.height as usize == h,
        "use a still image"
    );
    let pixels = raw[..frame.buffer_size()]
        .chunks_exact(frame.color_type.samples())
        .map(|p| {
            let (l, a) = match p {
                [l] => (*l, 255),
                [l, a] => (*l, *a),
                [r, g, b, ..] => (
                    ((u16::from(*r) + u16::from(*g) + u16::from(*b)) / 3) as u8,
                    *p.get(3).unwrap_or(&255),
                ),
                _ => unreachable!(),
            };
            u16::from(255 - l) * u16::from(a) > 110 * 255
        })
        .collect();
    Ok((w, pixels))
}
fn groups(flags: impl Iterator<Item = bool>) -> Vec<(usize, usize)> {
    let mut spans = vec![];
    let mut start = None;
    for (i, on) in flags.chain([false]).enumerate() {
        if on {
            start.get_or_insert(i);
        } else if let Some(a) = start.take() {
            spans.push((a, i));
        }
    }
    spans
}
fn detect(w: usize, p: &[bool]) -> Result<Vec<Measure>> {
    let rows: Vec<_> = p.chunks_exact(w).collect();
    let lines: Vec<_> = groups(
        rows.iter()
            .map(|row| row.iter().filter(|&&b| b).count() * 5 > w * 2),
    )
    .into_iter()
    .map(|(a, b)| (a + b - 1) / 2)
    .collect();
    let mut bars = vec![];
    let mut skip = 0;
    for staff in lines.windows(5) {
        let top = staff[0];
        let bottom = staff[4];
        let gap = (bottom - top + 2) / 4;
        if top < skip
            || !(6..=100).contains(&gap)
            || staff
                .windows(2)
                .any(|pair| (pair[1] - pair[0]).abs_diff(gap) > gap / 5 + 1)
        {
            continue;
        }
        skip = bottom + 1;
        let extent = |x: usize| staff.iter().filter(|&&y| rows[y][x]).count() >= 4;
        let Some(left) = (0..w).find(|&x| extent(x)) else {
            continue;
        };
        let right = (left..w).rfind(|&x| extent(x)).unwrap();
        let mut edges = vec![left];
        // Stems typically stop before the fifth line. Require a full-height stroke.
        for (a, b) in groups((left..right).map(|x| (top..=bottom).all(|y| rows[y][x]))) {
            let x = left + (a + b) / 2;
            if x - edges[edges.len() - 1] > gap * 3 && right - x > gap * 3 {
                edges.push(x);
            }
        }
        edges.push(right);
        for pair in edges.windows(2) {
            ensure!(bars.len() < 64, "crop to 64 measures or fewer");
            let (x0, x1) = (pair[0], pair[1]);
            if x1 - x0 < gap * 3 {
                continue;
            }
            let mut hits = vec![];
            let a = top.saturating_sub(2 * gap);
            let b = (bottom + 2 * gap).min(rows.len() - 1);
            // Suppress staff lines and thin stems. Vote on compact filled
            // noteheads using short horizontal runs on adjacent scanlines.
            let mut votes = vec![0usize; (b - a + 1) * w];
            for y in a..=b {
                if staff.iter().any(|line| line.abs_diff(y) <= gap / 10) {
                    continue;
                }
                for (l, r) in groups(rows[y][x0..x1].iter().copied()) {
                    if (gap * 2 / 3..=gap * 2).contains(&(r - l)) {
                        votes[(y - a) * w + x0 + (l + r) / 2] = 1;
                    }
                }
            }
            let mut count = vec![0isize; w + 1];
            for y in a..=b {
                for x in x0..x1 {
                    if votes[(y - a) * w + x] == 1 {
                        count[x.saturating_sub(gap / 3)] += 1;
                        count[(x + gap / 3 + 1).min(w)] -= 1;
                    }
                }
            }
            let mut running = 0;
            for (l, r) in groups(count.into_iter().map(|n| {
                running += n;
                running >= ((gap * 2 / 5).max(3)) as isize
            })) {
                let x = (l + r) / 2;
                if x < x0 + gap || x + gap > x1 {
                    continue;
                }
                let ys: Vec<_> = (a..=b)
                    .filter(|&y| {
                        votes[(y - a) * w + x - gap / 2..=(y - a) * w + x + gap / 2].contains(&1)
                    })
                    .collect();
                if ys.is_empty() || ys.last().unwrap() - ys[0] > gap * 3 / 2 {
                    continue;
                }
                let y = (ys[0] + ys.last().unwrap()) / 2;
                let step = 2 + ((bottom as f64 - y as f64) * 2. / gap as f64).round() as i32;
                let key = 60
                    + 12 * step.div_euclid(7)
                    + [0, 2, 4, 5, 7, 9, 11][step.rem_euclid(7) as usize];
                let beat = ((x - x0) * 4 / (x1 - x0)).min(3);
                hits.push(Note {
                    key: key as u8,
                    at: beat * midi::PPQ,
                    len: midi::PPQ,
                    velocity: 80,
                    channel: 0,
                });
            }
            hits.sort_by_key(|n| (n.at, n.key));
            hits.dedup_by_key(|n| (n.at, n.key));
            ensure!(hits.len() <= 64, "crop a cleaner staff");
            bars.push(Measure {
                checked: false,
                notes: hits,
            });
        }
    }
    ensure!(!bars.is_empty(), "no horizontal five-line staff found");
    Ok(bars)
}
pub fn scan(src: &Path, page: usize, out: &Path) -> Result<()> {
    let bytes = raster(src, page)?;
    let (w, bits) = ink(&bytes)?;
    let review = Review {
        page_sha256: project::hash(&bytes),
        bpm: 120,
        bars: detect(w, &bits)?,
    };
    let mut mix = Mix::empty();
    mix.midi_track("Score")?;
    let body = include_str!("review.html")
        .replace("@WASM@", &STANDARD.encode(include_bytes!("player.wasm")))
        .replace("@MIX@", &serde_json::to_string(&mix)?)
        .replace("@GRID@", &serde_json::to_string(&Grid::default())?)
        .replace("@DATA@", &serde_json::to_string(&review)?)
        .replace("@PNG@", &STANDARD.encode(&bytes));
    fs::create_dir(out)?;
    save(out, "draft.json", &review)?;
    project::publish(&out.join("index.html"), false, |f| {
        Ok(f.write_all(body.as_bytes())?)
    })?;
    println!("{} measures need review", review.bars.len());
    Ok(())
}
pub fn import(draft: &Path, approved: &Path, out: &Path) -> Result<()> {
    let read = |p| -> Result<Review> {
        Ok(serde_json::from_slice(&project::read_file(
            p,
            1024 * 1024,
        )?)?)
    };
    let old = read(draft)?;
    let r = read(approved)?;
    ensure!(
        r.page_sha256 == old.page_sha256
            && r.bars.len() == old.bars.len()
            && (1..=64).contains(&r.bars.len()),
        "wrong page or measure count"
    );
    let mut m = Mix::empty();
    m.grid.bpm = r.bpm;
    m.grid.validate()?;
    m.midi_track("Score")?;
    let Source::Midi(p) = &mut m.nodes[0].source else {
        unreachable!()
    };
    p.length = BAR * r.bars.len();
    for (i, bar) in r.bars.into_iter().enumerate() {
        ensure!(
            bar.checked && bar.notes.len() <= 64,
            "review measure {}",
            i + 1
        );
        for mut n in bar.notes {
            ensure!(
                n.end() <= BAR && n.channel == 0,
                "note outside measure {}",
                i + 1
            );
            n.at += i * BAR;
            p.notes.push(n);
        }
    }
    ensure!(!p.notes.is_empty(), "no notes");
    p.notes.sort_by_key(|n| (n.at, n.key));
    p.validate(m.grid)?;
    m.publish_new(out)
}
