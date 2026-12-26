//! 部品の約束と、部品を動かす台

use crate::base::event::{Act, Button, Event, Input, Key, Load, Mods, Node, Role, Say};
use crate::base::ink::{Mark, Place};
use crate::base::ui::{Held, Ui};
use crate::base::words::{Lang, Word};
use volund::view::piece::{Phase, Piece, Touch};
use volund::view::sheet::Sheet;
use volund::view::{Point, at};

/// 部品 1 つ。値は構造体の中に持ち、外から自由に書ける。
/// Esc で取りやめるとき、つかむ前の自分へ戻すので `Clone` が要る
pub trait Part: Clone + Send + 'static {
    /// 標準の大きさ
    fn size(&self) -> (f32, f32);
    /// これより小さくできない大きさ
    fn least(&self) -> (f32, f32) {
        self.size()
    }
    /// 操作を受け取り、値を変え、描く
    fn show(&mut self, ui: &mut Ui);
    /// 触らなくても動き続ける（再生中、録音中、処理中）
    fn live(&self) -> bool {
        false
    }
}

/// カタログの 1 行
pub struct Entry {
    /// docs/parts.md の番号
    pub id: &'static str,
    pub name: Word,
    pub kinds: &'static [Kind],
}
/// 種類。名前の日本語は docs/parts.md の「種類」と同じ
pub struct Kind {
    pub name: Word,
    pub make: fn() -> Rig,
}

/// カタログを書く
#[macro_export]
macro_rules! catalog {
    ($($id:literal $name:expr => { $($kind:expr => $make:expr),* $(,)? })*) => {
        pub const ALL: &[$crate::base::part::Entry] = &[$($crate::base::part::Entry {
            id: $id, name: $name, kinds: &[$($crate::base::part::Kind { name: $kind, make: || $make }),*],
        }),*];
    };
}

struct Host<P> {
    part: P,
    before: Option<P>,
    ui: Ui,
}

trait Live: Send {
    fn pass(&mut self, event: Option<Event>, dt: f32);
    fn keep(&mut self, on: bool);
    fn back(&mut self);
    fn live(&self) -> bool;
    fn least(&self) -> (f32, f32);
    fn ui(&self) -> &Ui;
    fn ui_mut(&mut self) -> &mut Ui;
}
impl<P: Part> Live for Host<P> {
    fn pass(&mut self, event: Option<Event>, dt: f32) {
        self.ui.begin(event, dt);
        self.part.show(&mut self.ui);
        self.ui.end();
    }
    fn keep(&mut self, on: bool) {
        self.before = on.then(|| self.part.clone());
    }
    fn back(&mut self) {
        if let Some(before) = self.before.take() {
            self.part = before;
        }
    }
    fn live(&self) -> bool {
        self.part.live()
    }
    fn least(&self) -> (f32, f32) {
        self.part.least()
    }
    fn ui(&self) -> &Ui {
        &self.ui
    }
    fn ui_mut(&mut self) -> &mut Ui {
        &mut self.ui
    }
}

/// 動かせる状態の部品。VOLUND の `Piece` なので、VOLUND のウィンドウにそのまま載る
pub struct Rig {
    host: Box<dyn Live>,
    size: (f32, f32),
    fresh: bool,
}

/// 部品を台に載せる
pub fn rig(part: impl Part) -> Rig {
    let size = part.size();
    let mut rig = Rig { host: Box::new(Host { part, before: None, ui: Ui::new(size.0, size.1) }), size, fresh: true };
    rig.host.pass(None, 0.0);
    rig
}

