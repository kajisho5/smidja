//! 1 枚の画面。VOLUND の部品と仮の絵を、決めた場所に置く

use crate::song;
use volund::view::gait::{Gait, Walk};
use volund::view::gauge::{Gauge, Scale};
use volund::view::kit;
use volund::view::latch;
use volund::view::piece::{Key, Piece, Sound};
use volund::view::sheet::{ALARM, FAINT, GROUND, INK, MARKS, NAME, Sheet, Side, wide};
use volund::view::{Area, Point, at};

pub const SIZE: (f32, f32) = (1920.0, 1080.0);
const RATE: f32 = 48_000.0;
const FRAME: f32 = 1.0 / 60.0;

/// 置いた VOLUND の部品
struct Real {
    piece: Box<dyn Piece>,
    from: Point,
    /// 画面に見せる所（画面の座標）
    shown: Area,
    name: String,
    voice: usize,
}

/// 仮の絵。`ids` は docs/missing-parts.md の番号
struct Draft {
    area: Area,
    ids: &'static str,
    draw: Box<dyn Fn(&mut Sheet) + Send>,
}

#[derive(Default)]
pub struct Board {
    real: Vec<Real>,
    draft: Vec<Draft>,
    pub map: bool,
    /// 0 なら `SIZE`
    pub size: (f32, f32),
}

impl Board {
    /// 名前で選んだ部品を、そのままの大きさで置く
    pub fn part(&mut self, name: &'static str, x: f32, y: f32) -> &mut Self {
        let piece = make(name);
        let (w, h) = piece.size();
        self.put(piece, name, at(x, y), Area::of(0.0, 0.0, w, h))
    }
    /// 部品の `crop` の所だけを、その左上が (x, y) に来るように置く。小さい種類がない部品に使う
    pub fn cropped(&mut self, name: &'static str, x: f32, y: f32, crop: Area) -> &mut Self {
        self.put(make(name), name, at(x - crop.x0, y - crop.y0), crop)
    }
    /// 幅を選べるメーター
    pub fn gauge(&mut self, gauge: &Gauge, x: f32, y: f32, wide: f32) -> &mut Self {
        let piece = (gauge.make)(&Scale { unit: "dB", min: 0.0, max: 18.0, wide });
        let (w, h) = piece.size();
        self.put(piece, gauge.name, at(x, y), Area::of(0.0, 0.0, w, h))
    }
    /// 言葉を選べるタブ
    pub fn tabs(&mut self, gait: Gait, words: &'static [&'static str], x: f32, y: f32, long: f32, now: usize) -> &mut Self {
        let gap = long / words.len() as f32;
        let places = words.iter().enumerate().map(|(i, word)| (gap * i as f32, gap * i as f32 + wide(word, NAME))).collect();
        let tabs = Tabs { walk: Walk::new(gait, places, long, now), words, long };
        self.put(Box::new(tabs), "Gait", at(x, y), Area::of(0.0, 0.0, long, 40.0))
    }
    /// 幅を選べる入り切り
    pub fn switch(&mut self, x: f32, y: f32, on: bool) -> &mut Self {
        self.put(Box::new(Switch(on)), "Latch", at(x, y - 8.0), Area::of(0.0, 0.0, 24.0, 16.0))
    }
    fn put(&mut self, piece: Box<dyn Piece>, name: &str, from: Point, crop: Area) -> &mut Self {
        let shown = Area { x0: from.x + crop.x0, y0: from.y + crop.y0, x1: from.x + crop.x1, y1: from.y + crop.y1 };
        self.real.push(Real { piece, from, shown, name: name.into(), voice: song::ALL });
        self
    }
    /// 直前に置いた部品に、このトラックの音を聞かせる
    pub fn hears(&mut self, voice: usize) -> &mut Self {
        self.last().voice = voice;
        self
    }
    /// 直前に置いた部品に、キーを `times` 回送る
    pub fn key(&mut self, key: Key, times: usize) -> &mut Self {
        for _ in 0..times {
            assert!(self.last().piece.key(key, false), "{} は {key:?} を使わない", self.last().name);
        }
        self
    }
    fn last(&mut self) -> &mut Real {
        self.real.last_mut().expect("まだ部品を置いていない")
    }

    /// 仮の絵を足す
    pub fn draft(&mut self, ids: &'static str, area: Area, draw: impl Fn(&mut Sheet) + Send + 'static) -> &mut Self {
        self.draft.push(Draft { area, ids, draw: Box::new(draw) });
        self
    }

    /// 曲を `seconds` 秒流して、部品を動かす
    pub fn play(&mut self, seconds: f32) {
        let block = (RATE * FRAME) as usize;
        let mut sounds = vec![vec![0.0; block]; song::SILENCE + 1];
        for frame in 0..(seconds / FRAME) as usize {
            for (voice, sound) in sounds.iter_mut().enumerate() {
                for (i, to) in sound.iter_mut().enumerate() {
                    *to = song::sample(voice, (frame * block + i) as f32 / RATE);
                }
            }
            for real in &mut self.real {
                let sound = &sounds[real.voice];
                // 左右の差は、右だけを少し遅らせて作る
                let late: Vec<f32> = (0..block).map(|i| sound[i.saturating_sub(9)] * 0.86).collect();
                real.piece.hear(&Sound { left: sound, right: &late, rate: RATE });
                real.piece.step(FRAME);
            }
        }
    }

    fn draw_map(&self, to: &mut Sheet) {
        for real in &self.real {
            to.frame(real.shown.grown(-2.0), 1.0, FAINT);
            to.fitted(&real.name, at(real.shown.x0 + 7.0, real.shown.y0 + 15.0), MARKS, INK, Side::Left, real.shown.x1 - real.shown.x0 - 10.0);
        }
        for draft in self.draft.iter().filter(|draft| !draft.ids.is_empty()) {
            to.frame(draft.area.grown(-1.0), 2.0, ALARM);
        }
        for draft in self.draft.iter().filter(|draft| !draft.ids.is_empty()) {
            let long = wide(draft.ids, NAME) + 12.0;
            let tag = Area::of(draft.area.x0 + 1.0, draft.area.y0 + 1.0, long, 20.0);
            to.block(tag, ALARM);
            to.text(draft.ids, at(tag.x0 + 6.0, tag.y0 + 15.0), NAME, GROUND, Side::Left);
        }
    }
}

