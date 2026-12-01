//! 局面と合法手生成、SFEN の読み書き

use crate::types::*;
use std::fmt;

/// 平手の初期局面
pub const STARTPOS_SFEN: &str = "lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1";

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Position {
    board: [Option<Piece>; 81],
    hands: [[u8; 7]; 2],
    side: Color,
    /// SFEN の手数欄(次に指す手が何手目か)
    ply: u32,
}

/// 指し手が反則のときの理由
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IllegalReason {
    NoPiece,
    NotYourPiece,
    CannotReach,
    OwnPieceOnTarget,
    CannotPromote,
    MustPromote,
    NotInHand,
    SquareOccupied,
    Nifu,
    DeadPiece,
    LeavesKingInCheck,
    Uchifuzume,
}

impl fmt::Display for IllegalReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use IllegalReason::*;
        let s = match self {
            NoPiece => "移動元に駒がありません",
            NotYourPiece => "手番側の駒ではありません",
            CannotReach => "その駒はそこへ動けません",
            OwnPieceOnTarget => "移動先に自分の駒があります",
            CannotPromote => "その駒はここでは成れません",
            MustPromote => "成らないと行き所のない駒になります",
            NotInHand => "その駒を持っていません",
            SquareOccupied => "打つ升に駒があります",
            Nifu => "二歩です",
            DeadPiece => "行き所のない駒は打てません",
            LeavesKingInCheck => "王手を放置しているか、自玉を取られる手です",
            Uchifuzume => "打ち歩詰めです",
        };
        f.write_str(s)
    }
}

const KING_STEPS: [(i8, i8); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];
const GOLD_STEPS: [(i8, i8); 6] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (0, 1)];
const SILVER_STEPS: [(i8, i8); 5] = [(-1, -1), (0, -1), (1, -1), (-1, 1), (1, 1)];
const KNIGHT_STEPS: [(i8, i8); 2] = [(-1, -2), (1, -2)];
const PAWN_STEPS: [(i8, i8); 1] = [(0, -1)];
const DIAG: [(i8, i8); 4] = [(-1, -1), (1, -1), (-1, 1), (1, 1)];
const ORTHO: [(i8, i8); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];
const LANCE_DIR: [(i8, i8); 1] = [(0, -1)];

/// 駒の動き(先手から見た向き)。(1歩ずつの移動, 走る方向)
type Dirs = &'static [(i8, i8)];

fn movement(kind: PieceKind) -> (Dirs, Dirs) {
    use PieceKind::*;
    match kind {
        Pawn => (&PAWN_STEPS, &[]),
        Lance => (&[], &LANCE_DIR),
        Knight => (&KNIGHT_STEPS, &[]),
        Silver => (&SILVER_STEPS, &[]),
        Gold | ProPawn | ProLance | ProKnight | ProSilver => (&GOLD_STEPS, &[]),
        King => (&KING_STEPS, &[]),
        Bishop => (&[], &DIAG),
        Rook => (&[], &ORTHO),
        Horse => (&ORTHO, &DIAG),
        Dragon => (&DIAG, &ORTHO),
    }
}

fn orient(color: Color, (df, dr): (i8, i8)) -> (i8, i8) {
    match color {
        Color::Black => (df, dr),
        Color::White => (-df, -dr),
    }
}

/// 先手から見た段(後手なら反転)。1 が敵陣の一番奥。
fn relative_rank(color: Color, sq: Square) -> u8 {
    match color {
        Color::Black => sq.rank(),
        Color::White => 10 - sq.rank(),
    }
}

fn in_promotion_zone(color: Color, sq: Square) -> bool {
    relative_rank(color, sq) <= 3
}

/// その段に置くと行き所がなくなるか
fn is_dead_square(color: Color, kind: PieceKind, sq: Square) -> bool {
    let r = relative_rank(color, sq);
    match kind {
        PieceKind::Pawn | PieceKind::Lance => r == 1,
        PieceKind::Knight => r <= 2,
        _ => false,
    }
}

