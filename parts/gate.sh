#!/bin/bash
# ジャンルごとに検査を並べて流す。例：./gate.sh ct mx　（指定がなければ全部）。1 部品 30 秒で打ち切る
cd "$(dirname "$0")" || exit 1
export CARGO_TERM_COLOR=never
bin=$(cargo test --release --test gate --no-run 2>&1 | tee /dev/stderr | sed -n 's/.*Executable.*(\(.*\))/\1/p') || exit 1
[ -x "$bin" ] || exit 1
[ $# -gt 0 ] || set -- $(sed -n 's/^gates! {\(.*\)}/\1/p' tests/gate.rs)
for one in "$@"; do
    id=${one^^}
    grep -oE "^\| $id-[0-9]+" ../docs/parts.md | tr -d '| ' | sed "s/\$/ $one/"
done | xargs -P 4 -L 1 sh -c 'out=$(ONLY=$1 timeout 30 "$0" --exact $2 2>&1); code=$?; [ $code = 124 ] && echo "$1: 30 秒で終わらない（無限ループの疑い）"; [ $code = 0 ] || echo "$out" | grep -E "^[A-Z]{2}-[0-9]{2}|panicked at (src|examples)" | cut -c1-260; [ $code = 0 ]' "$bin"
[ $? = 0 ] && echo "すべて通った" || { echo "通っていない物がある"; exit 1; }