impl Piece for Board {
    fn size(&self) -> (f32, f32) {
        if self.size.0 > 0.0 { self.size } else { SIZE }
    }
    fn draw(&self, to: &mut Sheet) {
        to.faded(if self.map { 0.3 } else { 1.0 }, |to| {
            for draft in &self.draft {
                to.within(draft.area, |to| (draft.draw)(to));
            }
            for real in &self.real {
                to.within(real.shown, |to| to.shifted(real.from.x, real.from.y, |to| real.piece.draw(to)));
            }
        });
        if self.map {
            self.draw_map(to);
        }
    }
}

fn make(name: &str) -> Box<dyn Piece> {
    let entry = kit::ALL.iter().flat_map(|group| group.entries).find(|entry| entry.name[0] == name);
    (entry.unwrap_or_else(|| panic!("VOLUND に {name} という部品はない")).make)()
}


struct Tabs {
    walk: Walk,
    words: &'static [&'static str],
    long: f32,
}
impl Piece for Tabs {
    fn size(&self) -> (f32, f32) {
        (self.long, 40.0)
    }
    fn draw(&self, to: &mut Sheet) {
        to.shifted(0.0, 32.0, |to| self.walk.draw(to, self.words, &|_| 0.0));
    }
}

struct Switch(bool);
impl Piece for Switch {
    fn size(&self) -> (f32, f32) {
        (24.0, 16.0)
    }
    fn draw(&self, to: &mut Sheet) {
        to.shifted(1.0, 8.0, |to| latch::SLIDE.draw(&latch::SLIDE.start(self.0), 22.0, to));
    }
}
