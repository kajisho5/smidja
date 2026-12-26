//! 全部の部品に同じ検査を通す。ジャンルごとに `cargo test --test gate mx` のように絞れる

use smidja_parts::base::event::*;
use smidja_parts::base::ink::{Mark, Op, Place};
use smidja_parts::base::part::{Entry, Kind, Rig};
use smidja_parts::base::words::Lang;
use smidja_parts::genre;
use std::collections::BTreeMap;
use volund::view::piece::Piece;
use volund::view::sheet::Tone;
use volund::view::{Area, at};

/// docs/parts.md の行を、番号 →（名前、種類）に
fn catalog() -> BTreeMap<String, (String, Vec<String>)> {
    include_str!("../../docs/parts.md")
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let id = cells.get(1).filter(|id| cells.len() == 7 && id.len() == 5 && id.as_bytes()[2] == b'-')?;
            Some((id.to_string(), (cells[2].into(), cells[3].split('・').map(String::from).collect())))
        })
        .collect()
}

fn hidden(marks: &[Mark], i: usize) -> bool {
    // 後から、同じか手前の層で、濃い四角に覆われた文字は見えない
    let area = marks[i].seen();
    marks[i + 1..].iter().any(|mark| {
        let over = mark.seen();
        matches!(mark.op, Op::Block(_)) && mark.shade.1 * mark.fade > 0.99 && over.x0 <= area.x0 + 1.0 && over.y0 <= area.y0 + 2.0 && over.x1 >= area.x1 - 1.0 && over.y1 >= area.y1 - 2.0
    })
}

/// 絵の検査。はみ出し、文字の重なり、小さすぎる文字、… で切れた文字
fn look(rig: &Rig, size: (f32, f32), usual: bool, tag: &str, bad: &mut Vec<String>) {
    let marks = rig.marks();
    if marks.is_empty() {
        bad.push(format!("{tag}: 何も描いていない"));
    }
    let all = Area::of(0.0, 0.0, size.0, size.1).grown(1.0);
    let mut texts: Vec<(usize, &String, Area)> = Vec::new();
    for (i, mark) in marks.iter().enumerate() {
        let area = mark.area();
        if [area.x0, area.y0, area.x1, area.y1].iter().any(|v| !v.is_finite()) {
            bad.push(format!("{tag}: 数でない座標 {:?}", mark.op));
            continue;
        }
        // 画面の外へ描こうとした物。スクロールの切り抜きは、画面より小さい
        let clip = mark.clip;
        let open = clip.x0 <= 0.0 && clip.y0 <= 0.0 && clip.x1 >= size.0 && clip.y1 >= size.1;
        if open && (area.x0 < all.x0 || area.y0 < all.y0 || area.x1 > all.x1 || area.y1 > all.y1) {
            bad.push(format!("{tag}: 画面 {size:?} からはみ出した {area:?} {}", short(&mark.op)));
        }
        if let Op::Text { text, how, .. } = &mark.op {
            if how.size < 10.9 {
                bad.push(format!("{tag}: 文字が小さい（{}）「{text}」", how.size));
            }
            if usual && mark.cut {
                bad.push(format!("{tag}: 標準の大きさで入りきらない「{text}」"));
            }
            if !hidden(marks, i) {
                texts.push((i, text, mark.seen()));
            }
        }
    }
    for (n, (_, a, one)) in texts.iter().enumerate() {
        for (j, b, two) in &texts[n + 1..] {
            let both = one.cut(two);
            let layer = marks[*j].layer == marks[texts[n].0].layer;
            if a != b && layer && both.x1 - both.x0 > 2.0 && both.y1 - both.y0 > 3.0 {
                bad.push(format!("{tag}: 文字が重なっている「{a}」と「{b}」 {both:?}"));
            }
        }
    }
    for name in rig.twins() {
        bad.push(format!("{tag}: 同じ名前の物が 2 つある {name:?}（scope で分ける）"));
    }
}
fn short(op: &Op) -> String {
    format!("{op:?}").chars().take(90).collect()
}

fn event(input: Input) -> Event {
    Event { input, mods: Mods::NONE }
}
fn send(rig: &mut Rig, input: Input) {
    rig.send(event(input));
}
/// 動きが止まるまで待つ
fn rest(rig: &mut Rig) -> bool {
    for _ in 0..240 {
        if !rig.step(1.0 / 60.0) {
            return true;
        }
    }
    rig.live()
}
/// 絵のうち、時間とポインターで変わらない所
fn print(rig: &Rig) -> String {
    format!("{:?}", rig.marks().iter().map(|mark| (&mark.op, mark.shade, mark.fade)).collect::<Vec<_>>())
}

