//! 部品を書くための面。部品は `show` の 1 つの関数で、操作を受け取り、値を変え、描く。
//! 操作の宛先、つかんでいる物、Esc での取りやめ、キーの対象、動きは、ここがまとめて持つ

use crate::base::event::{Act, Button, Cursor, Event, Input, Key, Load, Mods, Node, Role, Say, Value};
use crate::base::ink::{Mark, Op, Place};
use crate::base::words::{Lang, Word};
use std::collections::BTreeMap;
use std::sync::Arc;
use volund::view::motion::Spring;
use volund::view::sheet::{INK, Shade, Side, wide};
use volund::view::{Area, Point, Type, at};

/// 描ける文字
pub trait Text {
    fn text(&self, lang: Lang) -> String;
}
impl Text for str {
    fn text(&self, _: Lang) -> String {
        self.into()
    }
}
impl Text for String {
    fn text(&self, _: Lang) -> String {
        self.clone()
    }
}
impl Text for Word {
    fn text(&self, lang: Lang) -> String {
        lang.of(*self).into()
    }
}
impl<T: Text + ?Sized> Text for &T {
    fn text(&self, lang: Lang) -> String {
        (**self).text(lang)
    }
}

/// 1 つの物に、今起きていること。場所は、その部品の中の座標
#[derive(Clone, Copy, Debug, Default)]
pub struct Hand {
    pub id: u64,
    /// ポインターが上にある
    pub over: bool,
    /// 押している、つかんでいる
    pub held: bool,
    /// キーの対象
    pub focus: bool,
    /// 今、つかんだ
    pub grab: bool,
    /// つかんだまま動かした
    pub moved: bool,
    pub by: Point,
    /// つかんでから 3 画素以上動いた
    pub far: bool,
    /// 今、離した
    pub done: bool,
    /// 動かさずに離した。または Enter・空白キー
    pub tap: bool,
    /// 2 回押し
    pub twice: bool,
    /// 右クリック・長押し
    pub menu: bool,
    pub turn: Point,
    /// 矢印キー。右と下が +
    pub nudge: Point,
    /// Home が −1、End が 1
    pub end: i32,
    pub delete: bool,
    /// ポインターの場所。キーで操作したときは、まんなか
    pub at: Point,
    /// つかんだ場所
    pub from: Point,
    pub mods: Mods,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Held {
    pub id: u64,
    from: Point,
    last: Point,
    far: bool,
}

pub struct Ui {
    pub lang: Lang,
    /// 始まってからの秒数。`Part::live` が true の間だけ進む
    pub time: f64,
    /// この回で進んだ秒数
    pub dt: f32,
    /// ポインターの絵
    pub cursor: Cursor,
    root: Area,
    area: Area,
    origin: Point,
    clip: Area,
    fade: f32,
    layer: u8,
    path: u64,
    index: usize,
    off: bool,
    inside: bool,
    pub(crate) ops: Vec<Mark>,
    pub(crate) nodes: Vec<Node>,
    pub(crate) says: Vec<Say>,
    pub(crate) event: Option<Event>,
    pub(crate) hot: Option<u64>,
    pub(crate) used: bool,
    burst: Option<(&'static str, usize)>,
    pub(crate) moving: bool,
    pub(crate) twins: Vec<Word>,
    // 次の回へ持ち越す物
    pub(crate) held: Option<Held>,
    pub(crate) focus: Option<u64>,
    /// キーで動いている間だけ、対象の印を出す
    pub(crate) ring: bool,
    pub(crate) pointer: Option<Point>,
    pub(crate) under: Option<u64>,
    pub carry: Option<Load>,
    pub board: Option<Load>,
    /// 文字を打っている欄と、打ち始める前の文字、数値の打ちかけ、変換中の文字
    pub(crate) typing: Option<u64>,
    pub(crate) old: String,
    pub(crate) draft: String,
    pub(crate) compose: String,
    springs: BTreeMap<u64, Spring>,
    notes: BTreeMap<u64, f32>,
}

impl Held {
    pub fn new(id: u64, from: Point) -> Self {
        Held { id, from, last: from, far: false }
    }
    pub fn reach(&mut self, p: Point) {
        self.far |= (p.x - self.from.x).hypot(p.y - self.from.y) >= 3.0;
    }
    pub fn follow(&mut self, p: Point) {
        self.last = p;
    }
}

fn mix(path: u64, name: &str, at: usize) -> u64 {
    let step = |hash: u64, b: u8| (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    at.to_le_bytes().into_iter().fold(name.bytes().fold(path ^ 0xcbf2_9ce4_8422_2325, step), step)
}
fn less(a: Point, b: Point) -> Point {
    at(a.x - b.x, a.y - b.y)
}

impl Ui {
    pub(crate) fn new(wide: f32, high: f32) -> Self {
        let root = Area::of(0.0, 0.0, wide, high);
        Ui {
            lang: Lang::En,
            time: 0.0,
            dt: 0.0,
            cursor: Cursor::Arrow,
            root,
            area: root,
            origin: at(0.0, 0.0),
            clip: root,
            fade: 1.0,
            layer: 0,
            path: 0,
            index: 0,
            off: false,
            inside: false,
            ops: Vec::new(),
            nodes: Vec::new(),
            says: Vec::new(),
            event: None,
            hot: None,
            used: false,
            burst: None,
            moving: false,
            twins: Vec::new(),
            held: None,
            focus: None,
            ring: false,
            pointer: None,
            under: None,
            carry: None,
            board: None,
            typing: None,
            old: String::new(),
            draft: String::new(),
            compose: String::new(),
            springs: BTreeMap::new(),
            notes: BTreeMap::new(),
        }
    }
    pub(crate) fn resize(&mut self, wide: f32, high: f32) {
        self.root = Area::of(0.0, 0.0, wide, high);
    }

    /// 1 回分の準備
    pub(crate) fn begin(&mut self, event: Option<Event>, dt: f32) {
        (self.area, self.origin, self.clip, self.fade, self.layer, self.path, self.index) = (self.root, at(0.0, 0.0), self.root, 1.0, 0, 0, 0);
        (self.off, self.inside, self.used, self.burst, self.moving, self.cursor) = (false, false, false, None, false, Cursor::Arrow);
        (self.event, self.dt) = (event, dt);
        self.ops.clear();
        self.nodes.clear();
        self.twins.clear();
    }
    pub(crate) fn end(&mut self) {
        self.ops.sort_by_key(|mark| mark.layer);
        if let Some((name, at)) = self.burst.take() {
            self.says.push(Say { name, at, act: Act::Done });
        }
        self.event = None;
    }

    /// 使える広さ。左上が (0, 0)
    pub fn area(&self) -> Area {
        self.area
    }
    /// 画面全体（小さな画面やメニューを置くとき）。今の座標で
    pub fn whole(&self) -> Area {
        Area { x0: -self.origin.x, y0: -self.origin.y, x1: self.root.x1 - self.origin.x, y1: self.root.y1 - self.origin.y }
    }
    /// 見えている所。長い一覧や波形で、描く量を減らす（FD-12）
    pub fn seen(&self) -> Area {
        Area { x0: self.clip.x0 - self.origin.x, y0: self.clip.y0 - self.origin.y, x1: self.clip.x1 - self.origin.x, y1: self.clip.y1 - self.origin.y }
    }

    // ---- 入れ子 ----

    /// `area` の中に別の部品を置く。中の座標は (0, 0) から。同じ物を並べるときは `at` で見分ける
    pub fn put<R>(&mut self, at_: usize, area: Area, draw: impl FnOnce(&mut Self) -> R) -> R {
        let before = (self.area, self.origin);
        self.area = Area::of(0.0, 0.0, area.w(), area.h());
        self.origin = at(self.origin.x + area.x0, self.origin.y + area.y0);
        let out = self.scope(at_, draw);
        (self.area, self.origin) = before;
        out
    }
    /// 同じ名前の物を並べるとき、番号で見分ける。通知の `at` もこの番号になる
    pub fn scope<R>(&mut self, at: usize, draw: impl FnOnce(&mut Self) -> R) -> R {
        let before = (self.path, self.index);
        (self.path, self.index) = (mix(self.path, "", at), at);
        let out = draw(self);
        (self.path, self.index) = before;
        out
    }
    /// 名前で入れ子にする。通知の番号は変えない
    pub fn part<R>(&mut self, name: &'static str, draw: impl FnOnce(&mut Self) -> R) -> R {
        let before = self.path;
        self.path = mix(self.path, name, 0);
        let out = draw(self);
        self.path = before;
        out
    }
    /// `area` の外を切り抜く
    pub fn within<R>(&mut self, area: Area, draw: impl FnOnce(&mut Self) -> R) -> R {
        let before = self.clip;
        self.clip = self.put_area(area).cut(&self.clip);
        if self.clip.x1 < self.clip.x0 || self.clip.y1 < self.clip.y0 {
            self.clip = Area::of(before.x0, before.y0, 0.0, 0.0);
        }
        let out = draw(self);
        self.clip = before;
        out
    }
    pub fn faded<R>(&mut self, by: f32, draw: impl FnOnce(&mut Self) -> R) -> R {
        let before = self.fade;
        self.fade *= by.clamp(0.0, 1.0);
        let out = draw(self);
        self.fade = before;
        out
    }
    /// 使えない状態にする。35% の濃さになり、操作を受けない
    pub fn off<R>(&mut self, off: bool, draw: impl FnOnce(&mut Self) -> R) -> R {
        let before = self.off;
        let first = off && !before;
        self.off |= off;
        let out = if first { self.faded(0.35, draw) } else { draw(self) };
        self.off = before;
        out
    }
    /// 手前に重ねる（メニュー、小さな画面、吹き出し）。切り抜きを外す
    pub fn above<R>(&mut self, draw: impl FnOnce(&mut Self) -> R) -> R {
        let before = (self.clip, self.inside);
        self.layer += 1;
        (self.clip, self.inside) = (self.root, false);
        let out = draw(self);
        self.layer -= 1;
        (self.clip, self.inside) = before;
        out
    }
    pub(crate) fn scrolled<R>(&mut self, area: Area, shift: Point, draw: impl FnOnce(&mut Self) -> R) -> R {
        let before = (self.origin, self.inside);
        self.within(area, |ui| {
            ui.origin = at(ui.origin.x + area.x0 - shift.x, ui.origin.y + area.y0 - shift.y);
            ui.inside = true;
            let out = draw(ui);
            (ui.origin, ui.inside) = before;
            out
        })
    }

    // ---- 操作 ----

    pub fn id(&self, name: &str) -> u64 {
        mix(self.path, name, usize::MAX)
    }
    /// 操作できる物を置き、今起きていることを受け取る。`name` は読み上げと通知に使う。
    /// 後から置いた物が手前。つかむ・離す・押すの通知は、ここが出す
    pub fn hand(&mut self, name: Word, area: Area, role: Role) -> Hand {
        self.hand_for(name, area, role, &[])
    }
    fn hand_for(&mut self, name: Word, area: Area, role: Role, takes: &'static [&'static str]) -> Hand {
        let id = self.id(name[0]);
        if self.nodes.iter().any(|node| node.id == id) {
            self.twins.push(name);
        }
        let shown = self.put_area(area).cut(&self.clip);
        let shown = if shown.x1 <= shown.x0 || shown.y1 <= shown.y0 { Area::of(shown.x0, shown.y0, 0.0, 0.0) } else { shown };
        self.nodes.push(Node { id, name, at: self.index, role, area: shown, full: self.put_area(area), layer: self.layer, off: self.off, inside: self.inside, value: String::new(), takes });
        let mut hand = Hand { id, at: area.mid(), from: area.mid(), focus: self.focus == Some(id), ..Hand::default() };
        if self.off {
            hand.focus = false;
            return hand;
        }
        let local = |p: Point, ui: &Self| less(p, ui.origin);
        if let Some(p) = self.pointer {
            hand.at = local(p, self);
            hand.over = self.under == Some(id);
        }
        if let Some(held) = self.held.filter(|held| held.id == id) {
            (hand.held, hand.from, hand.far) = (true, local(held.from, self), held.far);
        }
        let Some(event) = self.event.clone().filter(|_| self.hot == Some(id) && !self.used) else { return hand };
        hand.mods = event.mods;
        let index = self.index;
        let mut say = |act| self.says.push(Say { name: name[0], at: index, act });
        let grabs = role.drags();
        self.used = true;
        match event.input {
            Input::Down { button: Button::Right, .. } => {
                hand.menu = true;
                say(Act::Menu);
            }
            Input::Down { taps, .. } => {
                (hand.grab, hand.twice) = (true, taps == 2);
                if grabs {
                    say(Act::Grab);
                }
            }
            Input::Move(_) => {
                if let Some(held) = self.held {
                    (hand.moved, hand.by) = (true, less(self.pointer.unwrap_or(held.last), held.last));
                }
            }
            Input::Up(p) => {
                let near = shown.grown(8.0).has(p);
                (hand.done, hand.tap) = (true, if grabs { !hand.far } else { near });
                if grabs {
                    self.burst = Some((name[0], index));
                } else if hand.tap && role == Role::Press {
                    say(Act::Press);
                }
            }
            Input::Wheel { turn, .. } => {
                hand.turn = turn;
                if grabs {
                    say(Act::Grab);
                    self.burst = Some((name[0], index));
                }
            }
            Input::Key(key) if role != Role::Field && self.typing != Some(id) => {
                hand.at = area.mid();
                match key {
                    Key::Enter | Key::Char(' ') => {
                        hand.tap = true;
                        if role == Role::Press {
                            say(Act::Press);
                        }
                    }
                    Key::Left if grabs => hand.nudge.x = -1.0,
                    Key::Right if grabs => hand.nudge.x = 1.0,
                    Key::Up if grabs => hand.nudge.y = -1.0,
                    Key::Down if grabs => hand.nudge.y = 1.0,
                    Key::Home if grabs => hand.end = -1,
                    Key::End if grabs => hand.end = 1,
                    Key::Delete | Key::Backspace if grabs => hand.delete = true,
                    _ => self.used = false,
                }
                if grabs && self.used && !hand.tap {
                    self.says.push(Say { name: name[0], at: index, act: Act::Grab });
                    self.burst = Some((name[0], index));
                }
            }
            _ => self.used = false,
        }
        hand
    }
    /// 直前に置いた物の、読み上げる値
    pub fn value(&mut self, text: impl Text) {
        let text = text.text(self.lang);
        if let Some(node) = self.nodes.last_mut() {
            node.value = text;
        }
    }
    /// 値が変わったことを知らせる
    pub fn change(&mut self, name: Word, value: Value) {
        self.tell(name[0], Act::Change(value));
    }
    pub fn tell(&mut self, name: &'static str, act: Act) {
        self.says.push(Say { name, at: self.index, act });
    }
    /// 引いてきた物を落とせる場所。落とせる物が上にある間は `true`、落としたら `Load`
    pub fn drop(&mut self, name: Word, area: Area, takes: &'static [&'static str]) -> (bool, Option<Load>) {
        let hand = self.hand_for(name, area, Role::Drop, takes);
        let over = hand.over && self.carry.as_ref().is_some_and(|load| takes.contains(&load.kind));
        if self.carry.is_some() && hand.over && !over {
            self.cursor = Cursor::No;
        }
        let load = if hand.done && over { self.carry.take() } else { None };
        if let Some(load) = &load {
            self.tell(name[0], Act::Drop(load.clone()));
        }
        (over && load.is_none(), load)
    }
    /// 部品のどこにキーの対象があっても効くショートカット。文字を打っている間は効かない
    pub fn hit(&mut self, key: Key) -> bool {
        let typing = self.focus.is_some_and(|id| self.typing == Some(id));
        let hit = !self.used && !self.off && matches!(&self.event, Some(Event { input: Input::Key(k), mods }) if *k == key && !mods.main() && !mods.alt) && (!typing || matches!(key, Key::Escape));
        self.used |= hit;
        hit
    }
    /// Ctrl/Cmd と一緒に押す文字
    pub fn combo(&mut self, letter: char) -> bool {
        let hit = !self.used && !self.off && matches!(&self.event, Some(Event { input: Input::Key(Key::Char(c)), mods }) if c.eq_ignore_ascii_case(&letter) && mods.main());
        self.used |= hit;
        hit
    }
    /// 今届いた操作。文字の入力欄など、`hand` で足りない部品だけが使う
    pub fn event(&self) -> Option<&Event> {
        self.event.as_ref().filter(|_| !self.used)
    }
    /// `event` で受けた操作を使った
    pub fn take(&mut self) {
        self.used = true;
    }
    /// 一緒に押しているキー
    pub fn mods(&self) -> Mods {
        self.event.as_ref().map_or(Mods::NONE, |event| event.mods)
    }
    /// ポインターの場所。`area` の中にあるときだけ
    pub fn pointer(&self, area: Area) -> Option<Point> {
        self.pointer.filter(|&p| self.put_area(area).cut(&self.clip).has(p)).map(|p| less(p, self.origin))
    }
    pub fn focus_on(&mut self, id: u64) {
        self.focus = Some(id);
    }