impl Default for Position {
    fn default() -> Self {
        Position::startpos()
    }
}

impl Position {
    pub fn startpos() -> Position {
        Position::from_sfen(STARTPOS_SFEN).expect("valid startpos")
    }

    pub fn empty() -> Position {
        Position { board: [None; 81], hands: [[0; 7]; 2], side: Color::Black, ply: 1 }
    }

    pub fn piece_at(&self, sq: Square) -> Option<Piece> {
        self.board[sq.index()]
    }
    pub fn set_piece(&mut self, sq: Square, p: Option<Piece>) {
        self.board[sq.index()] = p;
    }
    pub fn side_to_move(&self) -> Color {
        self.side
    }
    pub fn set_side_to_move(&mut self, c: Color) {
        self.side = c;
    }
    pub fn ply(&self) -> u32 {
        self.ply
    }
    pub fn hand_count(&self, color: Color, kind: PieceKind) -> u8 {
        kind.hand_index().map_or(0, |i| self.hands[color.index()][i])
    }
    pub fn set_hand_count(&mut self, color: Color, kind: PieceKind, n: u8) {
        if let Some(i) = kind.hand_index() {
            self.hands[color.index()][i] = n;
        }
    }

    pub fn king_square(&self, color: Color) -> Option<Square> {
        Square::all().find(|&s| self.piece_at(s) == Some(Piece::new(color, PieceKind::King)))
    }

    /// `from` の駒が `to` に利いているか(間の駒も考慮)
    fn attacks(&self, from: Square, piece: Piece, to: Square) -> bool {
        let (steps, slides) = movement(piece.kind);
        for &d in steps {
            let (df, dr) = orient(piece.color, d);
            if from.offset(df, dr) == Some(to) {
                return true;
            }
        }
        for &d in slides {
            let (df, dr) = orient(piece.color, d);
            let mut cur = from;
            while let Some(next) = cur.offset(df, dr) {
                if next == to {
                    return true;
                }
                if self.piece_at(next).is_some() {
                    break;
                }
                cur = next;
            }
        }
        false
    }

    /// `sq` に `by` 側の駒が利いているか
    pub fn is_attacked(&self, sq: Square, by: Color) -> bool {
        Square::all().any(|from| match self.piece_at(from) {
            Some(p) if p.color == by => self.attacks(from, p, sq),
            _ => false,
        })
    }

    /// 手番側が王手されているか
    pub fn in_check(&self) -> bool {
        match self.king_square(self.side) {
            Some(k) => self.is_attacked(k, self.side.flip()),
            None => false,
        }
    }

    /// 王の安全を見ない指し手を生成
    fn pseudo_moves(&self, out: &mut Vec<Move>) {
        let us = self.side;
        for from in Square::all() {
            let Some(p) = self.piece_at(from) else { continue };
            if p.color != us {
                continue;
            }
            let (steps, slides) = movement(p.kind);
            let push_to = |to: Square, out: &mut Vec<Move>| {
                let can_promote = p.kind.promote().is_some()
                    && (in_promotion_zone(us, from) || in_promotion_zone(us, to));
                if can_promote {
                    out.push(Move::Normal { from, to, promote: true });
                }
                if !is_dead_square(us, p.kind, to) {
                    out.push(Move::Normal { from, to, promote: false });
                }
            };
            for &d in steps {
                let (df, dr) = orient(us, d);
                if let Some(to) = from.offset(df, dr) {
                    if self.piece_at(to).is_none_or(|q| q.color != us) {
                        push_to(to, out);
                    }
                }
            }
            for &d in slides {
                let (df, dr) = orient(us, d);
                let mut cur = from;
                while let Some(to) = cur.offset(df, dr) {
                    match self.piece_at(to) {
                        None => push_to(to, out),
                        Some(q) => {
                            if q.color != us {
                                push_to(to, out);
                            }
                            break;
                        }
                    }
                    cur = to;
                }
            }
        }
        for &kind in &HAND_KINDS {
            if self.hand_count(us, kind) == 0 {
                continue;
            }
            for to in Square::all() {
                if self.piece_at(to).is_some() || is_dead_square(us, kind, to) {
                    continue;
                }
                if kind == PieceKind::Pawn && self.has_pawn_on_file(us, to.file()) {
                    continue;
                }
                out.push(Move::Drop { kind, to });
            }
        }
    }