/// 押す・引く・落とすと、必ず何かが起きる。飾りだけの部品を見つける
fn answers(kind: &Kind, tag: &str, bad: &mut Vec<String>) {
    let count = (kind.make)().nodes().len();
    let picked: Vec<usize> = if count > 40 { (0..40).map(|i| i * count / 40).collect() } else { (0..count).collect() };
    for i in picked {
        let mut rig = (kind.make)();
        rig.heard();
        let node = rig.nodes()[i].clone();
        if node.off || node.area.w() < 1.0 || node.area.h() < 1.0 || matches!(node.role, Role::Scroll | Role::Shut) {
            continue;
        }
        // 手前の物に隠れていない所を探す
        let spot = (0..81).map(|k| node.area.at((k % 9) as f32 / 8.0 * 0.96 + 0.02, (k / 9) as f32 / 8.0 * 0.96 + 0.02)).find(|p| {
            let top =
                rig.nodes().iter().filter(|one| one.area.has(*p) && one.area.w() > 0.0 && one.role != Role::Scroll && (one.role != Role::Drop || node.role == Role::Drop)).max_by_key(|one| one.layer);
            top.is_some_and(|top| top.id == node.id)
        });
        let name = format!("{tag}: 「{}」{} 番", node.name[0], node.at);
        if node.role == Role::Drop {
            let Some(p) = spot else { continue };
            rig.land(Load::new(node.takes[0], "Test", 0), p, true);
            if !rig.heard().iter().any(|say| matches!(say.act, Act::Drop(_))) {
                bad.push(format!("{name}: 落としても通知がない"));
            }
            continue;
        }
        // 打っている最中の欄は、押しても変わらない
        if rig.writes() && rig.focused() == Some(node.id) {
            continue;
        }
        let mut told = Vec::new();
        if let Some(p) = spot {
            let real = |says: &[Say]| says.iter().any(|say| matches!(say.act, Act::Change(_) | Act::Press | Act::Drop(_)));
            let mut fine = false;
            // 1 か所で動かなければ（もう選んである区分など）、引かずに押す、ほかの所を押す、の順に試す
            let others = (0..16).map(|k| node.area.at((k % 8) as f32 / 8.0 + 0.06, (k / 8) as f32 * 0.4 + 0.3));
            for (n, p) in [p, p].into_iter().chain(others).enumerate() {
                let mut rig = (kind.make)();
                rig.heard();
                let before = print(&rig);
                let drag = node.role.drags() && n == 0;
                send(&mut rig, Input::Down { at: p, button: Button::Left, taps: 1 });
                if drag {
                    for d in [(4.0, -4.0), (30.0, -30.0), (-40.0, 40.0), (60.0, -50.0)] {
                        send(&mut rig, Input::Move(at(p.x + d.0, p.y + d.1)));
                    }
                }
                send(&mut rig, Input::Up(if drag { at(p.x + 60.0, p.y - 50.0) } else { p }));
                let says = rig.heard();
                rest(&mut rig);
                fine = real(&says) || print(&rig) != before;
                if n == 0 {
                    told = says;
                }
                if fine {
                    break;
                }
            }
            if !fine {
                bad.push(format!("{name}: 押しても引いても何も起きない（{:?}）", node.role));
            }
        }
        // 取り消しの 1 回分が、開いたまま終わっていない
        let grabs = told.iter().filter(|say| say.act == Act::Grab).count();
        let ends = told.iter().filter(|say| matches!(say.act, Act::Done | Act::Cancel)).count();
        if grabs != ends && node.role != Role::Field && grabs > ends + 1 {
            bad.push(format!("{name}: つかんだ通知が {grabs} 回、終わりが {ends} 回"));
        }
        // キーだけでも操作できる
        if node.role.focuses() && i < 24 {
            let mut ok = false;
            for key in [Key::Right, Key::Left, Key::Up, Key::Down, Key::Enter, Key::Home, Key::End, Key::Delete, Key::Char('1')] {
                let mut rig = (kind.make)();
                // 引いている途中の見本なら、先に離す
                send(&mut rig, Input::Up(node.area.mid()));
                for _ in 0..count + 1 {
                    if rig.focused() == Some(node.id) {
                        break;
                    }
                    send(&mut rig, Input::Key(Key::Tab));
                }
                if rig.focused() != Some(node.id) {
                    // 手前の画面が開いていて、後ろへは行けない
                    ok = rig.nodes().iter().any(|one| one.role == Role::Shut);
                    if !ok {
                        bad.push(format!("{name}: Tab で届かない"));
                        ok = true;
                    }
                    break;
                }
                rig.heard();
                let before = print(&rig);
                send(&mut rig, Input::Key(key));
                rig.step(1.0 / 60.0);
                if rig.heard().iter().any(|say| matches!(say.act, Act::Change(_) | Act::Press)) || print(&rig) != before {
                    ok = true;
                    break;
                }
            }
            if !ok {
                bad.push(format!("{name}: キーで操作できない"));
            }
        }
    }
}

