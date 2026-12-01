//! KIF 形式の棋譜の書き出しと読み込み(UTF-8。拡張子 .kifu が慣例)

use crate::game::{Game, GameResult};
use crate::notation::parse_ja_move;
use crate::position::{Position, STARTPOS_SFEN};
use crate::types::*;

/// 棋譜の付帯情報
#[derive(Clone, Debug, Default)]
pub struct KifHeader {
    pub start_time: Option<String>,
    pub black_name: Option<String>,
    pub white_name: Option<String>,
}

/// KIF 形式で書き出す
pub fn write_kif(game: &Game, header: &KifHeader) -> String {
    let mut s = String::new();
    s.push_str("# KIF形式棋譜ファイル (shogi-lite)\n");
    if let Some(t) = &header.start_time {
        s.push_str(&format!("開始日時：{t}\n"));
    }
    let start = game.start_position();
    if start.to_sfen() == STARTPOS_SFEN {
        s.push_str("手合割：平手\n");
    } else {
        // 平手以外は局面図で開始局面を書く
        s.push_str(&start.to_bod());
    }
    s.push_str(&format!("先手：{}\n", header.black_name.as_deref().unwrap_or("")));
    s.push_str(&format!("後手：{}\n", header.white_name.as_deref().unwrap_or("")));
    s.push_str("手数----指手---------消費時間--\n");
    let n = game.cursor();
    push_comment(&mut s, game.comment_at(0));
    for i in 0..n {
        s.push_str(&format!("{:>4} {}\n", i + 1, game.move_kif(i)));
        push_comment(&mut s, game.comment_at(i + 1));
    }
    match game.result() {
        Some(GameResult::Resign { winner }) => {
            s.push_str(&format!("{:>4} 投了\n", n + 1));
            s.push_str(&format!("まで{}手で{}の勝ち\n", n, winner.name_ja()));
        }
        Some(GameResult::Checkmate { winner }) => {
            s.push_str(&format!("{:>4} 詰み\n", n + 1));
            s.push_str(&format!("まで{}手で{}の勝ち\n", n, winner.name_ja()));
        }
        Some(GameResult::Repetition) => {
            s.push_str(&format!("{:>4} 千日手\n", n + 1));
            s.push_str(&format!("まで{}手で千日手\n", n));
        }
        Some(GameResult::PerpetualCheck { winner }) => {
            s.push_str(&format!("{:>4} 反則負け\n", n + 1));
            s.push_str(&format!("まで{}手で{}の反則勝ち\n", n, winner.name_ja()));
        }
        None => {}
    }
    s
}

/// コメントを KIF の「*」行として書く
fn push_comment(s: &mut String, comment: &str) {
    for line in comment.lines() {
        s.push('*');
        s.push_str(line);
        s.push('\n');
    }
}

/// KIF を読み込む。平手と局面図(BOD)つきの棋譜に対応。
pub fn read_kif(text: &str) -> Result<Game, String> {
    let text = text.trim_start_matches('\u{feff}');
    let start = read_bod(text).unwrap_or_else(Position::startpos);
    let mut game = Game::new(start);
    let mut in_moves = false;
    for (lineno, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.starts_with("手数----") {
            in_moves = true;
            continue;
        }
        if let Some(c) = raw.trim_start().strip_prefix('*') {
            if in_moves {
                let mut cur = game.comment().to_string();
                if !cur.is_empty() {
                    cur.push('\n');
                }
                cur.push_str(c);
                game.set_comment(&cur);
            }
            continue;
        }
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if line.starts_with("変化：") {
            break; // 変化手順は読まない
        }
        let mut it = line.splitn(2, |c: char| c.is_whitespace());
        let num = it.next().unwrap_or("");
        if !num.chars().all(|c| c.is_ascii_digit()) || num.is_empty() {
            if in_moves && line.starts_with("まで") {
                break;
            }
            continue;
        }
        in_moves = true;
        let body = it.next().unwrap_or("").trim();
        // 消費時間の欄 "( 0:00/00:00:00)" を落とす
        let mv_text = strip_time(body);
        if mv_text.starts_with("投了") {
            game.resign();
            break;
        }
        if ["中断", "千日手", "詰み", "持将棋", "切れ負け", "反則", "入玉"].iter().any(|k| mv_text.starts_with(k)) {
            break;
        }
        let m = parse_ja_move(game.position(), mv_text, game.last_to())
            .map_err(|e| format!("{} 行目: {}", lineno + 1, e))?;
        game.play(m).map_err(|e| format!("{} 行目: {}", lineno + 1, e))?;
    }
    Ok(game)
}

