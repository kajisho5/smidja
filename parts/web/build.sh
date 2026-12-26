#!/bin/bash
# 部品を触って確かめるページを作る。出力は web/dist/
# VOLUND 全体は wasm でビルドできないので、固定したバージョンの描画の部分だけを取り出して使う（コードは変えず、文字の探し方だけ足す）
set -e
cd "$(dirname "$0")"
cargo fetch -q --manifest-path ../Cargo.toml
from=$(cargo metadata --format-version 1 --manifest-path ../Cargo.toml | python3 -c 'import json,sys;print(next(p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"]=="volund").rsplit("/",1)[0])')
rm -rf volund && mkdir -p volund/src/view dist
cp "$from"/src/view/{line,sheet,canvas,font,motion,piece,plate,outside}.rs "$from"/src/view/geist.bin volund/src/view/
cp "$from"/LICENSE volund/
printf '[package]\nname = "volund"\nversion = "%s"\nedition = "2024"\n' "$(sed -n 's/^version = "\(.*\)"/\1/p' "$from"/Cargo.toml | head -1)" > volund/Cargo.toml
printf '#![allow(dead_code)]\npub mod view;\n' > volund/src/lib.rs
cat > volund/src/view/mod.rs <<'M'
pub(crate) mod canvas;
pub(crate) mod font;
pub(crate) mod line;
pub mod motion;
pub(crate) mod outside;
pub mod piece;
pub mod plate;
pub mod sheet;
pub use font::Type;
pub use line::{Area, Point, at};
M
# ブラウザには OS の書体のファイルがないので、使う文字だけを入れた日本語の書体から探す
python3 - <<'P'
p = 'volund/src/view/outside.rs'
s = open(p).read()
old = '.find_map(|path| read(path, c)).map('
assert s.count(old) == 1
s = s.replace(old, '.find_map(|path| read(path, c)).or_else(|| glyph(std::io::Cursor::new(include_bytes!("ja.otf")), c)).map(')
open(p, 'w').write(s)
import glob
chars = {c for f in glob.glob('../src/**/*.rs', recursive=True) for c in open(f).read() if ord(c) > 0x7f}
chars |= {chr(c) for c in range(0x3000, 0x3100)}
open('volund/chars.txt', 'w').write(''.join(sorted(chars)))
P
FONT=${FONT:-/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc}
"${SUBSET:-pyftsubset}" "$FONT" --font-number=0 --text-file=volund/chars.txt --output-file=volund/src/view/ja.otf --layout-features= --no-hinting --desubroutinize
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/smidja_web.wasm dist/parts.wasm
python3 - <<'P'
import re, json
rows = {}
for line in open('../../docs/parts.md'):
    c = [x.strip() for x in line.split('|')]
    if len(c) == 7 and re.fullmatch(r'[A-Z]{2}-\d\d', c[1]):
        rows[c[1]] = [c[4]]
heads = re.findall(r'^## ([A-Z]{2}) (.+)$', open('../../docs/parts.md').read(), re.M)
s = open('index.html').read()
s = s.replace('/*DATA*/', 'const NOTES=%s,HEADS=%s;' % (json.dumps({k: v[0] for k, v in rows.items()}, ensure_ascii=False), json.dumps(dict(heads), ensure_ascii=False)))
open('dist/index.html', 'w').write(s)
P
ls -la dist
