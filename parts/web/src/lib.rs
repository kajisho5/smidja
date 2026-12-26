//! 部品をブラウザの canvas に載せる。JavaScript とは、数と、共有メモリの文字だけでやり取りする

use smidja_parts::base::event::{Act, Button, Event, Input, Key, Mods, Value};
use smidja_parts::base::part::Rig;
use smidja_parts::base::words::Lang;
use smidja_parts::genre;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use volund::view::at;
use volund::view::piece::{Piece, Stage};
use volund::view::sheet::{DARK, LIGHT, Sheet};

/// `Stage` に渡した後も、右ボタンや文字の入力を部品へ直接送れるように、2 か所から持つ
#[derive(Clone)]
struct Shared(Arc<Mutex<Rig>>);
impl Shared {
    fn with<R>(&self, run: impl FnOnce(&mut Rig) -> R) -> R {
        run(&mut self.0.lock().expect("ほかで止まった部品"))
    }
}
impl Piece for Shared {
    fn size(&self) -> (f32, f32) {
        self.with(|rig| rig.size())
    }
    fn draw(&self, to: &mut Sheet) {
        self.with(|rig| rig.draw(to));
    }
    fn step(&mut self, seconds: f32) -> bool {
        self.with(|rig| rig.step(seconds))
    }
}

struct Slot {
    rig: Shared,
    stage: Stage,
    pixels: Vec<u32>,
}
#[derive(Default)]
struct Desk {
    slots: Vec<Option<Slot>>,
    /// 文字の受け渡し
    text: Vec<u8>,
}
thread_local!(static DESK: RefCell<Desk> = RefCell::default());

fn desk<R>(run: impl FnOnce(&mut Desk) -> R) -> R {
    DESK.with(|desk| run(&mut desk.borrow_mut()))
}
fn slot<R: Default>(id: usize, run: impl FnOnce(&mut Slot) -> R) -> R {
    desk(|desk| desk.slots.get_mut(id).and_then(Option::as_mut).map(run).unwrap_or_default())
}

/// 文字を置く場所を `long` バイト用意する
#[unsafe(no_mangle)]
extern "C" fn room(long: usize) -> *mut u8 {
    desk(|desk| {
        desk.text = vec![0; long];
        desk.text.as_mut_ptr()
    })
}
#[unsafe(no_mangle)]
extern "C" fn text_at() -> *const u8 {
    desk(|desk| desk.text.as_ptr())
}
fn give(text: String) -> usize {
    desk(|desk| {
        desk.text = text.into_bytes();
        desk.text.len()
    })
}
fn told() -> String {
    desk(|desk| String::from_utf8_lossy(&desk.text).into_owned())
}

/// 部品の一覧。1 行が「番号、英語名、日本語名、種類（日本語）…」
#[unsafe(no_mangle)]
extern "C" fn list() -> usize {
    let row = |entry: &smidja_parts::base::part::Entry| [entry.id, entry.name[0], entry.name[1]].into_iter().chain(entry.kinds.iter().map(|kind| kind.name[1])).collect::<Vec<_>>().join("\t");
    give(genre::ALL.iter().flat_map(|genre| genre.1).map(row).collect::<Vec<_>>().join("\n"))
}

