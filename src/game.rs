//! 対局の管理: 手順、戻す/進む、終局判定

use crate::notation::{extract_move, move_to_ja, move_to_kif};
use crate::position::{IllegalReason, Position};
use crate::types::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameResult {
    /// 詰み(または指す手がない)。勝った側
    Checkmate { winner: Color },
    /// 投了。勝った側
    Resign { winner: Color },
    /// 千日手(引き分け)
    Repetition,
    /// 連続王手の千日手。勝った側(王手をかけ続けた側が負け)
    PerpetualCheck { winner: Color },
}

impl GameResult {
    pub fn describe(self) -> String {
        match self {
            GameResult::Checkmate { winner } => format!("詰み。{}の勝ち", winner.name_ja()),
            GameResult::Resign { winner } => format!("投了。{}の勝ち", winner.name_ja()),
            GameResult::Repetition => "千日手。引き分け".into(),
            GameResult::PerpetualCheck { winner } => {
                format!("連続王手の千日手。{}の勝ち", winner.name_ja())
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Game {
    /// positions[i] は i 手指した後の局面
    positions: Vec<Position>,
    moves: Vec<Move>,
    /// comments[i] は positions[i] に付いたコメント(i 手目の指し手への感想など)
    comments: Vec<String>,
    /// 今表示している手数(0..=moves.len())
    cursor: usize,
    resigned: Option<Color>,
}

impl Default for Game {
    fn default() -> Self {
        Game::new(Position::startpos())
    }
}

impl Game {
    pub fn new(start: Position) -> Game {
        Game { positions: vec![start], moves: Vec::new(), comments: vec![String::new()], cursor: 0, resigned: None }
    }

    pub fn position(&self) -> &Position {
        &self.positions[self.cursor]
    }
    pub fn start_position(&self) -> &Position {
        &self.positions[0]
    }
    pub fn cursor(&self) -> usize {
        self.cursor
    }
    pub fn len(&self) -> usize {
        self.moves.len()
    }
    pub fn is_empty(&self) -> bool {
        self.moves.is_empty()
    }
    /// 今の局面までの指し手
    pub fn moves(&self) -> &[Move] {
        &self.moves[..self.cursor]
    }
    pub fn all_moves(&self) -> &[Move] {
        &self.moves
    }
    pub fn last_move(&self) -> Option<Move> {
        self.cursor.checked_sub(1).map(|i| self.moves[i])
    }
    pub fn last_to(&self) -> Option<Square> {
        self.last_move().map(|m| m.to())
    }

    /// 指す。戻した状態から指すと、その先の手順は消える。
    pub fn play(&mut self, m: Move) -> Result<(), IllegalReason> {
        let next = self.position().play(m)?;
        self.moves.truncate(self.cursor);
        self.positions.truncate(self.cursor + 1);
        self.comments.truncate(self.cursor + 1);
        self.moves.push(m);
        self.positions.push(next);
        self.comments.push(String::new());
        self.cursor += 1;
        self.resigned = None;
        Ok(())
    }

    /// Claude の返答などから指し手を取り出して指す。
    /// 返答のうち指し手の行以外は、指した後の局面のコメントとして残す。
    pub fn play_text(&mut self, text: &str) -> Result<Move, String> {
        let m = extract_move(self.position(), text, self.last_to())?;
        self.play(m).map_err(|e| e.to_string())?;
        self.set_comment(&strip_move_line(text));
        Ok(m)
    }

    /// 今の局面のコメント
    pub fn comment(&self) -> &str {
        &self.comments[self.cursor]
    }
    pub fn comment_at(&self, i: usize) -> &str {
        self.comments.get(i).map_or("", |s| s.as_str())
    }
    pub fn set_comment(&mut self, text: &str) {
        self.comments[self.cursor] = text.trim().to_string();
    }
    /// 今の局面のコメントに追記する(相談の返答など)
    pub fn append_comment(&mut self, text: &str) {
        let c = &mut self.comments[self.cursor];
        if !c.is_empty() {
            c.push_str("\n\n");
        }
        c.push_str(text.trim());
    }

    pub fn undo(&mut self) -> bool {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.resigned = None;
            true
        } else {
            false
        }
    }
    pub fn redo(&mut self) -> bool {
        if self.cursor < self.moves.len() {
            self.cursor += 1;
            true
        } else {
            false
        }
    }
    pub fn goto(&mut self, n: usize) {
        self.cursor = n.min(self.moves.len());
    }

    /// 手番側が投了する
    pub fn resign(&mut self) {
        self.moves.truncate(self.cursor);
        self.positions.truncate(self.cursor + 1);
        self.comments.truncate(self.cursor + 1);
        self.resigned = Some(self.position().side_to_move());
    }

    pub fn result(&self) -> Option<GameResult> {
        if let Some(loser) = self.resigned {
            return Some(GameResult::Resign { winner: loser.flip() });
        }
        let pos = self.position();
        if pos.has_no_legal_moves() {
            return Some(GameResult::Checkmate { winner: pos.side_to_move().flip() });
        }
        self.repetition_result()
    }

    fn repetition_result(&self) -> Option<GameResult> {
        let hist = &self.positions[..=self.cursor];
        let key = hist.last()?.sfen_without_ply();
        let same: Vec<usize> =
            hist.iter().enumerate().filter(|(_, p)| p.sfen_without_ply() == key).map(|(i, _)| i).collect();
        if same.len() < 4 {
            return None;
        }
        // 最初に同一局面が現れてから今までに、片方が全部王手をかけていたか
        let first = same[0];
        for checker in [Color::Black, Color::White] {
            let all_checks = hist[first + 1..]
                .iter()
                .filter(|p| p.side_to_move() == checker.flip())
                .all(|p| p.in_check());
            let any = hist[first + 1..].iter().any(|p| p.side_to_move() == checker.flip());
            if any && all_checks {
                return Some(GameResult::PerpetualCheck { winner: checker.flip() });
            }
        }
        Some(GameResult::Repetition)
    }

    /// 指し手を日本語で並べる(例: ▲７六歩(77) △３四歩(33))
    pub fn move_list_ja(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (i, &m) in self.moves.iter().enumerate() {
            let last_to = if i == 0 { None } else { Some(self.moves[i - 1].to()) };
            out.push(move_to_ja(&self.positions[i], m, last_to));
        }
        out
    }

    /// KIF 表記の指し手(手番記号なし)
    pub fn move_kif(&self, i: usize) -> String {
        let last_to = if i == 0 { None } else { Some(self.moves[i - 1].to()) };
        move_to_kif(&self.positions[i], self.moves[i], last_to)
    }

    /// USI の position コマンド形式
    pub fn to_usi_position(&self) -> String {
        let start = self.start_position();
        let mut s = if start.to_sfen() == crate::position::STARTPOS_SFEN {
            "position startpos".to_string()
        } else {
            format!("position sfen {}", start.to_sfen())
        };
        if self.cursor > 0 {
            s.push_str(" moves");
            for m in self.moves() {
                s.push(' ');
                s.push_str(&m.to_usi());
            }
        }
        s
    }
}

/// 返答から「指し手: …」の行を取り除いた本文
pub fn strip_move_line(text: &str) -> String {
    let keep: Vec<&str> = text
        .lines()
        .filter(|l| {
            let t = l.trim().trim_start_matches(['#', '*', '-', '>', ' ']);
            !["指し手", "着手"].iter().any(|k| {
                t.strip_prefix(k)
                    .map(|r| r.trim_start_matches(['*', ' ']).starts_with([':', '：']))
                    .unwrap_or(false)
            })
        })
        .collect();
    keep.join("\n").trim().to_string()
}
