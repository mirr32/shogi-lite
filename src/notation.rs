//! 日本語表記(▲7六歩 など)の出力と読み取り、チャット文からの指し手抽出

use crate::position::Position;
use crate::types::*;

/// KIF 形式の指し手表記 (例: ７六歩(77)、同　歩(76)、５五角打、２二角成(88))
pub fn move_to_kif(pos: &Position, m: Move, last_to: Option<Square>) -> String {
    match m {
        Move::Normal { from, to, promote } => {
            let kind = pos.piece_at(from).map(|p| p.kind).unwrap_or(PieceKind::Pawn);
            let dest = if last_to == Some(to) { "同　".to_string() } else { to.to_ja() };
            format!(
                "{}{}{}({}{})",
                dest,
                kind.kif_name(),
                if promote { "成" } else { "" },
                from.file(),
                from.rank()
            )
        }
        Move::Drop { kind, to } => format!("{}{}打", to.to_ja(), kind.kif_name()),
    }
}

/// 会話向けの表記 (例: ▲７六歩(77))
pub fn move_to_ja(pos: &Position, m: Move, last_to: Option<Square>) -> String {
    format!("{}{}", pos.side_to_move().mark(), move_to_kif(pos, m, last_to))
}

fn digit_value(c: char) -> Option<u8> {
    let v = match c {
        '1'..='9' => c as u32 - '0' as u32,
        '１'..='９' => c as u32 - '１' as u32 + 1,
        '一' => 1,
        '二' => 2,
        '三' => 3,
        '四' => 4,
        '五' => 5,
        '六' => 6,
        '七' => 7,
        '八' => 8,
        '九' => 9,
        _ => return None,
    };
    Some(v as u8)
}

/// 先頭から駒名を読む。(駒, 消費した文字数)
fn parse_piece_name(chars: &[char]) -> Option<(PieceKind, usize)> {
    use PieceKind::*;
    let two: String = chars.iter().take(2).collect();
    let two_kind = match two.as_str() {
        "成香" => Some(ProLance),
        "成桂" => Some(ProKnight),
        "成銀" => Some(ProSilver),
        _ => None,
    };
    if let Some(k) = two_kind {
        return Some((k, 2));
    }
    let k = match *chars.first()? {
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
    };
    Some((k, 1))
}

/// 日本語表記を読んで合法手に直す。
/// 「▲7六歩」「△同 歩」「５五角打」「3三銀右上」「2二角成(88)」「7六歩(77)」などを受け付ける。
pub fn parse_ja_move(pos: &Position, text: &str, last_to: Option<Square>) -> Result<Move, String> {
    let chars: Vec<char> = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '　' && !matches!(c, '▲' | '△' | '☗' | '☖' | '▽'))
        .collect();
    let (to, mut i) = if chars.first() == Some(&'同') {
        (last_to.ok_or("「同」ですが直前の手がありません")?, 1)
    } else {
        let f = chars.first().and_then(|&c| digit_value(c)).ok_or("移動先の筋が読めません")?;
        let r = chars.get(1).and_then(|&c| digit_value(c)).ok_or("移動先の段が読めません")?;
        (Square::new(f, r).ok_or("移動先が盤外です")?, 2)
    };
    let (kind, n) = parse_piece_name(&chars[i..]).ok_or("駒の種類が読めません")?;
    i += n;
    let rest: String = chars[i..].iter().collect();

    // 括弧つきの移動元 (77)
    let mut from_hint: Option<Square> = None;
    let mut mods = rest.as_str();
    if let Some(p) = rest.find('(').or_else(|| rest.find('（')) {
        let inner: Vec<char> = rest[p..].chars().skip(1).take_while(|&c| c != ')' && c != '）').collect();
        if inner.len() == 2 {
            if let (Some(f), Some(r)) = (digit_value(inner[0]), digit_value(inner[1])) {
                from_hint = Square::new(f, r);
            }
        }
        mods = &rest[..p];
    }

    let is_drop = mods.contains('打');
    let no_promote = mods.contains("不成") || mods.contains("生");
    let promote = !no_promote && mods.contains('成');
    let us = pos.side_to_move();

    let candidates: Vec<Move> = pos
        .legal_moves()
        .into_iter()
        .filter(|&m| m.to() == to)
        .filter(|&m| match m {
            Move::Normal { from, promote: pr, .. } => {
                !is_drop
                    && pos.piece_at(from).map(|p| p.kind) == Some(kind)
                    && pr == promote
                    && from_hint.is_none_or(|h| h == from)
            }
            Move::Drop { kind: k, .. } => k == kind && from_hint.is_none() && !promote,
        })
        .collect();

    // 盤上の駒で動ける手があれば、「打」と書かれていない限りそちらを優先
    let board_moves: Vec<Move> = candidates.iter().copied().filter(|m| matches!(m, Move::Normal { .. })).collect();
    let mut cands = if !board_moves.is_empty() { board_moves } else { candidates };

    if cands.len() > 1 {
        cands = disambiguate(pos, us, to, cands, mods);
    }
    match cands.len() {
        0 => Err(format!("「{}」に当てはまる合法手がありません", text.trim())),
        1 => Ok(cands[0]),
        _ => Err(format!("「{}」に当てはまる手が複数あります(右・左・上・引・寄・直で区別してください)", text.trim())),
    }
}