/// 引いている途中の Esc で、つかむ前に戻る
fn goes_back(kind: &Kind, tag: &str, bad: &mut Vec<String>) {
    let nodes = (kind.make)().nodes().to_vec();
    for node in nodes.iter().filter(|node| node.role.drags() && !node.off && node.area.w() > 2.0 && node.area.h() > 2.0).take(12) {
        let make = || {
            let mut rig = (kind.make)();
            rest(&mut rig);
            rig
        };
        let mut rig = make();
        if rig.live() {
            return;
        }
        let p = node.area.mid();
        send(&mut rig, Input::Down { at: p, button: Button::Left, taps: 1 });
        send(&mut rig, Input::Key(Key::Escape));
        rest(&mut rig);
        send(&mut rig, Input::Leave);
        let before = print(&rig);
        let mut rig = make();
        send(&mut rig, Input::Down { at: p, button: Button::Left, taps: 1 });
        for d in 1..6 {
            send(&mut rig, Input::Move(at(p.x + 7.0 * d as f32, p.y - 5.0 * d as f32)));
        }
        send(&mut rig, Input::Key(Key::Escape));
        rest(&mut rig);
        send(&mut rig, Input::Leave);
        rest(&mut rig);
        if print(&rig) != before {
            bad.push(format!("{tag}: 「{}」{} 番: 引いている途中の Esc で、元に戻らない（値を Part の外に置いていないか）", node.name[0], node.at));
        }
    }
}

/// でたらめな操作で止まらない
fn shaken(kind: &Kind, seed: u64) {
    let mut rig = (kind.make)();
    let (w, h) = rig.size();
    let mut s = seed | 1;
    let mut next = |n: u64| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s % n
    };
    for _ in 0..160 {
        let p = at(next(1000) as f32 / 1000.0 * w, next(1000) as f32 / 1000.0 * h);
        let mods = Mods { shift: next(4) == 0, ctrl: next(6) == 0, alt: next(8) == 0, cmd: false };
        let keys = [
            Key::Left,
            Key::Right,
            Key::Up,
            Key::Down,
            Key::Home,
            Key::End,
            Key::Tab,
            Key::Enter,
            Key::Escape,
            Key::Backspace,
            Key::Delete,
            Key::Char('a'),
            Key::Char('7'),
            Key::Char('あ'),
            Key::Char(' '),
            Key::Char('v'),
            Key::Char('-'),
        ];
        let input = match next(12) {
            0..=2 => Input::Down { at: p, button: if next(6) == 0 { Button::Right } else { Button::Left }, taps: 1 + next(2) as u32 },
            3 | 4 => Input::Move(p),
            5 | 6 => Input::Up(p),
            7 => Input::Wheel { at: p, turn: at(next(7) as f32 - 3.0, next(7) as f32 - 3.0) },
            8 => Input::Pinch { at: p, by: 0.5 + next(100) as f32 / 66.0 },
            9 if next(3) == 0 => Input::Compose("にほん".into()),
            9 => Input::Text("日本".into()),
            _ => Input::Key(keys[next(keys.len() as u64) as usize]),
        };
        rig.send(Event { input, mods });
        rig.step(1.0 / 60.0);
        for mark in rig.marks() {
            let area = mark.area();
            assert!([area.x0, area.y0, area.x1, area.y1].iter().all(|v| v.is_finite()), "数でない座標 {:?}", mark.op);
        }
    }
}

