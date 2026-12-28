# VOLUND連携の課題一覧

[GitHubで進捗を見る　#112](https://github.com/kajisho5/volund/issues/112)　2026年12月28日起票。3 OSでの既存の検証結果を追記し、#104の範囲を訂正。進捗はGitHubの各Issueを参照。

## 目標

Open another person's project on a different machine, hear the same output, then change a control and undo it. Keep the choice of control surface independent of the sound.

SMIDJAの標準機材で作った曲を別の人が開き、作者と同じ音を聴いて、自分でも操作できるようにしたいです。これはVOLUND側の確認事項をまとめた追跡用Issueです。新規項目は相談案で、設計書19.1の優先順を変えるものではありません。基準は 0fbe3ef です。

**VOLUNDで確認済み**　Windows・macOS・Linuxの各x86-64とARM64で、同じ入力と設定から同じ音をビット単位で再現できます。[README](https://github.com/kajisho5/volund/blob/0fbe3ef/README.ja.md#L110-L121) と [6環境のCI結果](https://github.com/kajisho5/volund/actions/runs/52275361596) を確認しました。main の 0fbe3ef と同じ内容のPRで、[First BladeとPlain Gainの試験](https://github.com/kajisho5/volund/blob/0fbe3ef/tests/guide.rs#L199-L218) が、各4曲の保存済み基準に対してCLAPとVST3の両方でS14のビット一致を要求しています。

## 1. 共有した曲を復元するための追加提案

- [#111](https://github.com/kajisho5/volund/issues/111) 外部RustホストでのCLAP相互運用。窓と実機なしで1製品を鳴らす。
- [#102](https://github.com/kajisho5/volund/issues/102) 同じ製品IDでも処理の版が違う場合に気づけるようにする。
- [#105](https://github.com/kajisho5/volund/issues/105) 外部サンプル、IR、関連素材の欠損や変更を調べる。
- [#103](https://github.com/kajisho5/volund/issues/103) 状態と時間付きイベントを別プロセスで再演する。
- [#101](https://github.com/kajisho5/volund/issues/101) 時間をそろえる前の最初のビット差を調べる。
- [#104](https://github.com/kajisho5/volund/issues/104) 既存の製品別試験レポートを環境横断で集計する。

既存課題は [#74](https://github.com/kajisho5/volund/issues/74) 保存値と版、[#43](https://github.com/kajisho5/volund/issues/43) サンプルとファイル、[#96](https://github.com/kajisho5/volund/issues/96) 遅延のある製品のバイパス、[#94](https://github.com/kajisho5/volund/issues/94) [#97](https://github.com/kajisho5/volund/issues/97) [#100](https://github.com/kajisho5/volund/issues/100) 楽器に届く演奏情報、[#46](https://github.com/kajisho5/volund/issues/46) 出力とサイドチェイン、[#56](https://github.com/kajisho5/volund/issues/56) チャンネル数と精度、[#60](https://github.com/kajisho5/volund/issues/60) 再生キャッシュの上限です。[#96](https://github.com/kajisho5/volund/issues/96) のような既知の不具合がある条件は別に明記します。

## 2. 音を変えずに道具の形を選ぶ

- [#106](https://github.com/kajisho5/volund/issues/106) Rustアプリに描画面を組み込む。
- [#107](https://github.com/kajisho5/volund/issues/107) 描画だけのWebAssembly利用と書体の受け渡し。
- [#108](https://github.com/kajisho5/volund/issues/108) ボタン、修飾キー、文字入力、ドラッグを受け渡す。
- [#109](https://github.com/kajisho5/volund/issues/109) Linuxで読み上げながら操作する。
- [#110](https://github.com/kajisho5/volund/issues/110) 別の操作面で同じインスタンスを使う。

既存課題は [#33](https://github.com/kajisho5/volund/issues/33) 読み上げ、[#36](https://github.com/kajisho5/volund/issues/36) [#42](https://github.com/kajisho5/volund/issues/42) [#64](https://github.com/kajisho5/volund/issues/64) [#73](https://github.com/kajisho5/volund/issues/73) 部品と操作、[#70](https://github.com/kajisho5/volund/issues/70) 文字入力、[#62](https://github.com/kajisho5/volund/issues/62) 負荷、[#63](https://github.com/kajisho5/volund/issues/63) 操作卓とメーター、[#58](https://github.com/kajisho5/volund/issues/58) ブラウザ等の製品全体への対応です。

## 3. 既存の計画と合わせて確かめる

- [#48](https://github.com/kajisho5/volund/issues/48) 差し替えと隔離、[#51](https://github.com/kajisho5/volund/issues/51) AI連携、[#52](https://github.com/kajisho5/volund/issues/52) 録音時の遅延。利用者の承認、ロック、取り消しは仕様17章に従う。
- [#29](https://github.com/kajisho5/volund/issues/29) Windows・macOSでの実機DAW等の試験、[#53](https://github.com/kajisho5/volund/issues/53) AUの値、[#98](https://github.com/kajisho5/volund/issues/98) Windowsのリンク、[#57](https://github.com/kajisho5/volund/issues/57) LV2、[#79](https://github.com/kajisho5/volund/issues/79) ARA。形式やOSをまたいだ互換性は個別に確認する。
- [#38](https://github.com/kajisho5/volund/issues/38) [#55](https://github.com/kajisho5/volund/issues/55) 配布、[#61](https://github.com/kajisho5/volund/issues/61) 未知の機材の確認。共有した曲から勝手にバイナリを読み込まない。

## 4. どこまで確認できたか

Linux x86_64 の同一環境、別プロセスの `volund listen` で、Plain Gain を 0 → −6 → 0 dB に設定し直すと最初と最後のWAVが一致しました。First Blade は同じ入力とHard設定で2回のWAVが一致しました。これはSMIDJAの準備として行った追加の予備試験です。SMIDJAでの曲全体の別PCへの移行やUndoは今後検証します。

本体側の比較は、同一素材・状態・イベントを持つ曲をLinuxの2台で開き、操作面だけを変えても基準PCMが同じか、パラメーター変更と復元の後も一致するかを確かめます。音声機器への変換と部屋の響きは比較から除きます。曲全体の履歴、配線、FFmpeg、録画、Web公開、素材の許諾、長期保存はSMIDJAで担当します。

## [#101](https://github.com/kajisho5/volund/issues/101)　listen: report the first bit difference before time alignment

- デコードしたサンプルのビット列を先頭から同じ位置で比較し、最初の不一致フレームとチャンネルをJSONで取得できる。既存の知覚上の差と位置補正の結果は変えない。
- 片方だけ末尾が長い場合は、最初に欠けた位置と両方の長さを返せる。
- 同一、上記の微差、後からもっと大きな差が現れる場合、1フレーム移動、長さ違いを検査する。

## [#102](https://github.com/kajisho5/volund/issues/102)　Identify the exact sound engine behind a released product

同じ製品IDと表示バージョンでも、処理の異なるビルドがあり得ます。SMIDJAで共有した曲を開くとき、必要な処理の版と手元の版を、音を鳴らす前に照合したいです。

0fbe3ef の仕様9章・15章、volund.lock、First Blade のビルドを確認。パラメーター番号と過去の試験曲はあります。必要なのは配布物をまたいで処理の版を識別する情報です。#55 の配布、#74 の保存項目と関連します。

- 製品ID、スイート内の製品、表示版、処理の版、対応する保存形式、VOLUNDの版、形式と対象CPUを機械可読で出せる。形式・CPU別のバイナリの識別と処理の互換性を区別する。
- 同じ表示版でDSPだけが異なる場合を識別する。表示だけが違う例、古い識別情報のない例もテストする。
- 新しいDAW規格を必須にせず、ビルド時に付ける一覧などで照合できる。識別情報だけで音が一致したとは報告しない。

## [#103](https://github.com/kajisho5/volund/issues/103)　Replay a user-supplied render from saved product state in a fresh process

別の人が同じ設定で開けるかを調べるために、1製品だけ取り出し、入力・状態・操作を保存して別プロセスで再生したいです。曲全体の配線や履歴はDAWで扱います。

0fbe3ef で First Blade の同じWAVに drive=22、tone=5600、shape=Hard、volund.output=-15 を指定し、listen の別起動で出力一致を確認しました。#81 の固定値入力と、仕様15章の回帰用試験曲があります。任意の素材と、実際に保存した状態・時間付き操作を一緒に渡す手順が必要です。

- 初期状態、入出力とサイドチェイン、レート、ブロック条件、曲上の開始位置・テンポ、時刻付きパラメーターとノート、助走・末尾の範囲を再生用の記録に含める。対象外の情報は明示する。
- キャッシュなしの新規プロセスで復元し、正しい製品か確認して、元の入力と参照出力を上書きせずに比較できる。#101 と連携。
- 途中で値が動く例と余韻が残る例を検査。変更して元の状態を読み直した場合にも再現を検査する。再現不能、未検査、一致を区別する。
- 音声・状態の書き出しは明示操作だけ。参照先を自動実行、外部送信しない。

## [#104](https://github.com/kajisho5/volund/issues/104)　temper: aggregate existing per-product reports across CI environments

[スイートの試験](https://github.com/kajisho5/volund/blob/0fbe3ef/tests/suite.rs#L55-L71) でも、製品別・形式別に `report.json` のS14とスキップ理由を検査しています。

今回の提案は複数の環境で出力した既存のレポートを製品ごとに一覧にすることです。DSPや基準曲の再実装は不要です。既存のJSONとCI情報だけで集計できる部分は外部ツールで扱えます。

**完了条件案**

- 同じ基準曲・製品・処理の版を照合した上で、OS、CPU、形式、サンプルレートごとに検査結果を並べられる。識別情報が足りない場合は比較保留にする。#102 参照。
- S14のビット一致と許容差内の合格を区別し、失敗、スキップ理由、未提出も表示できる。
- 既存の6環境を例に、1製品だけの差、スキップ、レポート欠損が混在しても全件一致と表示しない。

## [#105](https://github.com/kajisho5/volund/issues/105)　List the samples, impulse responses and other assets needed to restore a sound

同じ機材とノブの値でも、サンプルやIRが違うと音が変わります。別のPCで必要な素材を確認し、作者の機材がなくても欠損の理由を説明したいです。

0fbe3ef の仕様9章と #43、#74 を確認。ファイルを選んで開き直すことや保存値の互換性に加え、製品が参照する外部素材を列挙・照合する共通の方法を相談したいです。

- 必要な素材の役割、安定したID、内容の識別値、内蔵か外部か、欠損時の動作を音声スレッド外で取得できる。外に渡す一覧は絶対パスと秘密情報を含めない。
- 移動して内容が同じファイルと、同名で中身が違うファイルを区別。リンク切れ、再指定、再読込の試験を追加する。
- 一覧を出すことと再配布を分離し、権利が分からない素材を勝手に同梱・取得しない。解決不能な場合に無断で既定音へ置き換えない。

## [#106](https://github.com/kajisho5/volund/issues/106)　Support the Rust drawing API in applications outside a plugin window

0fbe3ef の src/view/piece.rs では Piece、Stage::new、paint、step が使えます。SMIDJAのモックはこの経路で描画済みです。一方、AGENTS.mdの互換性を約束する範囲にviewは含まれていません。#36 の製品内の画面と #47 の単体プログラムとは別の利用方法です。

- 外部アプリ向けにサポートする最小のRust APIと互換性の範囲を決める。内部の型をすべて公開する必要はない。
- リポジトリ外の利用例から、サイズ変更、明暗、100%と200%、部分再描画、フォーカス解除を試せる。
- Linuxで同じ状態を繰り返し描いた結果を比較し、静止時に不要な更新を要求しないことを確認する。

## [#107](https://github.com/kajisho5/volund/issues/107)　Build the drawing layer alone for WebAssembly without copying private source files

受け手がプラグインをインストールしなくても、作者が使った操作面をブラウザで見られるようにしたいです。#58 の製品全体の移植とは切り分けて、描画だけを対象にします。

0fbe3ef で cargo check --lib --target wasm32-unknown-unknown を実行すると、panic=abort、極小数の扱い、mathのfuse等で停止します。現状の対象外であることは承知しています。kajisho5/smidja の parts/web/build.sh は view のファイルを抽出し、日本語書体の検索処理を書き換えて動かしています。

- ソース複製や内部ファイルの置換なしで、公開された描画部分のみを wasm32-unknown-unknown へビルドできる。#106 と連携。
- 呼び出し側が許可された書体データを渡せる。OSファイルにアクセスしない環境で日英、欠落字、拡大を試す。
- 既存のネイティブDSPのpanic・極小数・再現性の検査を弱めない。ブラウザでの描画成功をDSP検証と区別する。

## [#108](https://github.com/kajisho5/volund/issues/108)　Carry full input events through an embedded Rust view

同じつまみを右クリックで設定し、CtrlやCmdで操作し、名前には日本語を入力したいです。OS固有処理をホストに置き、部品側が必要とする情報の境界を決める提案です。

0fbe3ef の src/view/piece.rs の Touch は位置・押下回数・fine 等、Key は文字や移動キーを扱います。SMIDJAでは parts/src/base/event.rs に独自の入力型が必要でした。#70 のIME対応と #73 の自作部品を、外部のRustアプリ側からも扱うための課題です。

- 右・中ボタン、修飾キー、ピンチ、変換中と確定の文字列、ドラッグの中断を、必要な部品に渡せる。既存のPieceを壊さない。
- カーソル変更、クリップボード要求、ファイルを落とす操作は、アプリ側が可否を決められる。部品が無断でファイルを開かない。
- フォーカス消失時に操作を閉じ、IME確定文字を二重入力せず、未処理キーをホストに返す。#106 の使用例で試す。

## [#109](https://github.com/kajisho5/volund/issues/109)　Support Linux screen readers in the standard and embedded views

目の見えない人が標準の窓でも並べ替えた操作面でも、コンプの閾値を見つけ、今の値と単位を聞き、変更して元に戻せるようにしたいです。

既存の #33 の終了条件はWindowsとmacOSです。0fbe3ef には Piece::says() があります。Linux側でどのように役割・状態・操作を支援技術へ渡すか、埋め込み時の境界と一緒に決めたいです。実機でのOrca操作は未確認です。

- 標準部品に安定したID、役割、名前、値、単位、範囲、操作、無効理由、フォーカス順を定義する。外部アプリが同じ情報を受け取れる。
- LinuxでAT-SPIとOrcaを使い、選択、数値変更、取消、ページ移動をポインターなしで試す。メーターの連続更新で発話を遮らない。
- 別レイアウトへの切替時に同じパラメーターへフォーカスを戻す。消えた場合の移動先を決める。

## [#110](https://github.com/kajisho5/volund/issues/110)　Let a host change the control layout without changing the sound

同じコンプを、作者は針と2つのつまみ、受け手は曲線と数値で操作したいです。音と画面を別に共有するため、ホストが利用できる操作情報と、表示変更が許される範囲を明確にしたいです。

0fbe3ef の仕様11章、look --json、#36 #42 #63 #73 を確認。製品が決めるUIとは別に、ホストが実行中に表示を変更する際の契約が必要です。新しいプラグイン規格は前提にしません。

- 既存の形式のAPIまたは製品側の明示的な記述から、製品ID・安定したパラメーターID、単位、変換、選択肢、読出専用値、書込みと自動化の可否を対応付けられる。取得不能は明示する。
- 見た目だけの切替ではDSPを再生成せず、隠れた値・状態・オートメーションを保持。接続と音を変えず、同じ入力でPCMの一致を試験する。
- 操作中の切替や別の操作面からの更新で、古い値を送り返さない。利用できない操作は標準面に戻れる。#51 の承認とロックを迂回しない。

## [#111](https://github.com/kajisho5/volund/issues/111)　Document how a Rust host can run and verify a VOLUND CLAP product offline

0fbe3ef では tool/host/ に検査用ホストがあり、#47 は単体実行、#49 は窓なしと再生キャッシュの制御を扱っています。独立したRustアプリから再利用できる範囲と、CLAPの標準APIで実装すべき範囲を整理したいです。

- 公開APIの境界を決める。検査用ホストを公開しない場合も、公式例1本を外部ホストで検査できる最小手順と入出力を残す。
- ロード、ポート照合、状態復元、処理開始、テンポ・位置・ノート・パラメーター、停止と再開、遅延と余韻、破棄の順序を例示。音声スレッドで確保、ロック、ファイル操作を行わない。
- Plain Gainと状態を持つ1製品で、画面やオーディオデバイスなしに保存・再読込とブロック長変更を試す。#103 の参照出力と照合し、不一致の条件を報告する。

## 第0.12稿　機材とシーク

VOLUNDの0fbe3efでexamples、src/dsp、仕様8.3と既存の公開課題を再確認した。以下は追加提案。SMIDJAの実装はこれらの完了を前提としない。

| Issue | 確認したこと | 提案と確認方法 |
|---|---|---|
| [#113](https://github.com/kajisho5/volund/issues/113) | Compressorの処理部品を使ってSMIDJAで製品化できた | 検出入力付きの標準作例。未接続・無音・遅れたパルスを区別する |
| [#114](https://github.com/kajisho5/volund/issues/114) | Filterとresponseで処理と特性表示を組み立てられた | 3バンドEQの標準作例。複数のサンプルレートで表示と実測を照合する |
| [#115](https://github.com/kajisho5/volund/issues/115) | 内部の再生メモリに再計算の許容差がある。外部ホストでの厳密な再現には履歴の上限が必要 | ゼロ・有限・不明を区別して取得。SMIDJAのseek-checkで全段の出力を比較する |
| [#116](https://github.com/kajisho5/volund/issues/116) | 公開部品に矩形窓の移動RMS検出器が見当たらない | 窓の境界・逆相・リセット・長時間の累積誤差を直接計算と照合する |
| [#117](https://github.com/kajisho5/volund/issues/117) | フィルターと検出器を組み合わせる作例が欲しい | ダイナミックEQまたはディエッサー。対象帯域と帯域外での減衰を比較する |