fn disambiguate(pos: &Position, us: Color, to: Square, mut cands: Vec<Move>, mods: &str) -> Vec<Move> {
    let from_of = |m: &Move| match m {
        Move::Normal { from, .. } => Some(*from),
        _ => None,
    };
    // 手番側から見た前方向が正になる段差
    let forward = |from: Square| -> i8 {
        let d = from.rank() as i8 - to.rank() as i8;
        if us == Color::Black { d } else { -d }
    };
    if mods.contains('直') {
        cands.retain(|m| from_of(m).is_some_and(|f| f.file() == to.file() && forward(f) > 0));
    }
    if mods.contains('上') || mods.contains('行') || mods.contains('入') {
        cands.retain(|m| from_of(m).is_some_and(|f| forward(f) > 0));
    }
    if mods.contains('引') {
        cands.retain(|m| from_of(m).is_some_and(|f| forward(f) < 0));
    }
    if mods.contains('寄') {
        cands.retain(|m| from_of(m).is_some_and(|f| forward(f) == 0));
    }
    let right = mods.contains('右');
    let left = mods.contains('左');
    if (right || left) && cands.len() > 1 {
        // 先手から見て右は筋の小さい側。後手は逆。
        let key = |m: &Move| -> i16 {
            let f = from_of(m).map_or(0, |s| s.file() as i16);
            if us == Color::Black { f } else { -f }
        };
        let target = if right {
            cands.iter().map(key).min()
        } else {
            cands.iter().map(key).max()
        };
        cands.retain(|m| Some(key(m)) == target);
    }
    let _ = pos;
    cands
}

/// 1つの文字列を USI か日本語表記として読み、合法手に直す
pub fn parse_any_move(pos: &Position, text: &str, last_to: Option<Square>) -> Result<Move, String> {
    let t = text.trim().trim_matches(|c| matches!(c, '`' | '*' | '「' | '」' | '。' | '.'));
    if let Some(m) = Move::from_usi(t) {
        return pos.check_move(m).map(|_| m).map_err(|e| format!("{}: {}", m.to_usi(), e));
    }
    parse_ja_move(pos, t, last_to)
}

/// Claude の返答から指し手を探す。
/// 「指し手: 7g7f」の行を最優先し、なければ最後に出てくる USI 形式の語を使う。
pub fn extract_move(pos: &Position, reply: &str, last_to: Option<Square>) -> Result<Move, String> {
    for line in reply.lines().rev() {
        let l = line.trim().trim_start_matches(['#', '*', '-', '>', ' ']);
        for key in ["指し手", "着手", "move", "Move", "MOVE"] {
            if let Some(rest) = l.strip_prefix(key) {
                let rest = rest.trim_start_matches(['*', ' ']);
                if let Some(v) = rest.strip_prefix([':', '：']) {
                    let v = v.trim().trim_matches('*').trim();
                    // 「7g7f (▲7六歩)」のように併記されていたら、まず先頭の語を試す
                    let first = v.split_whitespace().next().unwrap_or(v);
                    return parse_any_move(pos, first, last_to).or_else(|_| parse_any_move(pos, v, last_to));
                }
            }
        }
    }
    let usi_words: Vec<Move> = reply
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '*' || c == '+'))
        .filter_map(Move::from_usi)
        .collect();
    if let Some(&m) = usi_words.last() {
        return pos.check_move(m).map(|_| m).map_err(|e| format!("{}: {}", m.to_usi(), e));
    }
    // 1 行だけ貼られた場合は日本語表記として読む
    let trimmed = reply.trim();
    if !trimmed.contains('\n') && !trimmed.is_empty() {
        return parse_ja_move(pos, trimmed, last_to);
    }
    Err("指し手が見つかりません。「指し手: 7g7f」の形の行を含めてください".into())
}

/// 「指し手: …」の行があるか
pub fn has_move_line(text: &str) -> bool {
    text.lines().any(|line| {
        let l = line.trim().trim_start_matches(['#', '*', '-', '>', ' ']);
        ["指し手", "着手", "move", "Move", "MOVE"].iter().any(|k| {
            l.strip_prefix(k)
                .map(|r| r.trim_start_matches(['*', ' ']).starts_with([':', '：']))
                .unwrap_or(false)
        })
    })
}