    fn has_pawn_on_file(&self, color: Color, file: u8) -> bool {
        (1..=9).any(|r| {
            self.piece_at(Square::new(file, r).unwrap()) == Some(Piece::new(color, PieceKind::Pawn))
        })
    }

    /// 合法手の一覧
    pub fn legal_moves(&self) -> Vec<Move> {
        let mut v = Vec::with_capacity(128);
        self.pseudo_moves(&mut v);
        v.retain(|&m| self.is_legal_after_pseudo(m));
        v
    }

    fn has_any_legal_move(&self) -> bool {
        let mut v = Vec::with_capacity(128);
        self.pseudo_moves(&mut v);
        v.into_iter().any(|m| self.is_legal_after_pseudo(m))
    }

    /// 擬似合法手について、自玉の安全と打ち歩詰めを確認する
    fn is_legal_after_pseudo(&self, m: Move) -> bool {
        let us = self.side;
        let next = self.after_unchecked(m);
        if let Some(k) = next.king_square(us) {
            if next.is_attacked(k, us.flip()) {
                return false;
            }
        }
        if let Move::Drop { kind: PieceKind::Pawn, to } = m {
            // 打ち歩詰め: 歩を打って王手になり、相手に合法手がない
            if let Some(k) = next.king_square(us.flip()) {
                let (df, dr) = orient(us, (0, -1));
                if to.offset(df, dr) == Some(k) && !next.has_any_legal_move() {
                    return false;
                }
            }
        }
        true
    }

    /// 合法かを判定し、反則なら理由を返す
    pub fn check_move(&self, m: Move) -> Result<(), IllegalReason> {
        use IllegalReason::*;
        let us = self.side;
        match m {
            Move::Normal { from, to, promote } => {
                let p = self.piece_at(from).ok_or(NoPiece)?;
                if p.color != us {
                    return Err(NotYourPiece);
                }
                if !self.attacks(from, p, to) {
                    return Err(CannotReach);
                }
                if self.piece_at(to).is_some_and(|q| q.color == us) {
                    return Err(OwnPieceOnTarget);
                }
                if promote
                    && (p.kind.promote().is_none()
                        || !(in_promotion_zone(us, from) || in_promotion_zone(us, to)))
                {
                    return Err(CannotPromote);
                }
                if !promote && is_dead_square(us, p.kind, to) {
                    return Err(MustPromote);
                }
            }
            Move::Drop { kind, to } => {
                if kind.hand_index().is_none() || self.hand_count(us, kind) == 0 {
                    return Err(NotInHand);
                }
                if self.piece_at(to).is_some() {
                    return Err(SquareOccupied);
                }
                if is_dead_square(us, kind, to) {
                    return Err(DeadPiece);
                }
                if kind == PieceKind::Pawn && self.has_pawn_on_file(us, to.file()) {
                    return Err(Nifu);
                }
            }
        }
        let next = self.after_unchecked(m);
        if let Some(k) = next.king_square(us) {
            if next.is_attacked(k, us.flip()) {
                return Err(LeavesKingInCheck);
            }
        }
        if !self.is_legal_after_pseudo(m) {
            return Err(Uchifuzume);
        }
        Ok(())
    }

    pub fn is_legal(&self, m: Move) -> bool {
        self.check_move(m).is_ok()
    }

    /// 合法性を確認せずに指した後の局面
    fn after_unchecked(&self, m: Move) -> Position {
        let mut p = self.clone();
        p.apply_unchecked(m);
        p
    }