fn strip_time(body: &str) -> &str {
    // 指し手の後ろにある空白以降(消費時間など)を落とす。
    // 「同　歩(76)」の全角空白は残す。
    let b = body.trim_end();
    match b.find([' ', '\t']) {
        Some(p) => &b[..p],
        None => b,
    }
}

/// KIF 内の局面図を読む(なければ None)
fn read_bod(text: &str) -> Option<Position> {
    let lines: Vec<&str> = text.lines().collect();
    let top = lines.iter().position(|l| l.trim_start().starts_with("+---"))?;
    let mut pos = Position::empty();
    for rank in 1..=9u8 {
        let line = lines.get(top + rank as usize)?;
        let inner: Vec<char> = line.trim_start().trim_start_matches('|').chars().collect();
        // 1 升 = 2 文字 (' ' か 'v' + 駒)
        for f in 0..9 {
            let mark = *inner.get(f * 2)?;
            let ch = *inner.get(f * 2 + 1)?;
            if ch == '・' {
                continue;
            }
            let (kind, _) = crate_piece(ch)?;
            let color = if mark == 'v' { Color::White } else { Color::Black };
            pos.set_piece(Square::new(9 - f as u8, rank)?, Some(Piece::new(color, kind)));
        }
    }
    for l in &lines {
        let l = l.trim();
        for (prefix, color) in [("先手の持駒：", Color::Black), ("後手の持駒：", Color::White)] {
            if let Some(rest) = l.strip_prefix(prefix) {
                for item in rest.split(['　', ' ']).filter(|s| !s.is_empty() && *s != "なし") {
                    let mut cs = item.chars();
                    let (kind, _) = crate_piece(cs.next()?)?;
                    let num: String = cs.collect();
                    let n = if num.is_empty() { 1 } else { kanji_to_number(&num)? };
                    pos.set_hand_count(color, kind, n);
                }
            }
        }
    }
    let side = if lines.iter().any(|l| l.trim() == "後手番") { Color::White } else { Color::Black };
    pos.set_side_to_move(side);
    Some(pos)
}

fn crate_piece(c: char) -> Option<(PieceKind, usize)> {
    use PieceKind::*;
    Some((
        match c {
            '歩' => Pawn,
            '香' => Lance,
            '桂' => Knight,
            '銀' => Silver,
            '金' => Gold,
            '角' => Bishop,
            '飛' => Rook,
            '玉' | '王' => King,
            'と' => ProPawn,
            '杏' => ProLance,
            '圭' => ProKnight,
            '全' => ProSilver,
            '馬' => Horse,
            '龍' | '竜' => Dragon,
            _ => return None,
        },
        1,
    ))
}

fn kanji_to_number(s: &str) -> Option<u8> {
    let d = |c: char| KANJI_DIGITS.iter().position(|k| k.starts_with(c)).map(|v| v as u8);
    let cs: Vec<char> = s.chars().collect();
    match cs.as_slice() {
        [a] if *a == '十' => Some(10),
        [a] => d(*a),
        ['十', b] => Some(10 + d(*b)?),
        [a, '十'] => Some(d(*a)? * 10),
        [a, '十', b] => Some(d(*a)? * 10 + d(*b)?),
        _ => None,
    }
}
