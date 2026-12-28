# SMIDJA Core　共通設計の検証

小さいローカル見本用。外部から受け取った曲の読み込み、一般の音声編集、プラグインの自動取得には使わない。実時間処理向けのメモリ設計や入力サイズ制限は今後の課題。

Rust 1.91以上とsccacheをPATHに置く。リポジトリのルートから以下を実行。初回はCargoの依存取得が必要。

```sh
cd core
cargo test --locked
cargo run --locked --example replay -- examples/reply.json
cargo run --locked --example replay -- examples/gain.json
cargo run --locked --example tail
```

最後の例はFFmpegが必要。実測版は7.1.5。反響があると `Changed(134879)` を表示して正常終了する。区間は先頭を0とした音声フレーム単位。

## 実音での比較

Linux x86-64で信頼できるVOLUNDの作業コピーを使う。実験ではコミット `0fbe3efb92c7a12e9cb70c29b13c823f3c2309a0`。この検証に限り、UI側が固定する版と異なる。次の例では環境変数 VOLUND_ROOT をその絶対パスに設定しておく。

```sh
export RUSTC_WRAPPER=sccache
(cd "$VOLUND_ROOT" && cargo build --release --locked)
cli="$VOLUND_ROOT/target/release/volund"
product="$VOLUND_ROOT/examples/plain-gain"
(cd "$product" && "$cli" check && "$cli" forge)
out=$(mktemp -d)
cargo run --locked --example measure -- "$cli" "$product" "$out/run"
```

出力先は新規ディレクトリに限る。固定の997 Hz試験信号をFFmpegで作成し、gain.jsonの履歴を保存・再読込。各版の値を別プロセスの `volund listen` に指定する。r0とr2、r1とr3の復号したPCMを比較し、比較器の確認用にメモリ上で1ビットの差も作る。音声入力、出力、設定とローカルパスを含むレポートは手元に残る。

これは固定条件の対照実験。汎用のクリップ処理やCLAP状態のロードは行わない。最初から空の端末で同じ結果になることは未検証。

## 比較対象の追試条件

比較対象は archydre/agent-daw の `67fa16eec08d70c38dbe68852d3297826fe00537`。製品の依存には含めない。別の作業ディレクトリに公式コードを用意した。Python 3.12.14、numpy 2.2.6、soundfile 0.14.0、pydantic 2.14.4、scipy 1.18.1、soxr 1.2.0、pytest 9.2.0を使用。比較対象自体はPython製。SMIDJAのコードはRust。

1. agent-dawのリポジトリとsrcをPythonのモジュール探索先にし、AGENT_DAW_NO_VIEWER=1にする。各試験に独立した一時ディレクトリを作り、Session.createで48 kHzのセッションを作る。
2. テストの引数audio_dirには、キーvocalsが上記のsine.wavの絶対パスを指す辞書を渡す。元の音楽フィクスチャは使わない。tests/test_project.py の test_undo_redo_bit_identical と test_snapshot_checkout_and_reopen、tests/test_edit.py の test_range_gain_changes_only_range をそれぞれ呼ぶ。
3. 追加比較はtest_projectの_importで同じファイルを読み込み、同じセッションに対して初期、gain_dbを−6へ変更、undo、redoの順に進める。各時点でengine.renderのCACHE.dを空にしてSession.openで開き直し、renderのmix配列をtobytesで比較。異なるエンジン間の出力値は比較しない。

実験時の入力WAVのSHA-256は `2e7022ab19d0279fcd6150d546bdb047ebc0459e0b4204087599e138c855c40c`。WAVにはコンテナのメタデータもあるので、照合の主判定は同じ形式に復号したPCMを用いる。
