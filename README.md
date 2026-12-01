# shogi-lite

Claude とチャットで相談しながら指すための、Windows 11 向けの軽量な将棋盤です。
盤面と反則判定はアプリが受け持ち、Claude(claude.ai)は局面の説明・候補手の解説・自分の指し手を担当します。

- Rust + Win32 API(GDI)。GUI ライブラリなし、インストール不要の単体 exe
- 平手のみ
- 局面は SFEN、指し手は USI 形式(`7g7f`、`P*5e`、`8h2b+`)、棋譜は KIF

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

`target/release/shogi-lite.exe` ができます。GitHub Actions でも Windows 用 exe を作り、Artifacts に置いています。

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