    fn apply_unchecked(&mut self, m: Move) {
        let us = self.side;
        match m {
            Move::Normal { from, to, promote } => {
                let mut piece = self.board[from.index()].take().expect("piece on from");
                if let Some(captured) = self.board[to.index()] {
                    let k = captured.kind.unpromote();
                    if let Some(i) = k.hand_index() {
                        self.hands[us.index()][i] += 1;
                    }
                }
                if promote {
                    piece.kind = piece.kind.promote().unwrap_or(piece.kind);
                }
                self.board[to.index()] = Some(piece);
            }
            Move::Drop { kind, to } => {
                let i = kind.hand_index().expect("droppable");
                self.hands[us.index()][i] -= 1;
                self.board[to.index()] = Some(Piece::new(us, kind));
            }
        }
        self.side = us.flip();
        self.ply += 1;
    }

    /// 合法なら指して新しい局面を返す
    pub fn play(&self, m: Move) -> Result<Position, IllegalReason> {
        self.check_move(m)?;
        Ok(self.after_unchecked(m))
    }

    /// 手番側に合法手がない(詰み)
    pub fn is_checkmate(&self) -> bool {
        self.in_check() && !self.has_any_legal_move()
    }

    /// 手番側に合法手がない(詰みを含む。将棋では指せる手がなければ負け)
    pub fn has_no_legal_moves(&self) -> bool {
        !self.has_any_legal_move()
    }

    // ---------- SFEN ----------

    pub fn from_sfen(s: &str) -> Result<Position, String> {
        let s = s.trim();
        let s = s.strip_prefix("sfen ").unwrap_or(s);
        let mut parts = s.split_whitespace();
        let board_s = parts.next().ok_or("SFEN が空です")?;
        let side_s = parts.next().ok_or("手番がありません")?;
        let hand_s = parts.next().unwrap_or("-");
        let ply_s = parts.next().unwrap_or("1");

        let mut pos = Position::empty();
        let ranks: Vec<&str> = board_s.split('/').collect();
        if ranks.len() != 9 {
            return Err("盤面の段数が 9 ではありません".into());
        }
        for (ri, rank_s) in ranks.iter().enumerate() {
            let rank = ri as u8 + 1;
            let mut file: i8 = 9;
            let mut promoted = false;
            for c in rank_s.chars() {
                if let Some(d) = c.to_digit(10) {
                    file -= d as i8;
                    continue;
                }
                if c == '+' {
                    promoted = true;
                    continue;
                }
                let mut kind = PieceKind::from_usi_char(c).ok_or_else(|| format!("不明な駒: {c}"))?;
                if promoted {
                    kind = kind.promote().ok_or_else(|| format!("成れない駒: +{c}"))?;
                    promoted = false;
                }
                let color = if c.is_ascii_uppercase() { Color::Black } else { Color::White };
                let sq = Square::new(file as u8, rank).ok_or("段の駒が多すぎます")?;
                pos.set_piece(sq, Some(Piece::new(color, kind)));
                file -= 1;
            }
            if file != 0 {
                return Err(format!("{rank} 段目の升の数が 9 ではありません"));
            }
        }
        pos.side = match side_s {
            "b" => Color::Black,
            "w" => Color::White,
            _ => return Err("手番は b か w です".into()),
        };
        if hand_s != "-" {
            let mut n: u32 = 0;
            for c in hand_s.chars() {
                if let Some(d) = c.to_digit(10) {
                    n = n * 10 + d;
                    continue;
                }
                let kind = PieceKind::from_usi_char(c).ok_or_else(|| format!("不明な持ち駒: {c}"))?;
                let i = kind.hand_index().ok_or("玉は持ち駒にできません")?;
                let color = if c.is_ascii_uppercase() { Color::Black } else { Color::White };
                pos.hands[color.index()][i] += n.max(1) as u8;
                n = 0;
            }
        }
        pos.ply = ply_s.parse().map_err(|_| "手数が数字ではありません")?;
        Ok(pos)
    }

    pub fn to_sfen(&self) -> String {
        format!("{} {}", self.sfen_without_ply(), self.ply)
    }

