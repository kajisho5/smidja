//! smidja の画面のモック。VOLUND の本物の部品を並べ、VOLUND にない所だけを仮の絵で埋める。
//! 使い方：cargo run --release -- <書き出すフォルダ>

mod board;
mod draft;
mod parts;
mod plans;
mod song;

use board::Board;
use std::path::Path;
use volund::view::piece::Stage;
use volund::view::sheet::DARK;

/// ファイルの名前と、画面を作る関数
type Plan = (&'static str, fn() -> Board);
const PLANS: [Plan; 4] = [("parts", parts::sheet), ("a-timeline", plans::timeline), ("b-console", plans::console), ("c-wire", plans::wire)];

fn main() {
    let Some(folder) = std::env::args().nth(1) else {
        eprintln!("書き出すフォルダを指定してください：cargo run --release -- ../docs/mock");
        std::process::exit(2);
    };
    std::fs::create_dir_all(&folder).expect("フォルダを作れない");
    std::thread::scope(|scope| {
        for (name, make) in PLANS {
            let folder = &folder;
            scope.spawn(move || {
                for map in [false, true] {
                    if map && name == "parts" {
                        continue; // 全部が足す部品なので、見分ける枠は要らない
                    }
                    let mut board = make();
                    board.map = map;
                    board.play(6.0);
                    let file = Path::new(folder).join(format!("{name}{}.png", if map { "-map" } else { "" }));
                    write(&file, Stage::new(Box::new(board), DARK, 2.0));
                }
            });
        }
    });
}

fn write(file: &Path, mut stage: Stage) {
    let mut pixels = vec![0u32; stage.width * stage.height];
    stage.paint(&mut pixels);
    let out = std::io::BufWriter::new(std::fs::File::create(file).expect("ファイルを作れない"));
    let mut png = png::Encoder::new(out, stage.width as u32, stage.height as u32);
    png.set_color(png::ColorType::Rgb);
    png.set_compression(png::Compression::High);
    let bytes: Vec<u8> = pixels.iter().flat_map(|p| [*p as u8, (p >> 8) as u8, (p >> 16) as u8]).collect();
    png.write_header().and_then(|mut to| to.write_image_data(&bytes)).expect("PNG を書けない");
}
