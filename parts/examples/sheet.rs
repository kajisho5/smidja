//! 部品を 1 枚の画像に並べる。`cargo run --example sheet -- <書き出すフォルダ> CT CT-05 …`（番号の頭か、部品の番号）
//! `JA=1` で日本語、`LIGHT=1` で白い地、`LEAST=1` で最小の大きさ

use smidja_parts::base::part::Rig;
use smidja_parts::base::words::Lang;
use smidja_parts::genre;
use std::path::Path;
use volund::view::piece::{Piece, Stage};
use volund::view::sheet::{DARK, HINT, INK, LIGHT, MARKS, NAME, SOFT, Sheet, Side};
use volund::view::{Area, at};

struct Wall {
    size: (f32, f32),
    rigs: Vec<(Rig, f32, f32, String)>,
    heads: Vec<(String, f32)>,
}
impl Piece for Wall {
    fn size(&self) -> (f32, f32) {
        self.size
    }
    fn draw(&self, to: &mut Sheet) {
        for (text, y) in &self.heads {
            to.text(text, at(16.0, *y), NAME, INK, Side::Left);
        }
        for (rig, x, y, name) in &self.rigs {
            let (w, h) = rig.size();
            to.text(name, at(*x, y - 6.0), MARKS, SOFT, Side::Left);
            to.frame(Area::of(x - 1.0, y - 1.0, w + 2.0, h + 2.0), 1.0, HINT);
            to.shifted(*x, *y, |to| rig.draw(to));
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("書き出すフォルダを指定してください");
    let want: Vec<String> = args.collect();
    let set = |name| std::env::var(name).is_ok();
    std::fs::create_dir_all(&folder).expect("フォルダを作れない");
    std::thread::scope(|scope| {
        for one in &want {
            let folder = &folder;
            scope.spawn(move || {
                let entries = genre::ALL.iter().flat_map(|genre| genre.1).filter(|entry| entry.id.starts_with(one.as_str()));
                let (mut wall, mut y, wide) = (Wall { size: (0.0, 0.0), rigs: vec![], heads: vec![] }, 12.0, 1500.0_f32);
                for entry in entries {
                    y += 14.0;
                    wall.heads.push((format!("{} {} / {}", entry.id, entry.name[1], entry.name[0]), y));
                    let (mut x, mut row) = (16.0, 0.0_f32);
                    y += 24.0;
                    for kind in entry.kinds {
                        let mut rig = (kind.make)().lang(if set("JA") { Lang::Ja } else { Lang::En });
                        if set("LEAST") {
                            let (w, h) = rig.least();
                            rig = rig.resize(w, h);
                        }
                        let rig = rig.wait(0.7);
                        let (w, h) = rig.size();
                        if x + w > wide && x > 16.0 {
                            (x, y, row) = (16.0, y + row + 26.0, 0.0);
                        }
                        wall.rigs.push((rig, x, y, kind.name[1].into()));
                        wall.size.0 = wall.size.0.max(x + w + 16.0);
                        x += w.max(70.0) + 20.0;
                        row = row.max(h);
                    }
                    y += row + 12.0;
                }
                wall.size = (wall.size.0.max(300.0), y + 8.0);
                let mut stage = Stage::new(Box::new(wall), if set("LIGHT") { LIGHT } else { DARK }, 1.0);
                let mut pixels = vec![0u32; stage.width * stage.height];
                stage.paint(&mut pixels);
                let path = Path::new(folder).join(format!("{one}.png"));
                let out = std::io::BufWriter::new(std::fs::File::create(&path).expect("ファイルを作れない"));
                let mut png = png::Encoder::new(out, stage.width as u32, stage.height as u32);
                png.set_color(png::ColorType::Rgb);
                let bytes: Vec<u8> = pixels.iter().flat_map(|p| [*p as u8, (p >> 8) as u8, (p >> 16) as u8]).collect();
                png.write_header().and_then(|mut to| to.write_image_data(&bytes)).expect("PNG を書けない");
                println!("{} {}x{}", path.display(), stage.width, stage.height);
            });
        }
    });
}
