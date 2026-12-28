# 世界の制作環境と研究から学ぶ

2026年12月28日調査。製品・研究・規格・コミュニティ・特許の94件を比較した。リンク先は当日の公開資料。製品の説明と実測を区別し、右端にSMIDJAで試す提案を記した。

## 調査で変えるべき優先順位

1. **最初の共有単位を1音にする。** Chrome Music Labの入りやすさ、BeepBoxの共有の軽さ、BandLabの複製許可を組み合わせる。1曲作り切る前から人に教えられる。
2. **機材一式を再現できることを最優先する。** Linuxで環境を組み直す負担は大きい。全員が同じ標準機材を使えるようにし、処理の版と素材もそろえる。音と設定を一緒に渡す。
3. **AIに「教えて」と「ここは変えないで」を用意する。** 人とAIの共通操作や自動ミックスには先行例がある。音を変えた理由を学べることと、作者が大事にした箇所を守ることを評価軸にする。
4. **作品の寿命を製品の寿命から切り離す。** 自分の端末と静的Webだけで聴けるものを残す。再編集できるデータ、来歴、許可、音声の検査結果も渡す。

## 調べ方と限界

英語・日本語・中国語・韓国語の検索と、欧州各国を含む公式サイト、研究者の公開資料、GitHub、Hacker News、専門フォーラムを照合した。日本語のYahoo!検索、韓国のNAVER等を入口に利用。Google検索は中継ページ、Bingは関連の薄い結果が多く、根拠は本文を確認した資料を優先した。国別の市場占有率や全世界の網羅性は示せない。