impl Rig {
    pub fn least(&self) -> (f32, f32) {
        self.host.least()
    }
    pub fn resize(mut self, wide: f32, high: f32) -> Self {
        self.size = (wide, high);
        self.host.ui_mut().resize(wide, high);
        self.again();
        self
    }
    pub fn lang(mut self, lang: Lang) -> Self {
        self.host.ui_mut().lang = lang;
        self.again();
        self
    }
    fn again(&mut self) {
        self.host.pass(None, 0.0);
        self.fresh = true;
    }
    pub fn nodes(&self) -> &[Node] {
        &self.host.ui().nodes
    }
    pub fn marks(&self) -> &[Mark] {
        &self.host.ui().ops
    }
    pub fn twins(&self) -> &[Word] {
        &self.host.ui().twins
    }
    pub fn cursor(&self) -> crate::base::event::Cursor {
        self.host.ui().cursor
    }
    pub fn live(&self) -> bool {
        self.host.live()
    }
    /// たまった通知を受け取る
    pub fn heard(&mut self) -> Vec<Say> {
        std::mem::take(&mut self.host.ui_mut().says)
    }
    /// 部品の外から引いてきた物が上を通る。`drop` で落とす。落とせたら true
    pub fn land(&mut self, load: Load, p: Point, drop: bool) -> bool {
        let ui = self.host.ui_mut();
        (ui.pointer, ui.carry) = (Some(p), Some(load));
        let target = self.top(p, |node| node.role == Role::Drop && !node.off).map(|node| node.id);
        self.host.ui_mut().under = target;
        self.again();
        if drop {
            let used = target.is_some() && self.run(Event { input: Input::Up(p), mods: Mods::NONE }, target);
            let ui = self.host.ui_mut();
            (ui.carry, ui.under) = (None, None);
            self.again();
            return used;
        }
        target.is_some()
    }
    pub fn focused(&self) -> Option<u64> {
        self.host.ui().focus
    }

    /// 手前にある物。`want` に合う物だけを見る
    fn top(&self, p: Point, want: impl Fn(&Node) -> bool) -> Option<&Node> {
        self.nodes().iter().filter(|node| node.area.has(p) && node.area.w() > 0.0 && want(node)).max_by_key(|node| node.layer)
    }

