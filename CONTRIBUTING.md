# 貢献のしかた

shogi-lite に興味を持ってくださってありがとうございます。バグ報告・要望・Pull Request、どれも歓迎です。
English issues and pull requests are welcome too.

## Issue

- **バグ報告**: 再現手順と、可能なら棋譜(KIF)や局面(SFEN)を添えてください。「局面をコピー」で出るテキストを貼るのがいちばん確実です。
- **要望**: 何に困っているかを書いてもらえると、別の解き方も一緒に考えられます。
- 大きな変更(新しい画面、ファイル形式の追加など)は、PR の前に Issue で相談してもらえると手戻りが減ります。

## 開発環境

- Rust stable(`rustup` で入れたもの)
- exe のビルドには Windows と MSVC ツールチェーン(Visual Studio Build Tools の「C++ によるデスクトップ開発」)
- ルール部分(`src/gui.rs` 以外)は OS に依存しないので、テストだけなら Linux / macOS でも動きます

```
cargo build --release                       # target/release/shogi-lite.exe
cargo test                                  # 通常のテスト
cargo test --release -- --include-ignored   # 時間のかかる合法手生成の検証(perft)も含める
cargo clippy --release --all-targets -- -D warnings
cargo fmt
```

## Pull Request

1. `main` からブランチを切って変更する
2. 上のテストと clippy が通ることを確かめる(CI でも Windows で同じものが走ります)
3. ルールや表記の変更には `tests/rules.rs` にテストを足す
4. PR の説明に、何をなぜ変えたか、画面が変わるならスクリーンショットを添える

### 方針

このアプリは「最軽量」が売りです。次の点を守ってもらえると助かります。

- **依存クレートは増やさない**。どうしても必要なら PR で理由を説明してください
- exe サイズ・起動時間・メモリ使用量を悪化させる変更は、その分の価値を説明してください(CI の Summary に exe サイズと常駐メモリが出ます)
- ルール判定はアプリ側で完結させ、AI の返答を信用しない(読み取れない手・反則手は指し直しを頼む)
- 盤面に関する入出力は SFEN / USI / KIF の標準形式に合わせる

## ライセンス

特に明記しない限り、あなたがこのプロジェクトに意図して提出した貢献は、Apache-2.0 ライセンスの定義に従い、追加の条件なしに MIT OR Apache-2.0 のデュアルライセンスで提供されるものとします。