[Redditの制作例](https://www.reddit.com/r/HybridProduction/comments/1y8ow5g/i_built_an_opensource_daw_in_about_a_week_using/) と [LinuxMusiciansの議論](https://linuxmusicians.com/viewtopic.php?t=28226) は検索結果の要約のみ。本文を確認できず、94件の比較と評価には含めなかった。コミュニティでの個別の声と、製品の一般的な性能は区別した。非公開ロードマップは推定せず、公式の計画と更新履歴を区別した。前回のMUSA・X調査は[前回の調査表](research.md)に残す。

特許はJustiaで公開された米国文献の概要と請求項1を中心に選別した。Google Patents、WIPO、欧州の検索画面、日本のJ-PlatPatはアクセス制限や保守表示で詳細を確認できなかった。特許の有効性、他国の対応出願、全請求項と実装との対照、事業上の実施自由は未判定。権利侵害や「世界初」を結論づける資料ではない。



## 音で遊び、作り方まで渡す

| 出典 | 確認事項 | SMIDJAで試すこと |
|---|---|---|
| [Chrome Music Lab](https://musiclab.chromeexperiments.com/) | 登録せず実験でき、Song Makerは曲を共有できる。 | 最初の試聴を登録や課金の後ろに置かない。 |
| [BeepBox](https://www.beepbox.co/) | 小さな曲の情報をURLに入れ、オフライン版も提供。 | 機材のいらない短い体験。録音や個人情報はURLに入れない。 |
| [BandLab](https://help.bandlab.com/hc/en-us/articles/48041963115033-Forking-Songs-and-Projects) | 公開した曲を複製できるか作者が別に決める。 | 聴く権利と派生版を作る許可を分ける。 |
| [Soundation](https://soundation.com/) | 共同編集とリンクによるプロジェクト・プリセット共有。 | 曲全体のほか、1音、1つまみ、1機材でも渡せるようにする。 |
| [Audiotool](https://www.audiotool.com/) | ブラウザ制作、公開、リミックス、アプリ開発を案内。 | 気に入った部分から自分用のコピーを作る。 |
| [Patchstorage](https://patchstorage.com/) | 機材や環境別にパッチを共有。 | 必要機材、対応版、試聴音、作者のコツを同じ場所に置く。 |
| [Sonic Pi](https://sonic-pi.net/) | コードを通して演奏や音作りを学べる。 | つまみを動かした意味を人が読める操作手順にする。 |
| [Mixup.media](https://mixup.media/en) | 音量をそろえた確認、コメント、承認版の管理。 | 提案への返答を時刻と版に付ける。公開コメントは任意。 |
| [ccMixter](https://ccmixter.org/) | リミックスを通じた制作と共有。 | 親作品、変更点、許可を継承する経路を残す。 |
| [OSARA](https://osara.reaperaccessibility.com/) | 読み上げ利用者向けのトラック・音符の選択や移動。 | 見た目を変えても操作の名前と移動順を保持する。Linux側の支援技術は別途実機確認。 |
| [WCAG 2.2](https://www.w3.org/TR/WCAG22/) | キーボード、焦点表示、ドラッグ代替などの基準。 | 共有ページと操作面で別々に試験する。 |
| [W3Cの音声・動画アクセシビリティ](https://www.w3.org/WAI/media/av/) | 字幕、文字起こし、視覚情報の説明。 | 録画した操作を文字でも追えるようにする。 |

## AIと人が一緒に作る道具

| 出典 | 確認事項 | SMIDJAで試すこと |
|---|---|---|
| [MUSA](https://sigboost.audio/musa/) | 拡張で構成したDAW、MCP、画面変更、外部サービス連携。 | 見た目、処理、配線の変更権限を分ける。 |
| [Icarus](https://www.torinhopkins.com/research/icarus/) | Linuxで人、AI、機器が同じ操作に触れ、画面のマクロもデータで定義。 | AIの操作中も手を出せる。人が触った値の制御をAIから戻す。 |
| [DSPark Studio](https://cristianmoresi.com/dspark-studio) | ヘッドレスでMCPから音を測定、調整、レンダー、確認。 | 試聴の音と採否の記録を同じ版から渡す。 |
| [Suno Studio](https://suno.com/studio-welcome) | 動画をタイムラインに置き、MIDIやステムを編集。 | 外部音源の試聴にも映像上の位置を残す。 |
| [Mozart AI](https://mozartai.com:443/) | 生成、編集、マスタリング、映像、APIやMCPの入口。 | サービス間の移動を減らす。認証や課金はプロジェクトから分離。 |
| [Product Hunt・Mozart Studio](https://www.producthunt.com/products/mozart-ai) | 製品発表にVSTを使う制作環境の記載。 | 発表と実際に使える形式・OSを分けて扱う。 |
| [Splice Create](https://splice.com/blog/introducing-splice-create/) | 素材ライブラリ、音源、VSTを制作環境と統合。 | 取り込み時に素材の出典と利用条件を持つ。 |
| [Audacity OpenVINO](https://www.audacityteam.org/blog/openvino-ai-effects/) | PC上でローカル実行する音声処理。 | 未公開の声を端末内だけで処理できる経路を用意。 |
| [sonible smart:comp 3](https://www.sonible.com/products/smartcomp3/) | 圧縮設定を面上で探索し複数トラックをまとめて操作。 | 候補を点で聴き比べ、変更された値を一覧にする。 |
| [MeldaProduction MCompare](https://www.meldaproduction.com/MCompare) | 音量差による思い込みを減らす比較。 | 試聴時の補正を記録し、納品データに混ぜない。 |
| [IRCAM SOMAX2・フランス](https://forum.ircam.fr/projects/detail/somax-2/) | 対話的な即興と生成を研究。 | AIの提案は演奏中にも断れて、いつでも人へ戻せる。 |
| [IRCAM Partiels・フランス](https://forum.ircam.fr/projects/detail/partiels/) | 音響分析と表示。 | 差分の出た時刻と分析結果を一緒に開く。 |

## アジアの制作環境

| 出典 | 確認事項 | SMIDJAで試すこと |
|---|---|---|
| [中国・音虫 SoundBug](https://www.soundbug.com/) | 編曲・録音ソフトに教材とプロジェクトのひな型を併設。 | 共有した実例そのものを短い教材にする。 |
| [中国語版 Tunee](https://www.tunee.ai/zh-CN) | 音楽と映像の制作アシスタント。 | 区間ごとの候補と元の版を残す。 |
| [中国・汽水音乐 妙响](https://music.douyin.com/studio) | 音楽、動画、バーチャルシンガーの制作を案内。 | 歌声の利用条件と動画の公開許可を分ける。 |
| [ACE Studio](https://docs.acestudio.ai/) | MIDIと歌詞からの歌唱、MIDIによる楽器演奏の生成。 | 音声と演奏情報を両方渡せるようにする。 |
| [韓国・Gaudio Lab](https://www.gaudiolab.com/) | 台詞・音楽・効果音の分離、字幕同期、音量処理。 | 録画から説明の声だけを除ける別トラック設計。 |
| [韓国・POZAlabs](https://www.pozalabs.com/) | 音楽を作り所有できる人を増やすという企業方針。 | 作者名や利用条件を本人が確認できる画面を用意。 |
| [Supertone／Antinode](https://antinodeaudio.com/) | 話し声と背景の分離、空間に合わせる音声処理。 | 録画の声と部屋の響きを別に扱う。 |
| [Synthesizer V](https://dreamtonics.com/synthesizerv/) | オフラインで歌唱を編集し、ピッチや発音を調整。 | 調整した発音や表現をAIが上書きしない。 |
| [Roland Zenbeats](https://www.roland.com/jp/products/rc_zenbeats/) | 端末間の受け渡し、ステムやループの書き出し。 | スマホで見つけた音をLinuxの曲に持ち込む。 |
| [ABILITY 5](https://www.ssw.co.jp/products/ability5/) | 作曲・アレンジ支援と専門的な編集を組み合わせる。 | 入門操作と詳細編集で同じ曲を使う。 |
| [Neutone Morpho](https://neutone.jp/morpho) | 入力をモデルで変換し、好みのモデルも作れる。 | モデル名、版、入力素材の由来、変換比率を記録する。 |

## 現行DAW・Linux・公開された開発情報

| 出典 | 確認事項 | SMIDJAで試すこと |
|---|---|---|
| [REAPER](https://www.reaper.fm/about.php) | 録音、編集、拡張、複雑な配線と納品。 | 機能数に加えて曲の移行、拡張、速度を同一条件で測る。 |
| [REAPER更新履歴](https://www.reaper.fm/whatsnew.txt) | 7.86の実際の修正に一括変換、設定移行、HiDPIがある。 | 不具合の再発防止を互換試験に加える。 |
| [Ableton Live](https://www.ableton.com/en/live/) | Capture Automationで触った後から操作を取り込める。 | 直前の操作を本人が選んで残す。無断でマイクは録らない。 |
| [Ableton Beta](https://www.ableton.com/en/beta/) | β版を試す入口を公開。 | 予告と実際のリリースを別に管理する。 |
| [Logic Pro](https://www.apple.com/logic-pro/) | コード認識、演奏支援、ステム分離、テイクの選択。 | 原演奏を固定し、伴奏や候補部分だけ試す。 |
| [Pro Tools](https://www.avid.com/pro-tools/whats-new) | 更新履歴にステム分離、MPE、音声認識など。 | 演奏表現と録画字幕を失わない移行試験。 |
| [Bitwig Studio](https://www.bitwig.com/whats-new/) | ノートに伴う変調、ARA連携、ステム出力。 | 音符を動かすと付随する表現も動くことを検査。 |
| [Bitwigのホスト方式](https://www.bitwig.com/userguide/latest/vst_plug-in_handling_and_options/) | 機材単位の別プロセス実行や例外設定。 | 不安定な外部機材の停止で曲や録音が失われないようにする。 |
| [Ardour 9.11](https://ardour.org/whatsnew.html) | VST3関連のクラッシュ対策が公開更新にある。 | 落ちる機材を用意した障害試験を行う。 |
| [Audacityロードマップ](https://github.com/audacity/audacity/wiki/Roadmap) | UI基盤の移行と再構成を記載した2024年の計画。 | 長期の約束と実測済み仕様を別にする。 |
| [Zrythm](https://www.zrythm.org/en/index.html) | プロジェクトと一緒に取消履歴を保存できる。 | 翌日でも編集の理由をたどって戻れるようにする。 |
| [Device DAW](https://devicedaw.github.io/) | Linuxの複数CPUと表示方式を案内。 | WaylandとX11を分けて確認。 |
| [PipeWire](https://docs.pipewire.org/page_latency.html) | ポートの遅延情報が動的に変わる。 | 機器追加の前後で録音位置を測り、補正履歴を残す。 |
| [Ardourの遅延補正](https://manual.ardour.org/synchronization/latency-and-latency-compensation/) | 同期と遅延の管理を説明。 | 録音のずれとプラグインの遅れを別に測る。 |

## 開発者・利用者の声

| 出典 | 確認事項 | SMIDJAで試すこと |
|---|---|---|
| [KVR Audio](https://www.kvraudio.com/forum/viewtopic.php?t=633481) | 音を生成するたびにDAWから出し入れする面倒を投稿者が指摘。 | 選択範囲へ試聴結果を戻し、元のテイクと切り替える。 |
| [Gearspace・往復遅延](https://gearspace.com/threads/audio-interface-low-latency-performance-data-base.618474/) | 機器の申告値と実測値を比較する長期の議論。 | 申告値とループバック実測値を並べる。 |
| [Gearspace・Perception AB](https://gearspace.com/threads/perception-ab-major-upgrade-loudness-matched-bypass-an-entire-mix-with-one-click.1350222/) | 音量と遅延をそろえてバイパスする製品紹介。 | 比較時に音量と時間軸を別々に確認。 |
| [Hacker News・Linux DAW](https://news.ycombinator.com/item?id=46419968) | 環境の再構築と古い機材の再現に苦労したという声。 | 機材がなくても聴ける音声を同梱。 |
| [Hacker News・Device](https://news.ycombinator.com/item?id=50704595) | Linux対応の個人開発DAWについて実例を求める議論。 | 画面と一緒に、本当に作った音と手順を出す。 |
| [Hacker News・Audiocube](https://news.ycombinator.com/item?id=42877399) | 立体音響DAWの制作者による紹介。 | 聴取位置を共有する際にマスター音声と区別。 |
| [Ardourフォーラム・ポート追加](https://discourse.ardour.org/t/in-big-sessions-when-new-jack-port-is-appearing-in-the-system-the-ardour-sound-is-cut/112716) | 大きなセッションでJACKポート追加時に音が切れるとの報告。 | 録画開始やUSB接続を伴う試験を追加。 |
| [Ardourフォーラム・レート変更](https://discourse.ardour.org/t/jack-sample-rate-always-wrong-when-creating-or-opening-w-pw-jack-in-linux-error-this-session-was-created-in-48k-but-ardour-is-running-in-44-1k-or-vice-versa/110670) | 44.1 kHzと48 kHzの食い違いの報告。 | 曲を開く前にレート差と選択肢を表示。 |

## 研究から導く検証項目

| 出典 | 確認事項 | SMIDJAで試すこと |
|---|---|---|
| [MixAssist](https://arxiv.org/abs/2507.06329) | 制作者12人、7セッションの共同ミックス対話431ターンを収集。 | AIの編集だけでなく、ユーザーが理由を理解して次に自分で直せるかを測る。 |
| [Agentic Music Post-Production](https://arxiv.org/abs/2610.29093) | グループ化と手直しできる処理計画を扱う。 | 既存の配線を固定し、再配線は選択可能な別案にする。 |
| [ST-ITO](https://arxiv.org/abs/2410.21233) | 参照音に向けたエフェクト設定の反復探索。 | 評価指標と人の好みの違いを残す。 |
| [DAWZY](https://arxiv.org/abs/2512.03289) | 抽象的な音の要望を具体的な編集へ移す研究。 | 曖昧な言葉を数値差分と試聴に変換してから適用。 |
| [DawDreamer](https://arxiv.org/abs/2111.09931) | オフラインでDAWの処理を扱う。 | 同じ入力をCLIとGUIから投入し出力照合。 |
| [HAIM](https://arxiv.org/abs/2606.01686) | 音楽制作における人とAIの関与を追跡する研究。 | 生成物全体のラベルだけでなく工程の履歴を本人が確認。 |
| [StudioBench](https://arxiv.org/abs/2611.28902) | 映像・音声を含む一連の制作を複数タスクで評価。 | 録画を含め、途中の修正・やり直しまで完走するか試す。 |
| [ISMIR 2025・ITO-Master](https://ismir2025program.ismir.net/poster_59.html) | 客観評価と主観的な聴取試験を組み合わせる。 | 同じ設定を再現できたことと、好みを別に採点する。 |
| [ISMIR 2022・自動ミックス](https://ismir2022program.ismir.net/poster_11.html) | 学習範囲外のデータを使う条件を研究。 | ジャンル、地域、編成が異なる素材でも評価。 |
| [JAES・ミキシンググラフ](https://aes.org/publications/elibrary-page/22917.pdf) | 処理を減らしつつ適合度を保つ研究。 | 目標を満たす案が複数なら、装置が少なく手で直しやすい案も出す。 |

## 交換・保存・権利の仕様

| 出典 | 確認事項 | SMIDJAで試すこと |
|---|---|---|
| [DAWproject](https://github.com/bitwig/dawproject) | トラック、装置、ノート、オートメーション等を表現する交換形式。 | RPPと並行して対応する。独自機能の欠落表を付ける。 |
| [ProjectConverter](https://github.com/git-moss/ProjectConverter) | 既存DAWからの変換ツール。 | 同じ試験曲を往復し失った項目を列挙。 |
| [Standard MIDI Files](https://midi.org/standard-midi-files) | 演奏を渡すファイル形式。 | 機材や最終音を別に残す。 |
| [MusicXML](https://www.musicxml.com/) | 楽譜情報の交換。 | 音源が使えなくても人が演奏し直せるようにする。 |
| [米国議会図書館の音声推奨形式](https://www.loc.gov/preservation/resources/rfs/audio.html) | 埋込メタデータ付きBroadcast WAVE等を推奨。 | 個人情報を点検した上で保存用マスターに利用。 |
| [EBU Tech 3285](https://tech.ebu.ch/publications/tech3285) | 放送向けWAVの仕様。 | 時刻と素材の情報を保存する。 |
| [EBU Tech 3306](https://tech.ebu.ch/publications/tech3306) | 大容量音声用の拡張形式RF64。 | 長い録音に備える。現行の後継規格との対応を確認する。 |
| [RFC 9639](https://www.rfc-editor.org/rfc/rfc9639.html) | FLAC可逆圧縮の仕様。 | 容量を減らす選択肢。復元後にPCMを比較。 |
| [RFC 8493 BagIt](https://www.rfc-editor.org/rfc/rfc8493.html) | ファイル群と検査用一覧をまとめる規約。 | 保存用の欠損検出。今回の見本は簡易検査一覧のみ。 |
| [RO-Crate 1.2](https://www.researchobject.org/ro-crate/specification/1.2/) | 資料と関連データを説明するメタデータ。 | 作品、版、素材、機材、説明文の関係を保つ。 |
| [W3C PROV-O](https://www.w3.org/TR/prov-o/) | 実体、行為、関係者の来歴を記述。 | 作者と編集操作を別々に追跡。匿名で渡す選択肢も残す。 |
| [Software Heritage](https://www.softwareheritage.org/save-reference-research-software/) | ソフトウェアの保存と参照方法。 | 権利のある公開コードの版を記録し、再構築に備える。 |
| [Creative Commons](https://creativecommons.org/cc-licenses/) | 表示、改変、利用条件の異なるライセンスを案内。 | 作者が権利を持つ部分だけに選択可能とする。 |
| [文化庁・AIと著作権](https://www.bunka.go.jp/seisaku/chosakuken/aiandcopyright.html) | 日本の考え方や関連資料。 | 入力素材の利用、生成結果の利用、公開を分けて点検。 |
| [FFmpegライセンス](https://ffmpeg.org/legal.html) | 有効にする機能により適用条件が変化する。 | ビルド設定と配布条件をリリースごとに保存。 |
| [Steinberg VST3 SDK](https://github.com/steinbergmedia/vst3sdk) | 公式の現行SDKはMITを案内。 | 個々のプラグインや商標は別に確認。 |
| [CLAP](https://github.com/free-audio/clap) | ホストとプラグインのインターフェース。 | 形式対応と出力の再現性検証を分離。 |
| [EBU R 128](https://tech.ebu.ch/publications/r128) | 放送のラウドネス基準。 | 試聴時の基準と配信先の納品値を混同しない。 |
| [ITU-R BS.1770](https://www.itu.int/rec/R-REC-BS.1770/en) | ラウドネスとトゥルーピークの測定手順。 | 測定器、版、時間範囲とチャンネル構成を記録。 |

## 米国特許・公開出願の一次選別

| 出典 | 確認事項 | SMIDJAで試すこと |
|---|---|---|
| [US9654869](https://patents.justia.com/patent/9654869) | 複数トラックからの特徴抽出と制御設定。 | 自動ミックスの入力と制御手順。 |
| [US9304988](https://patents.justia.com/patent/9304988) | 意味情報を使う音声制作。 | 自然言語による音の指示と特徴量の関連。 |
| [US11469731](https://patents.justia.com/patent/11469731) | 楽器間のマスキングの特定と軽減。 | 複数トラックにまたがるEQ提案。 |
| [US10635389](https://patents.justia.com/patent/10635389) | 音声の特徴に応じた処理の自動決定。 | 処理順とパラメーター推定。 |
| [US20250201275A1・公開出願](https://patents.justia.com/patent/20250201275) | 異なる版のメディア作品から差分を作る外部処理。 | 他DAWを含む差分表示と履歴。 |
| [US12694856](https://patents.justia.com/patent/12694856) | 編集位置付近の情報を使う音楽入力操作。 | 状況に応じた入力の変更。 |
| [US8822803](https://patents.justia.com/patent/8822803) | 配列を変更できる音楽用ボタン。 | 演奏パッドの配置と音階変更。 |
| [US7714222](https://patents.justia.com/patent/7714222) | ネットワーク経由で音楽の貢献を共同管理。 | 親作品、素材、派生版を扱う公開機能。 |

## GitHub追加調査

[92件のスター順CSV](github-extra.csv)　前回と重複9件、新規83件。前回の824件と合わせた名前の重複除外後は907件。関連技術や検索に混ざった別分野を含む。星は機能や安全性の保証には使わない。

| 追加候補 | ★ | 試す点 |
|---|---:|---|
| [Sonic Pi](https://github.com/sonic-pi-net/sonic-pi) | 12,360 | 手順を見ながら音楽で遊ぶ |
| [BeepBox](https://github.com/johnnesky/beepbox) | 1,252 | 小さな作品の受け渡し |
| [DAWproject](https://github.com/bitwig/dawproject) | 1,072 | 他のDAWへ持ち出せる構造 |
| [Music Blocks](https://github.com/sugarlabs/musicblocks) | 977 | 文字が苦手な人にも操作を組み立てられる画面 |
| [DawVert](https://github.com/DawVert/DawVert) | 446 | 交換時の欠落箇所を可視化 |
| [ProjectConverter](https://github.com/git-moss/ProjectConverter) | 114 | 変換の比較試験 |
| [Open Audio Stack Registry](https://github.com/open-audio-stack/open-audio-stack-registry) | 77 | 機材、プリセット、由来の検索 |
| [SnapTrack](https://github.com/jakeyjakeyy/SnapTrack) | 6 | 制作画面から版を残す |
| [Wit](https://github.com/sep-lab/Wit) | 4 | ファイル単位と音の差分を区別する |

検索ごとに sort:stars を付けて先頭20件まで取得。関連する基盤の候補を足し、98の名前を照合した。未取得6件は musicblocks/musicblocks、zam-plugins/zam-plugins、Wasted-Audio/awesome-linux-audio、web-audio-modules/sdk、reaper-oss/OSARA、ro-crate/ro-crate。OSARAの公式ページとMusic Blocksの別名義は別途確認した。

| ID | 検索語または候補群 | 取得候補数 |
|---|---|---:|
| 1 | "DAWproject" converter | 12 |
| 2 | "music" "remix" "browser" sequencer | 2 |
| 3 | "DAW" "version control" music | 14 |
| 4 | "headless DAW" | 19 |
| 5 | "DAW" "agent-native" | 7 |
| 6 | "collaborative DAW" | 16 |
| 7 | "DAW" "accessibility" blind | 5 |
| 8 | "VST" "blind" accessibility | 0 |
| 9 | "music production" "reproducible" | 6 |
| 10 | "DAW" "音乐制作" Agent | 0 |
| 11 | "daw" "작곡" ai | 0 |
| 12 | "audio plugin" "AI" generate dsp | 1 |
| 13 | "audio" "DAW" "project" archive preservation | 0 |
| 14 | "DAW" "mixing" benchmarks agent | 0 |
| 15 | 追加基盤 | 16 |