    /// 手数を除いた SFEN(同一局面の判定に使う)
    pub fn sfen_without_ply(&self) -> String {
        let mut s = String::new();
        for rank in 1..=9 {
            let mut empty = 0;
            for file in (1..=9).rev() {
                match self.piece_at(Square::new(file, rank).unwrap()) {
                    None => empty += 1,
                    Some(p) => {
                        if empty > 0 {
                            s.push_str(&empty.to_string());
                            empty = 0;
                        }
                        if p.kind.is_promoted() {
                            s.push('+');
                        }
                        let c = p.kind.usi_char();
                        s.push(if p.color == Color::Black { c } else { c.to_ascii_lowercase() });
                    }
                }
            }
            if empty > 0 {
                s.push_str(&empty.to_string());
            }
            if rank != 9 {
                s.push('/');
            }
        }
        s.push(' ');
        s.push(if self.side == Color::Black { 'b' } else { 'w' });
        s.push(' ');
        let mut hand = String::new();
        for color in [Color::Black, Color::White] {
            // 慣例の順: 飛 角 金 銀 桂 香 歩
            for &kind in HAND_KINDS.iter().rev() {
                let n = self.hand_count(color, kind);
                if n == 0 {
                    continue;
                }
                if n > 1 {
                    hand.push_str(&n.to_string());
                }
                let c = kind.usi_char();
                hand.push(if color == Color::Black { c } else { c.to_ascii_lowercase() });
            }
        }
        if hand.is_empty() {
            hand.push('-');
        }
        s.push_str(&hand);
        s
    }

    // ---------- 盤面図 (BOD) ----------

    /// 持ち駒の日本語表記 (例: 飛 角二 歩三)。なければ「なし」
    pub fn hand_ja(&self, color: Color) -> String {
        let mut parts = Vec::new();
        for &kind in HAND_KINDS.iter().rev() {
            let n = self.hand_count(color, kind);
            if n == 0 {
                continue;
            }
            if n == 1 {
                parts.push(kind.kanji1().to_string());
            } else {
                parts.push(format!("{}{}", kind.kanji1(), kanji_number(n as u32)));
            }
        }
        if parts.is_empty() {
            "なし".into()
        } else {
            parts.join("　")
        }
    }

    /// KIF 形式の局面図 (BOD)
    pub fn to_bod(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!("後手の持駒：{}\n", self.hand_ja(Color::White)));
        s.push_str("  ９ ８ ７ ６ ５ ４ ３ ２ １\n");
        s.push_str("+---------------------------+\n");
        for rank in 1..=9u8 {
            s.push('|');
            for file in (1..=9).rev() {
                match self.piece_at(Square::new(file, rank).unwrap()) {
                    None => s.push_str(" ・"),
                    Some(p) => {
                        s.push(if p.color == Color::Black { ' ' } else { 'v' });
                        s.push_str(p.kind.kanji1());
                    }
                }
            }
            s.push('|');
            s.push_str(KANJI_DIGITS[rank as usize]);
            s.push('\n');
        }
        s.push_str("+---------------------------+\n");
        s.push_str(&format!("先手の持駒：{}\n", self.hand_ja(Color::Black)));
        s.push_str(&format!("手数＝{}\n", self.ply.saturating_sub(1)));
        s.push_str(if self.side == Color::Black { "先手番\n" } else { "後手番\n" });
        s
    }
}

/// 1..=99 程度の数を漢数字にする
pub fn kanji_number(n: u32) -> String {
    let d = |x: u32| KANJI_DIGITS[x as usize];
    match n {
        0..=9 => d(n).to_string(),
        10 => "十".into(),
        11..=19 => format!("十{}", d(n - 10)),
        _ => {
            let (t, o) = (n / 10, n % 10);
            if o == 0 {
                format!("{}十", d(t))
            } else {
                format!("{}十{}", d(t), d(o))
            }
        }
    }
}

impl fmt::Debug for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Position({})", self.to_sfen())
    }
}