    /// 操作を 1 つ届ける。使われたら true
    pub fn send(&mut self, event: Event) -> bool {
        self.fresh = true;
        let mods = event.mods;
        let carrying = self.host.ui().carry.is_some();
        let spot = |carrying: bool| move |node: &Node| node.role != Role::Scroll && (node.role != Role::Drop || carrying);
        match &event.input {
            Input::Over(p) => {
                let under = self.top(*p, spot(carrying)).filter(|node| !node.off).map(|node| node.id);
                let ui = self.host.ui_mut();
                (ui.pointer, ui.under) = (Some(*p), under);
                self.again();
                false
            }
            Input::Down { at: p, button, .. } => {
                // スクロールする面は、ほかに何もない所だけ
                let hot = self.top(*p, spot(false)).or(self.top(*p, |node| node.role == Role::Scroll)).filter(|node| !node.off).map(|node| (node.id, node.role));
                let ui = self.host.ui_mut();
                (ui.pointer, ui.ring) = (Some(*p), false);
                let Some((id, role)) = hot else {
                    ui.focus = None;
                    ui.typing = None;
                    self.again();
                    return false;
                };
                ui.under = Some(id);
                if role.focuses() {
                    if ui.focus != Some(id) {
                        ui.typing = None;
                    }
                    ui.focus = Some(id);
                }
                if *button != Button::Right {
                    ui.held = Some(Held::new(id, *p));
                    self.host.keep(true);
                }
                self.run(event, Some(id))
            }
            Input::Move(p) => {
                let Some(held) = self.host.ui().held else { return self.send(Event { input: Input::Over(*p), mods }) };
                let under = if carrying { self.top(*p, |node| node.role == Role::Drop).map(|node| node.id) } else { Some(held.id) };
                let ui = self.host.ui_mut();
                (ui.pointer, ui.under) = (Some(*p), under);
                if let Some(held) = &mut ui.held {
                    held.reach(*p);
                }
                let used = self.run(event.clone(), Some(held.id));
                if let Some(held) = &mut self.host.ui_mut().held {
                    held.follow(*p);
                }
                used
            }
            Input::Up(p) => {
                let Some(held) = self.host.ui().held else { return false };
                let target = if carrying { self.top(*p, |node| node.role == Role::Drop).map(|node| node.id) } else { None };
                self.host.ui_mut().pointer = Some(*p);
                let mut used = self.run(event.clone(), Some(held.id));
                if target.is_some() {
                    self.host.ui_mut().under = target;
                    used |= self.run(event.clone(), target);
                }
                self.host.keep(false);
                let ui = self.host.ui_mut();
                (ui.held, ui.carry) = (None, None);
                let p = *p;
                self.send(Event { input: Input::Over(p), mods });
                used
            }
            Input::Leave => {
                let ui = self.host.ui_mut();
                (ui.pointer, ui.under) = (None, None);
                if ui.held.is_some() {
                    self.cancel();
                } else {
                    self.again();
                }
                true
            }
            Input::Wheel { at: p, .. } | Input::Pinch { at: p, .. } => {
                let focus = self.host.ui().focus;
                // スクロールする面の中のつまみは、選んでいるときだけホイールで動く
                let hot = self.top(*p, |node| node.role == Role::Scroll || (node.role == Role::Dial && !node.off && (!node.inside || focus == Some(node.id)))).map(|node| node.id);
                self.host.ui_mut().pointer = Some(*p);
                self.run(event, hot)
            }
            Input::Key(Key::Escape) if self.host.ui().held.is_some() => {
                self.cancel();
                true
            }
            Input::Key(key) => {
                let (key, focus) = (*key, self.host.ui().focus);
                let ring = matches!(key, Key::Tab) || self.host.ui().ring || !matches!(key, Key::Char(_));
                self.host.ui_mut().ring = ring;
                if self.run(event, focus) {
                    return true;
                }
                if key == Key::Tab {
                    return self.walk(mods.shift);
                }
                false
            }
            Input::Text(_) | Input::Compose(_) => {
                let focus = self.host.ui().focus;
                self.run(event, focus)
            }
            Input::Files { at: p, names, drop } => self.land(Load::new("file", names.join("\n"), names.len()), *p, *drop),
        }
    }
    fn run(&mut self, event: Event, hot: Option<u64>) -> bool {
        self.host.ui_mut().hot = hot;
        self.host.pass(Some(event), 0.0);
        let used = self.host.ui().used;
        self.host.ui_mut().hot = None;
        // 値が変わったあとの絵にする
        self.again();
        let ids: Vec<u64> = self.nodes().iter().map(|node| node.id).collect();
        let ui = self.host.ui_mut();
        ui.focus = ui.focus.filter(|id| ids.contains(id));
        used
    }
    /// Esc。つかむ前の値に戻す
    fn cancel(&mut self) {
        let held = self.host.ui().held.map(|held| held.id);
        let say = self.nodes().iter().find(|node| Some(node.id) == held).map(|node| Say { name: node.name[0], at: node.at, act: Act::Cancel });
        self.host.back();
        let ui = self.host.ui_mut();
        (ui.held, ui.carry) = (None, None);
        ui.says.extend(say);
        self.again();
    }
    /// Tab で次の物へ。手前に重ねた物があれば、その中だけを回る
    fn walk(&mut self, back: bool) -> bool {
        let layer = self.nodes().iter().filter(|node| node.role == Role::Shut).map(|node| node.layer).max().unwrap_or(0);
        let ids: Vec<u64> = self.nodes().iter().filter(|node| node.role.focuses() && !node.off && node.layer >= layer && (node.area.w() > 0.0 || node.inside)).map(|node| node.id).collect();
        if ids.is_empty() {
            return false;
        }
        let now = self.host.ui().focus.and_then(|id| ids.iter().position(|one| *one == id));
        let next = match (now, back) {
            (Some(i), false) => (i + 1) % ids.len(),
            (Some(i), true) => (i + ids.len() - 1) % ids.len(),
            (None, false) => 0,
            (None, true) => ids.len() - 1,
        };
        let ui = self.host.ui_mut();
        (ui.focus, ui.ring, ui.typing) = (Some(ids[next]), true, None);
        self.again();
        true
    }

    // ---- 台本。種類の見本と試験で、操作した後の状態を作る ----