/// 部品を載せる。`wide` は使える横幅。返す番号で、ほかの操作をする
#[unsafe(no_mangle)]
extern "C" fn open(entry: usize, kind: usize, ja: bool, light: bool, wide: f32, dense: f32) -> usize {
    let entry = genre::ALL.iter().flat_map(|genre| genre.1).nth(entry).expect("ない部品");
    let mut rig = (entry.kinds[kind].make)().lang(if ja { Lang::Ja } else { Lang::En });
    let ((w, h), least) = (rig.size(), rig.least());
    if w > wide && least.0 < w {
        rig = rig.resize(least.0.max(wide), h);
    }
    rig.heard();
    let rig = Shared(Arc::new(Mutex::new(rig)));
    let stage = Stage::new(Box::new(rig.clone()), if light { LIGHT } else { DARK }, dense);
    let one = Slot { rig, pixels: vec![0; stage.width * stage.height], stage };
    desk(|desk| match desk.slots.iter().position(Option::is_none) {
        Some(id) => {
            desk.slots[id] = Some(one);
            id
        }
        None => {
            desk.slots.push(Some(one));
            desk.slots.len() - 1
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn close(id: usize) {
    desk(|desk| desk.slots[id] = None);
}
#[unsafe(no_mangle)]
extern "C" fn wide(id: usize) -> usize {
    slot(id, |slot| slot.stage.width)
}
#[unsafe(no_mangle)]
extern "C" fn high(id: usize) -> usize {
    slot(id, |slot| slot.stage.height)
}
#[unsafe(no_mangle)]
extern "C" fn pixels(id: usize) -> *const u32 {
    desk(|desk| desk.slots[id].as_ref().map_or(std::ptr::null(), |slot| slot.pixels.as_ptr()))
}
/// 時間を進めて描く。1 は絵が変わった、2 はまだ動いている
#[unsafe(no_mangle)]
extern "C" fn step(id: usize, seconds: f32) -> u32 {
    slot(id, |slot| {
        let moving = slot.stage.step(seconds);
        let painted = slot.stage.paint(&mut slot.pixels).4 > 0;
        u32::from(painted) | u32::from(moving) << 1
    })
}
/// そこを指で引いたら、ページを送らずに部品を動かすか
#[unsafe(no_mangle)]
extern "C" fn grabs(id: usize, x: f32, y: f32) -> bool {
    slot(id, |slot| slot.rig.with(|rig| rig.grabs(at(x, y))))
}
fn mods(bits: u32) -> Mods {
    Mods { shift: bits & 1 > 0, ctrl: bits & 2 > 0, alt: bits & 4 > 0, cmd: bits & 8 > 0 }
}
/// 0 通る、1 押す、2 動かす、3 離す、4 出る、5 ホイール（a, b）、6 広げる（a）、7 右ボタン
#[unsafe(no_mangle)]
extern "C" fn touch(id: usize, what: u32, x: f32, y: f32, a: f32, b: f32, bits: u32) -> bool {
    let p = at(x, y);
    let input = match what {
        0 => Input::Over(p),
        1 => Input::Down { at: p, button: Button::Left, taps: a as u32 },
        2 => Input::Move(p),
        3 => Input::Up(p),
        4 => Input::Leave,
        5 => Input::Wheel { at: p, turn: at(a, b) },
        6 => Input::Pinch { at: p, by: a },
        _ => Input::Down { at: p, button: Button::Right, taps: 1 },
    };
    slot(id, |slot| slot.rig.with(|rig| rig.send(Event { input, mods: mods(bits) })))
}
/// `code` は 0〜10 が決まったキー、それより上は文字
#[unsafe(no_mangle)]
extern "C" fn key(id: usize, code: u32, bits: u32) -> bool {
    const KEYS: [Key; 11] = [Key::Left, Key::Right, Key::Up, Key::Down, Key::Home, Key::End, Key::Tab, Key::Enter, Key::Escape, Key::Backspace, Key::Delete];
    let Some(key) = KEYS.get(code as usize).copied().or(char::from_u32(code).map(Key::Char)) else { return false };
    slot(id, |slot| slot.rig.with(|rig| rig.send(Event { input: Input::Key(key), mods: mods(bits) })))
}
/// `room` に置いた文字を打つ。`draft` は変換中
#[unsafe(no_mangle)]
extern "C" fn write(id: usize, draft: bool) -> bool {
    let text = told();
    let input = if draft { Input::Compose(text) } else { Input::Text(text) };
    slot(id, |slot| slot.rig.with(|rig| rig.send(Event { input, mods: Mods::NONE })))
}
#[unsafe(no_mangle)]
extern "C" fn writes(id: usize) -> bool {
    slot(id, |slot| slot.rig.with(|rig| rig.writes()))
}
/// 部品から出た最後の通知
#[unsafe(no_mangle)]
extern "C" fn heard(id: usize) -> usize {
    let (says, ja) = slot(id, |slot| {
        slot.rig.with(|rig| {
            let says = rig.heard();
            let names: Vec<_> = rig.nodes().iter().map(|node| node.name).collect();
            (says, names)
        })
    });
    let one = says.iter().rev().find(|say| !matches!(say.act, Act::Grab | Act::Done));
    give(one.map_or(String::new(), |say| {
        let act = match &say.act {
            Act::Grab | Act::Done => String::new(),
            Act::Cancel => "取りやめた".into(),
            Act::Press => "押した".into(),
            Act::Menu => "右クリック".into(),
            Act::Drop(load) => format!("落とした {}", load.what),
            Act::Change(Value::Number(v)) => format!("{v:.3}"),
            Act::Change(Value::On(on)) => if *on { "オン" } else { "オフ" }.into(),
            Act::Change(Value::Pick(i)) => format!("{} 番目", i + 1),
            Act::Change(Value::Text(text)) => format!("「{}」", text.chars().take(40).collect::<String>()),
            Act::Change(Value::Pair(a, b)) => format!("{a:.3} と {b:.3}"),
        };
        format!("{}\t{}\t{act}", ja.iter().find(|name| name[0] == say.name).map_or(say.name, |name| name[1]), say.at)
    }))
}