    /// キーで動いていて、対象の印を出すとき
    pub fn ring_shown(&self) -> bool {
        self.ring
    }
    /// この番号の欄に、今打っているか
    pub fn is_typing(&self, id: u64) -> bool {
        self.typing == Some(id)
    }
    /// 次から `name` の欄に打ち始める。2 回押しでの改名など
    pub fn type_into(&mut self, name: &str, text: &str) {
        let id = self.id(name);
        self.draft = text.into();
        self.start_typing(id, true);
        self.focus = Some(id);
    }

    // ---- 動き ----

    /// `goal` へ向かって動く値。最初は `goal` から始まる。`pace` は秒
    pub fn ease(&mut self, key: &str, goal: f32, pace: f32) -> f32 {
        let (id, dt) = (self.id(key), self.dt);
        let spring = self.springs.entry(id).or_insert(Spring::new(goal));
        self.moving |= spring.go(goal, pace, 0.002, dt);
        spring.at
    }
    /// 行き過ぎて揺れながら `goal` へ動く値。ボタンの線に使う
    pub fn swing(&mut self, key: &str, goal: f32) -> f32 {
        let (id, dt) = (self.id(key), self.dt);
        let spring = self.springs.entry(id).or_insert(Spring::new(goal));
        self.moving |= spring.swing(goal, 4.0, 0.075, 0.04, dt);
        spring.at
    }
    /// 動く値を、今すぐ `at` に置く
    pub fn jump(&mut self, key: &str, at: f32) {
        let id = self.id(key);
        self.springs.insert(id, Spring::new(at));
    }
    /// 開閉やスクロールの位置など、曲の中身ではない小さな状態
    pub fn note(&self, key: &str) -> f32 {
        self.notes.get(&self.id(key)).copied().unwrap_or(0.0)
    }
    pub fn set_note(&mut self, key: &str, value: f32) {
        self.notes.insert(self.id(key), value);
    }
    /// まだ動いている。次の画面更新でもう一度描く
    pub fn again(&mut self) {
        self.moving = true;
    }

