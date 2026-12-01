//! 基本型: 手番・駒・升目・指し手

/// 手番。先手 = Black、後手 = White。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    Black,
    White,
}

impl Color {
    pub fn flip(self) -> Color {
        match self {
            Color::Black => Color::White,
            Color::White => Color::Black,
        }
    }
    pub fn index(self) -> usize {
        self as usize
    }
    /// 先手なら ▲、後手なら △
    pub fn mark(self) -> &'static str {
        match self {
            Color::Black => "▲",
            Color::White => "△",
        }
    }
    pub fn name_ja(self) -> &'static str {
        match self {
            Color::Black => "先手",
            Color::White => "後手",
        }
    }
}

/// 駒の種類(成駒を含む)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PieceKind {
    Pawn,
    Lance,
    Knight,
    Silver,
    Gold,
    Bishop,
    Rook,
    King,
    ProPawn,
    ProLance,
    ProKnight,
    ProSilver,
    Horse,
    Dragon,
}

/// 持ち駒になれる駒の並び(配列の添字に使う)
pub const HAND_KINDS: [PieceKind; 7] = [
    PieceKind::Pawn,
    PieceKind::Lance,
    PieceKind::Knight,
    PieceKind::Silver,
    PieceKind::Gold,
    PieceKind::Bishop,
    PieceKind::Rook,
];

impl PieceKind {
    pub fn promote(self) -> Option<PieceKind> {
        use PieceKind::*;
        Some(match self {
            Pawn => ProPawn,
            Lance => ProLance,
            Knight => ProKnight,
            Silver => ProSilver,
            Bishop => Horse,
            Rook => Dragon,
            _ => return None,
        })
    }

    pub fn unpromote(self) -> PieceKind {
        use PieceKind::*;
        match self {
            ProPawn => Pawn,
            ProLance => Lance,
            ProKnight => Knight,
            ProSilver => Silver,
            Horse => Bishop,
            Dragon => Rook,
            k => k,
        }
    }

    pub fn is_promoted(self) -> bool {
        self.unpromote() != self
    }

    /// 持ち駒配列での添字(玉・成駒は None)
    pub fn hand_index(self) -> Option<usize> {
        HAND_KINDS.iter().position(|&k| k == self)
    }

    /// USI/SFEN の英字(大文字、成駒は不可)
    pub fn usi_char(self) -> char {
        use PieceKind::*;
        match self.unpromote() {
            Pawn => 'P',
            Lance => 'L',
            Knight => 'N',
            Silver => 'S',
            Gold => 'G',
            Bishop => 'B',
            Rook => 'R',
            King => 'K',
            _ => unreachable!(),
        }
    }

    pub fn from_usi_char(c: char) -> Option<PieceKind> {
        use PieceKind::*;
        Some(match c.to_ascii_uppercase() {
            'P' => Pawn,
            'L' => Lance,
            'N' => Knight,
            'S' => Silver,
            'G' => Gold,
            'B' => Bishop,
            'R' => Rook,
            'K' => King,
            _ => return None,
        })
    }

    /// 盤面図用の1文字表記
    pub fn kanji1(self) -> &'static str {
        use PieceKind::*;
        match self {
            Pawn => "歩",
            Lance => "香",
            Knight => "桂",
            Silver => "銀",
            Gold => "金",
            Bishop => "角",
            Rook => "飛",
            King => "玉",
            ProPawn => "と",
            ProLance => "杏",
            ProKnight => "圭",
            ProSilver => "全",
            Horse => "馬",
            Dragon => "龍",
        }
    }

    /// 棋譜(KIF)用の表記
    pub fn kif_name(self) -> &'static str {
        use PieceKind::*;
        match self {
            ProLance => "成香",
            ProKnight => "成桂",
            ProSilver => "成銀",
            k => k.kanji1(),
        }
    }
}

/// 駒(手番つき)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Piece {
    pub color: Color,
    pub kind: PieceKind,
}

impl Piece {
    pub const fn new(color: Color, kind: PieceKind) -> Piece {
        Piece { color, kind }
    }
}

/// 升目。file(筋)1..=9、rank(段)1..=9。内部は 0..81 の添字。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Square(pub u8);

impl Square {
    pub fn new(file: u8, rank: u8) -> Option<Square> {
        if (1..=9).contains(&file) && (1..=9).contains(&rank) {
            Some(Square((rank - 1) * 9 + (file - 1)))
        } else {
            None
        }
    }
    pub fn file(self) -> u8 {
        self.0 % 9 + 1
    }
    pub fn rank(self) -> u8 {
        self.0 / 9 + 1
    }
    pub fn index(self) -> usize {
        self.0 as usize
    }
    /// 相対移動(筋・段の差)。盤外なら None。
    pub fn offset(self, df: i8, dr: i8) -> Option<Square> {
        let f = self.file() as i8 + df;
        let r = self.rank() as i8 + dr;
        if (1..=9).contains(&f) && (1..=9).contains(&r) {
            Square::new(f as u8, r as u8)
        } else {
            None
        }
    }
    pub fn all() -> impl Iterator<Item = Square> {
        (0..81).map(Square)
    }
    /// USI 表記 (例: 7g)
    pub fn to_usi(self) -> String {
        format!("{}{}", self.file(), (b'a' + self.rank() - 1) as char)
    }
    pub fn from_usi(s: &str) -> Option<Square> {
        let b = s.as_bytes();
        if b.len() != 2 {
            return None;
        }
        let f = b[0].checked_sub(b'0')?;
        let r = b[1].checked_sub(b'a')? + 1;
        Square::new(f, r)
    }
    /// 日本語表記 (例: ７六)
    pub fn to_ja(self) -> String {
        format!("{}{}", ZENKAKU_DIGITS[self.file() as usize], KANJI_DIGITS[self.rank() as usize])
    }
}

pub const ZENKAKU_DIGITS: [&str; 10] = ["０", "１", "２", "３", "４", "５", "６", "７", "８", "９"];
pub const KANJI_DIGITS: [&str; 10] = ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"];

/// 指し手
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Normal { from: Square, to: Square, promote: bool },
    Drop { kind: PieceKind, to: Square },
}

impl Move {
    pub fn to(self) -> Square {
        match self {
            Move::Normal { to, .. } | Move::Drop { to, .. } => to,
        }
    }

    /// USI 表記 (例: 7g7f, 8h2b+, P*5e)
    pub fn to_usi(self) -> String {
        match self {
            Move::Normal { from, to, promote } => {
                format!("{}{}{}", from.to_usi(), to.to_usi(), if promote { "+" } else { "" })
            }
            Move::Drop { kind, to } => format!("{}*{}", kind.usi_char(), to.to_usi()),
        }
    }

    /// USI 表記を読む(合法性は見ない)
    pub fn from_usi(s: &str) -> Option<Move> {
        let s = s.trim();
        if s.len() == 4 && s.as_bytes()[1] == b'*' {
            let kind = PieceKind::from_usi_char(s.chars().next()?)?;
            if kind == PieceKind::King || !s.as_bytes()[0].is_ascii_uppercase() {
                return None;
            }
            return Some(Move::Drop { kind, to: Square::from_usi(&s[2..4])? });
        }
        let (body, promote) = match s.strip_suffix('+') {
            Some(b) => (b, true),
            None => (s, false),
        };
        if body.len() != 4 || !body.is_ascii() {
            return None;
        }
        Some(Move::Normal {
            from: Square::from_usi(&body[0..2])?,
            to: Square::from_usi(&body[2..4])?,
            promote,
        })
    }
}