fn check(id: &str, entries: &[Entry]) {
    let mut bad = Vec::new();
    // `ONLY=CT-05,CT-06` で、その部品だけ
    let only = std::env::var("ONLY").unwrap_or_default();
    let entries: Vec<&Entry> = entries.iter().filter(|entry| only.is_empty() || only.contains(entry.id)).collect();
    let book = catalog();
    let want: Vec<_> = book.iter().filter(|(one, _)| one.starts_with(id) && (only.is_empty() || only.contains(one.as_str()))).collect();
    for (one, (name, kinds)) in &want {
        let Some(entry) = entries.iter().find(|entry| entry.id == one.as_str()) else {
            bad.push(format!("{one} {name}: まだない"));
            continue;
        };
        if entry.name[1] != name {
            bad.push(format!("{one}: 名前が違う「{}」。カタログは「{name}」", entry.name[1]));
        }
        let have: Vec<&str> = entry.kinds.iter().map(|kind| kind.name[1]).collect();
        for kind in kinds.iter().filter(|kind| !have.contains(&kind.as_str())) {
            bad.push(format!("{one} {name}: 種類「{kind}」がない"));
        }
        for kind in have.iter().filter(|kind| !kinds.iter().any(|one| one == *kind)) {
            bad.push(format!("{one} {name}: カタログにない種類「{kind}」"));
        }
    }
    let results: Vec<Vec<String>> = std::thread::scope(|scope| {
        let threads: Vec<_> = entries.chunks(entries.len().div_ceil(4).max(1)).map(|part| scope.spawn(move || part.iter().flat_map(|entry| one(entry)).collect())).collect();
        threads.into_iter().map(|thread| thread.join().unwrap_or_else(|_| vec!["止まった（上の panic を見る）".into()])).collect()
    });
    bad.extend(results.into_iter().flatten());
    let many = bad.len();
    bad.truncate(60);
    assert!(bad.is_empty(), "{many} 件\n{}", bad.join("\n"));
}

fn one(entry: &Entry) -> Vec<String> {
    let start = std::time::Instant::now();
    let bad = every(entry);
    if start.elapsed().as_secs() >= 5 {
        println!("遅い: {} {:.0} 秒", entry.id, start.elapsed().as_secs_f32());
    }
    bad
}
fn every(entry: &Entry) -> Vec<String> {
    let mut bad = Vec::new();
    let mut prints: Vec<(&str, String)> = Vec::new();
    for (n, kind) in entry.kinds.iter().enumerate() {
        let tag = format!("{} {}", entry.id, kind.name[1]);
        let result = std::panic::catch_unwind(|| {
            let mut bad = Vec::new();
            for lang in [Lang::En, Lang::Ja] {
                let tag = format!("{tag}（{lang:?}）");
                let mut rig = (kind.make)().lang(lang);
                let size = rig.size();
                if !rest(&mut rig) {
                    bad.push(format!("{tag}: 触っていないのに動き続ける"));
                }
                look(&rig, size, true, &tag, &mut bad);
                if rig.marks().iter().any(|mark| mark.shade.0 == Tone::Alarm) && lang == Lang::En && std::env::var("ALARMS").is_ok() {
                    println!("朱: {tag}");
                }
                let least = rig.least();
                if least != size {
                    let mut rig = rig.resize(least.0, least.1);
                    rest(&mut rig);
                    look(&rig, least, false, &format!("{tag}・最小"), &mut bad);
                }
                let big = (size.0 * 1.4, size.1 * 1.25);
                let mut rig = (kind.make)().lang(lang).resize(big.0, big.1);
                rest(&mut rig);
                look(&rig, big, true, &format!("{tag}・拡大"), &mut bad);
            }
            let (mut a, mut b) = ((kind.make)(), (kind.make)());
            rest(&mut a);
            rest(&mut b);
            if print(&a) != print(&b) {
                bad.push(format!("{tag}: 同じ状態なのに絵が違う"));
            }
            answers(kind, &tag, &mut bad);
            goes_back(kind, &tag, &mut bad);
            for seed in [7, 91] {
                shaken(kind, seed * 1009 + n as u64);
            }
            (print(&a), bad)
        });
        match result {
            Ok((print, more)) => {
                if let Some((name, _)) = prints.iter().find(|one| one.1 == print) {
                    bad.push(format!("{tag}: 「{name}」と同じ絵。種類の違いが見えない"));
                }
                prints.push((kind.name[1], print));
                bad.extend(more);
            }
            Err(why) => bad.push(format!("{tag}: 止まった：{}", why.downcast_ref::<String>().cloned().or(why.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())),
        }
    }
    bad
}

macro_rules! gates {
    ($($name:ident)*) => { $(#[test] fn $name() {
        let id = stringify!($name).to_uppercase();
        let entries = genre::ALL.iter().find(|one| one.0 == id).map_or(&[][..], |one| one.1);
        check(&id, entries);
    })* };
}
gates! { fd ct tp tl cl tr au mx mt mi ae se dv br pj ly co ic rc ls ms sp vd cb }