    // ---- 描く ----

    fn put_at(&self, p: Point) -> Point {
        at(p.x + self.origin.x, p.y + self.origin.y)
    }
    fn put_area(&self, area: Area) -> Area {
        Area { x0: area.x0 + self.origin.x, y0: area.y0 + self.origin.y, x1: area.x1 + self.origin.x, y1: area.y1 + self.origin.y }
    }
    fn mark(&mut self, op: Op, shade: Shade) {
        let mark = Mark { op, shade, clip: self.clip, fade: self.fade, layer: self.layer, cut: false };
        if mark.is_seen() {
            self.ops.push(mark);
        }
    }
    pub fn line(&mut self, a: Point, b: Point, thick: f32, shade: Shade) {
        self.mark(Op::Line(self.put_at(a), self.put_at(b), thick), shade);
    }
    /// つまみの輪。左下から時計回りの 270 度のうち、`from` から `to`（0〜1）まで
    pub fn ring(&mut self, mid: Point, r: f32, from: f32, to: f32, thick: f32, shade: Shade) {
        if to - from > 0.0005 {
            self.mark(Op::Ring { mid: self.put_at(mid), r, from, to, thick }, shade);
        }
    }
    /// 真上を 0 とした 1 周のうち、`from` から `to` まで
    pub fn arc(&mut self, mid: Point, r: f32, from: f32, to: f32, thick: f32, shade: Shade) {
        if to - from > 0.0005 {
            self.mark(Op::Arc { mid: self.put_at(mid), r, from, to, thick }, shade);
        }
    }
    pub fn path(&mut self, points: impl IntoIterator<Item = Point>, thick: f32, shade: Shade) {
        let points: Vec<_> = points.into_iter().map(|p| self.put_at(p)).collect();
        if points.len() > 1 {
            self.mark(Op::Path(points, thick), shade);
        }
    }
    /// 場所ごとに太さの違う線
    pub fn taper(&mut self, points: impl IntoIterator<Item = (Point, f32)>, shade: Shade) {
        let points: Vec<_> = points.into_iter().map(|(p, thick)| (self.put_at(p), thick)).collect();
        if points.len() > 1 {
            self.mark(Op::Taper(points), shade);
        }
    }
    pub fn fill(&mut self, points: impl IntoIterator<Item = Point>, shade: Shade) {
        let points: Vec<_> = points.into_iter().map(|p| self.put_at(p)).collect();
        if points.len() > 2 {
            self.mark(Op::Fill(points), shade);
        }
    }
    /// 横に伸びる帯。各点の上の端と下の端
    pub fn band(&mut self, ends: impl IntoIterator<Item = [Point; 2]>, shade: Shade) {
        let ends: Vec<_> = ends.into_iter().map(|ends| ends.map(|p| self.put_at(p))).collect();
        if ends.len() > 1 {
            self.mark(Op::Band(ends), shade);
        }
    }
    pub fn block(&mut self, area: Area, shade: Shade) {
        if area.x1 > area.x0 && area.y1 > area.y0 {
            self.mark(Op::Block(self.put_area(area)), shade);
        }
    }
    /// 枠。`thick` は内側へ伸びる
    pub fn frame(&mut self, area: Area, thick: f32, shade: Shade) {
        if area.x1 > area.x0 && area.y1 > area.y0 {
            self.mark(Op::Frame(self.put_area(area), thick), shade);
        }
    }
    pub fn dot(&mut self, mid: Point, r: f32, shade: Shade) {
        if r > 0.05 {
            self.mark(Op::Dot(self.put_at(mid), r), shade);
        }
    }
    /// つかめる点。白い輪
    pub fn knot(&mut self, mid: Point, r: f32, shade: Shade) {
        self.dot(mid, r, shade);
        self.dot(mid, r * 0.45, volund::view::sheet::GROUND);
    }
    /// 四角い升目。`dense` は左上から行ごとの濃さ（0〜255）
    pub fn cells(&mut self, area: Area, columns: usize, dense: Vec<u8>, shade: Shade) {
        if columns > 0 && dense.len() >= columns {
            self.mark(Op::Cells { area: self.put_area(area), columns, dense: Arc::from(dense) }, shade);
        }
    }
    /// 文字。`p` は左端・まんなか・右端の、文字の下の線の上
    pub fn text(&mut self, text: impl Text, p: Point, how: Type, shade: Shade, side: Side) {
        let text = text.text(self.lang);
        if !text.is_empty() {
            self.mark(Op::Text { text, from: self.put_at(p), how, side }, shade);
        }
    }
    /// `area` の高さのまんなかに置く文字。幅に入らなければ、終わりを … にする
    pub fn fit(&mut self, text: impl Text, area: Area, how: Type, shade: Shade, side: Side) {
        let full = text.text(self.lang);
        let mut short = full.clone();
        let mut keep = full.chars().count();
        while wide(&short, how) > area.w().max(1.0) + 0.5 && keep > 0 {
            keep -= 1;
            short = full.chars().take(keep).collect::<String>().trim_end().to_string() + "…";
        }
        let x = match side {
            Side::Left => area.x0,
            Side::Middle => area.mid().x,
            Side::Right => area.x1,
        };
        let cut = short != full;
        let before = self.ops.len();
        self.text(short, at(x, area.mid().y + how.size * 0.355), how, shade, side);
        if self.ops.len() > before {
            self.ops[before].cut = cut;
        }
    }
    /// 折り返す文字。英語は語の間、日本語は文字の間で折り返す。使った高さを返す
    pub fn lines(&mut self, text: impl Text, area: Area, how: Type, shade: Shade) -> f32 {
        let step = (how.size * 1.45).round();
        let lines = wrap(&text.text(self.lang), how, area.w());
        for (i, line) in lines.iter().enumerate() {
            self.text(line, at(area.x0, area.y0 + step * (i as f32 + 0.76)), how, shade, Side::Left);
        }
        step * lines.len() as f32
    }
    /// キーの対象の印。左に短い線を立てる
    pub fn focus_mark(&mut self, hand: &Hand, area: Area) {
        if hand.focus && self.ring {
            let long = (area.h() * 0.5).clamp(6.0, 14.0);
            self.line(at(area.x0 + 1.5, area.mid().y - long * 0.5), at(area.x0 + 1.5, area.mid().y + long * 0.5), 3.0, INK);
        }
    }
}

/// 幅に収まるように行に分ける
pub fn wrap(text: &str, how: Type, long: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for part in text.split('\n') {
        let (mut line, mut word) = (String::new(), String::new());
        let mut flush = |line: &mut String, word: &mut String| {
            if wide(&format!("{line}{word}").trim_end().to_string(), how) > long && !line.is_empty() {
                lines.push(line.trim_end().to_string());
                line.clear();
            }
            line.push_str(word);
            word.clear();
        };
        for c in part.chars() {
            let square = c as u32 >= 0x2e80;
            let sticks = "、。，．」』）】！？ーぁぃぅぇぉっゃゅょァィゥェォッャュョ".contains(c);
            if square && !sticks {
                flush(&mut line, &mut word);
            }
            word.push(c);
            if c == ' ' || square {
                if square && !sticks {
                    continue; // 次の文字が行頭に置けない字なら、一緒に運ぶ
                }
                flush(&mut line, &mut word);
            }
        }
        flush(&mut line, &mut word);
        lines.push(line.trim_end().to_string());
    }
    lines
}