    pub fn down(mut self, x: f32, y: f32) -> Self {
        self.send(Event { input: Input::Down { at: at(x, y), button: Button::Left, taps: 1 }, mods: Mods::NONE });
        self
    }
    pub fn to(mut self, x: f32, y: f32) -> Self {
        self.send(Event { input: Input::Move(at(x, y)), mods: Mods::NONE });
        self
    }
    pub fn up(mut self, x: f32, y: f32) -> Self {
        self.send(Event { input: Input::Up(at(x, y)), mods: Mods::NONE });
        self
    }
    pub fn over(mut self, x: f32, y: f32) -> Self {
        self.send(Event { input: Input::Over(at(x, y)), mods: Mods::NONE });
        self
    }
    pub fn tap(self, x: f32, y: f32) -> Self {
        self.down(x, y).up(x, y)
    }
    pub fn menu(mut self, x: f32, y: f32) -> Self {
        self.send(Event { input: Input::Down { at: at(x, y), button: Button::Right, taps: 1 }, mods: Mods::NONE });
        self
    }
    pub fn twice(mut self, x: f32, y: f32) -> Self {
        for taps in [1, 2] {
            self.send(Event { input: Input::Down { at: at(x, y), button: Button::Left, taps }, mods: Mods::NONE });
            self.send(Event { input: Input::Up(at(x, y)), mods: Mods::NONE });
        }
        self
    }
    pub fn key(self, key: Key) -> Self {
        self.key_with(key, Mods::NONE)
    }
    pub fn key_with(mut self, key: Key, mods: Mods) -> Self {
        self.send(Event { input: Input::Key(key), mods });
        self
    }
    pub fn typed(mut self, text: &str) -> Self {
        for c in text.chars() {
            self.send(Event { input: Input::Key(Key::Char(c)), mods: Mods::NONE });
        }
        self
    }
    pub fn compose(mut self, text: &str) -> Self {
        self.send(Event { input: Input::Compose(text.into()), mods: Mods::NONE });
        self
    }
    /// 名前（英語）で選んだ物を押す。`at` は通知の番号
    pub fn press(self, name: &str, index: usize) -> Self {
        let p = self.find(name, index);
        self.tap(p.x, p.y)
    }
    /// 名前（英語）で選んだ物を、つかんで (x, y) だけ動かす。離さない
    pub fn pull(self, name: &str, index: usize, x: f32, y: f32) -> Self {
        let p = self.find(name, index);
        self.down(p.x, p.y).to(p.x + x * 0.5, p.y + y * 0.5).to(p.x + x, p.y + y)
    }
    pub fn find(&self, name: &str, index: usize) -> Point {
        let node = self.nodes().iter().find(|node| node.name[0] == name && node.at == index);
        node.unwrap_or_else(|| panic!("{name} の {index} 番がない。あるのは {:?}", self.nodes().iter().map(|node| (node.name[0], node.at)).collect::<Vec<_>>())).area.mid()
    }
    /// 時間を進める
    pub fn wait(mut self, seconds: f32) -> Self {
        for _ in 0..(seconds * 60.0).round() as usize {
            self.step(1.0 / 60.0);
        }
        self
    }
}

impl Piece for Rig {
    fn size(&self) -> (f32, f32) {
        self.size
    }
    fn draw(&self, to: &mut Sheet) {
        self.marks().iter().for_each(|mark| mark.draw(to));
    }
    fn step(&mut self, seconds: f32) -> bool {
        let live = self.host.live();
        if live || self.host.ui().moving {
            if live {
                self.host.ui_mut().time += f64::from(seconds);
            }
            self.host.pass(None, seconds);
            self.fresh = true;
        }
        std::mem::take(&mut self.fresh) || self.host.ui().moving || live
    }
    fn grabs(&self, p: Point) -> bool {
        self.top(p, |node| !node.off && (node.role.drags() || matches!(node.role, Role::Press | Role::Toggle | Role::Row))).is_some()
    }
    fn touch(&mut self, touch: &Touch) {
        let p = touch.at;
        let input = match touch.phase {
            Phase::Over => Input::Over(p),
            Phase::Down => Input::Down { at: p, button: Button::Left, taps: touch.taps },
            Phase::Move => Input::Move(p),
            Phase::Up => Input::Up(p),
            Phase::Leave => Input::Leave,
            Phase::Wheel => Input::Wheel { at: p, turn: touch.turn },
        };
        self.send(Event { input, mods: Mods { shift: touch.fine, ..Mods::NONE } });
    }
    fn key(&mut self, key: Key, fine: bool) -> bool {
        self.send(Event { input: Input::Key(key), mods: Mods { shift: fine, ..Mods::NONE } })
    }
    fn writes(&self) -> bool {
        self.host.ui().typing.is_some()
    }
    /// 「名前、値」の順（FD-14）
    fn says(&self) -> String {
        let lang = self.host.ui().lang;
        let one = |node: &Node| if node.value.is_empty() { lang.of(node.name).to_string() } else { format!("{}, {}", lang.of(node.name), node.value) };
        let nodes = self.nodes();
        match nodes.iter().find(|node| Some(node.id) == self.focused()) {
            Some(node) => one(node),
            None => nodes.iter().filter(|node| node.role.focuses()).map(one).collect::<Vec<_>>().join("\n"),
        }
    }
}
