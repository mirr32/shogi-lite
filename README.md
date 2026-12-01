# shogi-lite

[![build](https://github.com/mirr32/shogi-lite/actions/workflows/build.yml/badge.svg)](https://github.com/mirr32/shogi-lite/actions/workflows/build.yml)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#ライセンス)

AI チャット(claude.ai など)と相談しながら指すための、Windows 11 向けの軽量な将棋盤です。
盤面と反則判定はアプリが受け持ち、チャット相手の AI(Claude)は局面の説明・候補手の解説・自分の指し手を担当します。指導対局のように、一手ごとに感想や候補手を聞きながら指せます。

A tiny Windows shogi board for playing against an AI chat assistant (such as Claude on claude.ai) one move at a time, with comments on every move. The app handles the board and the rules; you copy the position into the chat and paste the reply back. → [English summary](#english)

<!-- スクリーンショット: docs/screenshot.png を置いたら、次の行のコメントを外す
![shogi-lite のスクリーンショット](docs/screenshot.png)
-->

- Rust + Win32 API(GDI)。GUI ライブラリなし、インストール不要の単体 exe(数百 KB)
- 平手のみ
- 局面は SFEN、指し手は USI 形式(`7g7f`、`P*5e`、`8h2b+`)、棋譜は KIF

## ダウンロード

[Releases](https://github.com/mirr32/shogi-lite/releases) から `shogi-lite-<版>-windows-x64.zip` を落として展開し、`shogi-lite.exe` を起動します。インストールや VC++ ランタイムは不要です。

署名のない exe なので、初回は Windows SmartScreen の警告が出ることがあります(「詳細情報」→「実行」)。

## Claude との対局の流れ

```
 shogi-lite                         claude.ai のチャット
 ──────────                         ──────────────────
 「対局の始め方をコピー」  ──貼る──▶  ルールと返答の形式を伝える(最初の 1 回)
 自分の手を指す
   └ 局面テキストが自動でコピー ──貼る──▶  感想・候補手の解説と、
                                          最後に「指し手: 3c3d」
 「指し手を貼り付け」     ◀──コピー──  返答を丸ごとコピー
   └ 盤に反映、また自分の番
```

アプリが合法手の一覧を局面テキストに含めるので、AI が反則手を指しても、理由つきの指し直し依頼文がすぐ作れます。

## 使い方

1. `shogi-lite.exe` を起動し、「対局」→「対局の始め方をコピー」を claude.ai のチャットに貼る(最初の 1 回だけ)
2. あなたの番: 駒をクリックし、青い印の升をクリックして指す。持ち駒は盤の横をクリック
   - 指すと Claude 向けの局面テキスト(局面図・SFEN・合法手の一覧)が自動でコピーされるので、チャットに貼る
3. Claude の返答を丸ごとコピーして「指し手を貼り付け」(Ctrl+V)。最後の「指し手: 3c3d」の行を読み取って盤に反映する
   - 反則や読み取れない手なら、理由つきの指し直し依頼文がコピーされる
4. 自分の番に相談したいときは「局面をコピー」(Ctrl+C)してチャットに貼る

| キー | 動作 |
| --- | --- |
| Ctrl+C | 局面をコピー |
| Ctrl+V | 指し手を貼り付け |
| ← / → | 一手戻す / 進む |
| Home / End | 最初へ / 最後へ |
| Ctrl+N / Ctrl+O / Ctrl+S | 新規対局 / 棋譜を開く / 保存 |
| F | 盤を反転 |

棋譜は `.kifu`(UTF-8)か `.kif`(Shift_JIS)で保存でき、ほかの将棋ソフトでも開けます。

## ビルド

```
cargo build --release
```

`target/release/shogi-lite.exe` ができます。C ランタイムは静的リンクしている(`.cargo/config.toml`)ので、exe 単体で動きます。
GitHub Actions でも PR ごとに Windows 用 exe を作っています。`v0.1.0` のようなタグを push するか、GitHub の画面でリリースを公開すると、exe の zip が [Releases](https://github.com/mirr32/shogi-lite/releases) に添付されます。

ルール部分(`src/` の `gui.rs` 以外)は OS に依存しないので、Linux や macOS でもテストできます。

```
cargo test                          # 通常のテスト
cargo test --release -- --ignored   # 時間のかかる合法手生成の検証(perft 4 手)
```

## 構成

| ファイル | 役割 |
| --- | --- |
| `src/types.rs` | 手番・駒・升目・指し手 |
| `src/position.rs` | 局面、合法手生成、反則判定(二歩・打ち歩詰め・行き所のない駒など)、SFEN、局面図 |
| `src/game.rs` | 手順、戻す/進む、詰み・投了・千日手・連続王手の千日手 |
| `src/notation.rs` | 日本語表記の入出力、Claude の返答からの指し手の抽出 |
| `src/kif.rs` | KIF の読み書き |
| `src/prompt.rs` | チャットに貼る局面テキスト |
| `src/gui.rs` | Windows の画面 |

## 今後の展望

積極コメントモード(自分の指し手を毎手しっかり講評してもらう)、AI への質問入力欄、定跡指南モード(戦法を選んで組み方を教えてもらう)、クリップボード監視、コピペなしの連携などを予定しています。詳しくは [ROADMAP.md](ROADMAP.md) を見てください。

## 貢献

Issue や Pull Request を歓迎します。バグ報告・要望は [Issues](https://github.com/mirr32/shogi-lite/issues) から、コードの変更は [CONTRIBUTING.md](CONTRIBUTING.md) を読んでからお願いします。

## ライセンス

[MIT](LICENSE-MIT) または [Apache License 2.0](LICENSE-APACHE) のどちらかを選んで利用できます(デュアルライセンス)。
配布する exe に含まれるサードパーティ製ソフトウェアの表記は [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) にあります。

特に明記しない限り、あなたがこのプロジェクトに意図して提出した貢献は、Apache-2.0 ライセンスの定義に従い、追加の条件なしに上記のデュアルライセンスで提供されるものとします。

このプロジェクトは Anthropic とは関係のない個人のプロジェクトです。「Claude」は Anthropic の商標です。

## English

**shogi-lite** is a lightweight shogi (Japanese chess) board for Windows 11, designed for playing a teaching-style game against an AI chat assistant such as Claude.

- Single native executable (Rust + Win32/GDI, no GUI framework, no installer, a few hundred KB).
- The app owns the board and the full rules (illegal-move detection, repetition, mate). The AI only talks: every turn it comments on your move, explains candidate moves, and ends its reply with `指し手: <USI move>`.
- Workflow: make your move → the position (diagram, SFEN, legal moves) is copied to the clipboard → paste it into the chat → copy the whole reply → press Ctrl+V in the app.
- Saves and loads KIF. Even-game (hirate) only.

Download the zip from [Releases](https://github.com/mirr32/shogi-lite/releases). Build with `cargo build --release`; the rules library is platform-independent and tested with `cargo test` on any OS. Planned features (detailed move-by-move coaching mode, a question box, an opening-guide mode, clipboard watching, copy-paste-free integration) are listed in [ROADMAP.md](ROADMAP.md). Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md) (Japanese, but English issues and PRs are fine).

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option. Not affiliated with Anthropic; "Claude" is a trademark of Anthropic.
