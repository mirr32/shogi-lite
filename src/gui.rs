//! Windows の画面(Win32 API + GDI)。外部の GUI ライブラリは使わない。

use std::cell::RefCell;
use std::ptr::{null, null_mut};

use shogi::kif::{read_kif, write_kif, KifHeader};
use shogi::notation::{has_move_line, move_to_ja};
use shogi::prompt::{chat_text, intro_text};
use shogi::types::HAND_KINDS;
use shogi::{Color, Game, Move, PieceKind, Position, Square};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Globalization::{MultiByteToWideChar, WideCharToMultiByte};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ---------- コマンド ID ----------
const ID_NEW: u16 = 101;
const ID_OPEN: u16 = 102;
const ID_SAVE: u16 = 103;
const ID_FROM_SFEN: u16 = 104;
const ID_EXIT: u16 = 105;
const ID_COPY: u16 = 201;
const ID_PASTE: u16 = 202;
const ID_INTRO: u16 = 203;
const ID_UNDO: u16 = 204;
const ID_REDO: u16 = 205;
const ID_FIRST: u16 = 206;
const ID_LAST: u16 = 207;
const ID_RESIGN: u16 = 208;
const ID_COPY_KIF: u16 = 209;
const ID_CLAUDE_WHITE: u16 = 301;
const ID_CLAUDE_BLACK: u16 = 302;
const ID_FLIP: u16 = 303;
const ID_AUTOCOPY: u16 = 304;
const ID_HELP: u16 = 401;

const BUTTONS: [(u16, &str); 4] =
    [(ID_COPY, "局面をコピー"), (ID_PASTE, "指し手を貼り付け"), (ID_UNDO, "◀ 戻す"), (ID_REDO, "進む ▶")];

const CF_UNICODETEXT: u32 = 13;

// ---------- 色 ----------
const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}
const C_WINDOW: COLORREF = rgb(248, 245, 238);
const C_BOARD: COLORREF = rgb(236, 196, 120);
const C_LINE: COLORREF = rgb(70, 50, 30);
const C_PIECE: COLORREF = rgb(250, 232, 190);
const C_TEXT: COLORREF = rgb(20, 20, 20);
const C_PROMOTED: COLORREF = rgb(190, 30, 30);
const C_SELECT: COLORREF = rgb(250, 214, 80);
const C_LAST: COLORREF = rgb(246, 222, 160);
const C_TARGET: COLORREF = rgb(60, 120, 190);
const C_QUIET: COLORREF = rgb(110, 100, 90);

#[derive(Clone, Copy, PartialEq)]
enum Sel {
    None,
    Board(Square),
    Hand(PieceKind),
}

struct App {
    hwnd: HWND,
    game: Game,
    claude: Color,
    flipped: bool,
    auto_copy: bool,
    sel: Sel,
    status: String,
    dpi: u32,
    ui_font: HFONT,
    buttons: Vec<HWND>,
    comment_edit: HWND,
    shown_comment: String,
    menu: HMENU,
    start_time: String,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// App を借りて処理する。メッセージを回す処理(ダイアログ等)は中で呼ばないこと。
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn loword(x: usize) -> u16 {
    (x & 0xffff) as u16
}

// ---------- レイアウト ----------

struct Layout {
    sq: i32,
    bx: i32,
    by: i32,
    /// 上側(後手、反転時は先手)の持ち駒欄の左上
    top_hand: (i32, i32),
    /// 下側の持ち駒欄の左上
    bottom_hand: (i32, i32),
    hand_w: i32,
    row_h: i32,
    /// コメント欄(見出しを含む)
    panel: RECT,
    status_y: i32,
    status_h: i32,
    buttons_y: i32,
    button_h: i32,
    width: i32,
}

impl App {
    fn scale(&self, v: i32) -> i32 {
        v * self.dpi as i32 / 96
    }

    fn layout(&self) -> Layout {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(self.hwnd, &mut rc) };
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let m = self.scale(10);
        let button_h = self.scale(36);
        let status_h = self.scale(48);
        // 右側にコメント欄
        let pw = (w * 30 / 100).clamp(self.scale(220), self.scale(400));
        let panel = RECT { left: w - m - pw, top: m, right: w - m, bottom: h - m };
        let avail_w = (w - 3 * m - pw).max(100);
        let avail_h = (h - 3 * m - button_h - status_h).max(100);
        // 横: 持ち駒 1.6 + 盤 9 + 段の数字 0.5 + 持ち駒 1.6、縦: 筋の数字 0.5 + 盤 9
        let sq = ((avail_w * 10 / 127).min(avail_h * 10 / 95)).max(16);
        let total_w = sq * 127 / 10;
        let left = m + (avail_w - total_w) / 2;
        let bx = left + sq * 16 / 10;
        let by = m + sq / 2;
        let hand_w = sq * 14 / 10;
        let row_h = sq * 85 / 100;
        let board_bottom = by + 9 * sq;
        Layout {
            sq,
            bx,
            by,
            top_hand: (left, by),
            bottom_hand: (bx + 9 * sq + sq / 2 + sq / 10, board_bottom - 8 * row_h),
            hand_w,
            row_h,
            panel,
            status_y: board_bottom + m,
            status_h,
            buttons_y: board_bottom + 2 * m + status_h,
            button_h,
            width: avail_w + 2 * m,
        }
    }

    /// 画面上の列・行(0..9) → 升
    fn square_at(&self, col: i32, row: i32) -> Square {
        if self.flipped {
            Square::new(col as u8 + 1, 9 - row as u8).unwrap()
        } else {
            Square::new(9 - col as u8, row as u8 + 1).unwrap()
        }
    }

    fn square_rect(&self, l: &Layout, sq: Square) -> RECT {
        let (col, row) = if self.flipped {
            (sq.file() as i32 - 1, 9 - sq.rank() as i32)
        } else {
            (9 - sq.file() as i32, sq.rank() as i32 - 1)
        };
        RECT {
            left: l.bx + col * l.sq,
            top: l.by + row * l.sq,
            right: l.bx + (col + 1) * l.sq,
            bottom: l.by + (row + 1) * l.sq,
        }
    }

    /// 持ち駒欄の (左上, 手番)。上側の欄は 見出し→飛…歩 の順、下側は 歩…飛→見出し の逆順で並べる
    fn hand_rows(&self, l: &Layout, color: Color) -> Vec<(PieceKind, RECT)> {
        let top_color = if self.flipped { Color::Black } else { Color::White };
        let mut v = Vec::new();
        if color == top_color {
            let (x, y) = l.top_hand;
            for (i, &k) in HAND_KINDS.iter().rev().enumerate() {
                let t = y + (i as i32 + 1) * l.row_h;
                v.push((k, RECT { left: x, top: t, right: x + l.hand_w, bottom: t + l.row_h }));
            }
        } else {
            let (x, y) = l.bottom_hand;
            for (i, &k) in HAND_KINDS.iter().rev().enumerate() {
                let t = y + i as i32 * l.row_h;
                v.push((k, RECT { left: x, top: t, right: x + l.hand_w, bottom: t + l.row_h }));
            }
        }
        v
    }

    fn header_rect(&self, l: &Layout, color: Color) -> RECT {
        let top_color = if self.flipped { Color::Black } else { Color::White };
        if color == top_color {
            let (x, y) = l.top_hand;
            RECT { left: x, top: y, right: x + l.hand_w, bottom: y + l.row_h }
        } else {
            let (x, y) = l.bottom_hand;
            let t = y + 7 * l.row_h;
            RECT { left: x, top: t, right: x + l.hand_w, bottom: t + l.row_h }
        }
    }

    // ---------- 状態の変更 ----------

    fn new_game(&mut self, start: Position) {
        self.game = Game::new(start);
        self.sel = Sel::None;
        self.start_time = now_string();
        self.status = if self.game.position().side_to_move() == self.claude {
            "新しい対局です。Claude の番なので「局面をコピー」してチャットに貼ってください".into()
        } else {
            "新しい対局です。あなたの番です。盤上の駒をクリックして指してください".into()
        };
    }

    fn copy_position(&mut self) {
        let text = chat_text(&self.game, self.claude);
        if set_clipboard(self.hwnd, &text) {
            self.status = if self.game.position().side_to_move() == self.claude {
                "局面をコピーしました。チャットに貼って Claude の手を待ってください".into()
            } else {
                "相談用の局面をコピーしました。チャットに貼って相談できます".into()
            };
        } else {
            self.status = "クリップボードにコピーできませんでした".into();
        }
    }

    fn paste_move(&mut self) {
        if self.game.result().is_some() {
            self.status = "対局は終わっています。「新規対局」か「戻す」を使ってください".into();
            return;
        }
        let Some(text) = get_clipboard(self.hwnd) else {
            self.status = "クリップボードに文字がありません".into();
            return;
        };
        // 自分の番に貼った相談の返答は、指さずにコメント欄へ
        let users_turn = self.game.position().side_to_move() != self.claude;
        let single_line = text.trim().lines().count() <= 1;
        if users_turn && !single_line && !has_move_line(&text) {
            self.game.append_comment(&text);
            self.status = "相談の返答をコメント欄に表示しました。あなたの番です".into();
            return;
        }
        let before = self.game.position().clone();
        let last_to = self.game.last_to();
        match self.game.play_text(&text) {
            Ok(m) => {
                self.sel = Sel::None;
                self.status = format!("{} を指しました。{}", move_to_ja(&before, m, last_to), self.after_move_hint());
            }
            Err(e) => {
                let retry = format!(
                    "その指し手は反則か、読み取れませんでした({e})。\n下の局面をもう一度確認して、合法手から選び直してください。\n\n{}",
                    chat_text(&self.game, self.claude)
                );
                let copied = set_clipboard(self.hwnd, &retry);
                self.status = if copied {
                    format!("指せません: {e}。指し直しの依頼文をコピーしたので、チャットに貼ってください")
                } else {
                    format!("指せません: {e}")
                };
            }
        }
    }

    fn after_move_hint(&mut self) -> String {
        if let Some(r) = self.game.result() {
            if self.auto_copy {
                set_clipboard(self.hwnd, &chat_text(&self.game, self.claude));
                return format!("{}。振り返り用の局面をコピーしました", r.describe());
            }
            return r.describe();
        }
        if self.game.position().side_to_move() == self.claude {
            if self.auto_copy && set_clipboard(self.hwnd, &chat_text(&self.game, self.claude)) {
                "局面をコピーしたので、チャットに貼ってください".into()
            } else {
                "Claude の番です".into()
            }
        } else {
            "あなたの番です".into()
        }
    }

    fn play_user_move(&mut self, m: Move) {
        let before = self.game.position().clone();
        let last_to = self.game.last_to();
        match self.game.play(m) {
            Ok(()) => {
                self.sel = Sel::None;
                self.status = format!("{} を指しました。{}", move_to_ja(&before, m, last_to), self.after_move_hint());
            }
            Err(e) => self.status = format!("指せません: {e}"),
        }
    }

    /// クリック処理。成り/不成の確認が必要なら (成る手, 成らない手) を返す
    fn click(&mut self, x: i32, y: i32) -> Option<(Move, Move)> {
        let l = self.layout();
        let pos = self.game.position().clone();
        let us = pos.side_to_move();
        if self.game.result().is_some() {
            self.status = "対局は終わっています。「新規対局」か「戻す」を使ってください".into();
            return None;
        }

        // 盤上
        if x >= l.bx && x < l.bx + 9 * l.sq && y >= l.by && y < l.by + 9 * l.sq {
            let sq = self.square_at((x - l.bx) / l.sq, (y - l.by) / l.sq);
            let targets: Vec<Move> = match self.sel {
                Sel::Board(from) => pos
                    .legal_moves()
                    .into_iter()
                    .filter(|m| matches!(m, Move::Normal { from: f, to, .. } if *f == from && *to == sq))
                    .collect(),
                Sel::Hand(k) => pos
                    .legal_moves()
                    .into_iter()
                    .filter(|m| matches!(m, Move::Drop { kind, to } if *kind == k && *to == sq))
                    .collect(),
                Sel::None => Vec::new(),
            };
            match targets.len() {
                1 => {
                    self.play_user_move(targets[0]);
                    return None;
                }
                2 => {
                    let pro = *targets.iter().find(|m| matches!(m, Move::Normal { promote: true, .. }))?;
                    let non = *targets.iter().find(|m| matches!(m, Move::Normal { promote: false, .. }))?;
                    return Some((pro, non));
                }
                _ => {}
            }
            if pos.piece_at(sq).is_some_and(|p| p.color == us) && self.sel != Sel::Board(sq) {
                self.sel = Sel::Board(sq);
            } else {
                self.sel = Sel::None;
            }
            return None;
        }

        // 持ち駒
        for (k, rc) in self.hand_rows(&l, us) {
            if x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom && pos.hand_count(us, k) > 0 {
                self.sel = if self.sel == Sel::Hand(k) { Sel::None } else { Sel::Hand(k) };
                return None;
            }
        }
        self.sel = Sel::None;
        None
    }

    fn targets(&self) -> Vec<Square> {
        let pos = self.game.position();
        match self.sel {
            Sel::None => Vec::new(),
            Sel::Board(from) => pos
                .legal_moves()
                .into_iter()
                .filter_map(|m| match m {
                    Move::Normal { from: f, to, .. } if f == from => Some(to),
                    _ => None,
                })
                .collect(),
            Sel::Hand(k) => pos
                .legal_moves()
                .into_iter()
                .filter_map(|m| match m {
                    Move::Drop { kind, to } if kind == k => Some(to),
                    _ => None,
                })
                .collect(),
        }
    }

    fn update_menu_checks(&self) {
        unsafe {
            let check = |id: u16, on: bool| {
                CheckMenuItem(self.menu, id as u32, MF_BYCOMMAND | if on { MF_CHECKED } else { MF_UNCHECKED });
            };
            check(ID_CLAUDE_WHITE, self.claude == Color::White);
            check(ID_CLAUDE_BLACK, self.claude == Color::Black);
            check(ID_FLIP, self.flipped);
            check(ID_AUTOCOPY, self.auto_copy);
        }
    }

    fn relayout_buttons(&self) {
        let l = self.layout();
        let m = self.scale(10);
        let n = self.buttons.len() as i32;
        let bw = ((l.width - m * (n + 1)) / n).min(self.scale(170));
        let total = bw * n + m * (n - 1);
        let x0 = (l.width - total) / 2;
        for (i, &b) in self.buttons.iter().enumerate() {
            unsafe { MoveWindow(b, x0 + i as i32 * (bw + m), l.buttons_y, bw, l.button_h, 1) };
        }
        let head = self.scale(28);
        let p = l.panel;
        unsafe { MoveWindow(self.comment_edit, p.left, p.top + head, p.right - p.left, p.bottom - p.top - head, 1) };
    }

    /// コメント欄を今の局面のコメントに合わせる
    fn sync_comment(&mut self) {
        let c = self.game.comment();
        let text = if c.is_empty() {
            "(この局面のコメントはまだありません。Claude の返答を「指し手を貼り付け」すると、指し手以外の部分がここに表示されます)".to_string()
        } else {
            c.to_string()
        };
        if text != self.shown_comment {
            let w = wide(&text.replace('\n', "\r\n"));
            unsafe { SetWindowTextW(self.comment_edit, w.as_ptr()) };
            self.shown_comment = text;
        }
    }

    fn recreate_font(&mut self) {
        unsafe {
            if !self.ui_font.is_null() {
                DeleteObject(self.ui_font);
            }
            self.ui_font = make_font(-self.scale(14), 0, 400, "Yu Gothic UI");
            for &b in self.buttons.iter().chain(std::iter::once(&self.comment_edit)) {
                SendMessageW(b, WM_SETFONT, self.ui_font as usize, 1);
            }
        }
    }

    // ---------- 描画 ----------

    fn paint(&self, hdc: HDC) {
        let l = self.layout();
        let pos = self.game.position();
        unsafe {
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(self.hwnd, &mut rc);
            fill(hdc, &rc, C_WINDOW);

            // 盤
            let board = RECT { left: l.bx, top: l.by, right: l.bx + 9 * l.sq, bottom: l.by + 9 * l.sq };
            fill(hdc, &board, C_BOARD);
            if let Some(m) = self.game.last_move() {
                fill(hdc, &self.square_rect(&l, m.to()), C_LAST);
            }
            if let Sel::Board(s) = self.sel {
                fill(hdc, &self.square_rect(&l, s), C_SELECT);
            }
            let pen = CreatePen(PS_SOLID, self.scale(1).max(1), C_LINE);
            let old_pen = SelectObject(hdc, pen);
            for i in 0..=9 {
                MoveToEx(hdc, l.bx + i * l.sq, l.by, null_mut());
                LineTo(hdc, l.bx + i * l.sq, l.by + 9 * l.sq);
                MoveToEx(hdc, l.bx, l.by + i * l.sq, null_mut());
                LineTo(hdc, l.bx + 9 * l.sq, l.by + i * l.sq);
            }
            // 星
            let br = CreateSolidBrush(C_LINE);
            let old_br = SelectObject(hdc, br);
            let r = (l.sq / 16).max(2);
            for (cx, cy) in [(3, 3), (6, 3), (3, 6), (6, 6)] {
                let (x, y) = (l.bx + cx * l.sq, l.by + cy * l.sq);
                Ellipse(hdc, x - r, y - r, x + r + 1, y + r + 1);
            }
            SelectObject(hdc, old_br);
            DeleteObject(br);

            // 座標
            SetBkMode(hdc, TRANSPARENT as i32);
            let small = make_font(-(l.sq * 30 / 100), 0, 400, "Yu Gothic UI");
            let old_font = SelectObject(hdc, small);
            SetTextColor(hdc, C_QUIET);
            for col in 0..9 {
                let sq = self.square_at(col, 0);
                let rc = RECT { left: l.bx + col * l.sq, top: l.by - l.sq / 2, right: l.bx + (col + 1) * l.sq, bottom: l.by };
                draw_text(hdc, &sq.file().to_string(), rc);
            }
            for row in 0..9 {
                let sq = self.square_at(0, row);
                let rc = RECT {
                    left: l.bx + 9 * l.sq,
                    top: l.by + row * l.sq,
                    right: l.bx + 9 * l.sq + l.sq / 2,
                    bottom: l.by + (row + 1) * l.sq,
                };
                draw_text(hdc, shogi::types::KANJI_DIGITS[sq.rank() as usize], rc);
            }

            // 駒
            let font_up = make_font(-(l.sq * 60 / 100), 0, 600, "Yu Mincho");
            let font_down = make_font(-(l.sq * 60 / 100), 1800, 600, "Yu Mincho");
            for s in Square::all() {
                if let Some(p) = pos.piece_at(s) {
                    let rc = self.square_rect(&l, s);
                    let down = (p.color == Color::White) != self.flipped;
                    draw_piece(hdc, &rc, p.kind, down, font_up, font_down, 100);
                }
            }

            // 移動先の印
            let tb = CreateSolidBrush(C_TARGET);
            let old_tb = SelectObject(hdc, tb);
            let np = SelectObject(hdc, GetStockObject(NULL_PEN));
            let r = (l.sq / 9).max(3);
            for t in self.targets() {
                let rc = self.square_rect(&l, t);
                let (cx, cy) = ((rc.left + rc.right) / 2, (rc.top + rc.bottom) / 2);
                Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
            }
            SelectObject(hdc, np);
            SelectObject(hdc, old_tb);
            DeleteObject(tb);

            // 持ち駒
            let ui = make_font(-self.scale(14), 0, 600, "Yu Gothic UI");
            let small_up = make_font(-(l.sq * 48 / 100), 0, 600, "Yu Mincho");
            let small_down = make_font(-(l.sq * 48 / 100), 1800, 600, "Yu Mincho");
            for color in [Color::Black, Color::White] {
                let hdr = self.header_rect(&l, color);
                let who = if color == self.claude { "Claude" } else { "あなた" };
                let turn = if pos.side_to_move() == color { " ●" } else { "" };
                SelectObject(hdc, ui);
                SetTextColor(hdc, C_TEXT);
                draw_text(hdc, &format!("{}{}{}", color.mark(), who, turn), hdr);
                let down = (color == Color::White) != self.flipped;
                for (k, rc) in self.hand_rows(&l, color) {
                    let n = pos.hand_count(color, k);
                    if n == 0 {
                        continue;
                    }
                    if self.sel == Sel::Hand(k) && pos.side_to_move() == color {
                        fill(hdc, &rc, C_SELECT);
                    }
                    let piece_rc = RECT { left: rc.left, top: rc.top, right: rc.left + l.row_h, bottom: rc.bottom };
                    draw_piece(hdc, &piece_rc, k, down, small_up, small_down, 90);
                    if n > 1 {
                        SelectObject(hdc, small);
                        SetTextColor(hdc, C_TEXT);
                        let nrc = RECT { left: rc.left + l.row_h, top: rc.top, right: rc.right, bottom: rc.bottom };
                        draw_text(hdc, &format!("×{n}"), nrc);
                    }
                }
            }

            // 状況表示
            SelectObject(hdc, ui);
            SetTextColor(hdc, C_TEXT);
            let n = self.game.cursor();
            let side = pos.side_to_move();
            let mut line1 = format!("{}手目まで  次は{}{}", n, side.mark(), if side == self.claude { "Claude" } else { "あなた" });
            if n > 0 {
                let list = self.game.move_list_ja();
                line1.push_str(&format!("  直前: {}", list[n - 1]));
            }
            if pos.in_check() && self.game.result().is_none() {
                line1.push_str("  王手!");
            }
            if n < self.game.len() {
                line1.push_str(&format!("  (全{}手のうち {}手目を表示中)", self.game.len(), n));
            }
            let half = l.status_h / 2;
            let rc1 = RECT { left: 0, top: l.status_y, right: l.width, bottom: l.status_y + half };
            draw_text(hdc, &line1, rc1);
            let font_msg = make_font(-self.scale(13), 0, 400, "Yu Gothic UI");
            SelectObject(hdc, font_msg);
            SetTextColor(hdc, C_QUIET);
            let rc2 = RECT { left: 0, top: l.status_y + half, right: l.width, bottom: l.status_y + l.status_h };
            draw_text(hdc, &self.status, rc2);

            // コメント欄の見出し
            SelectObject(hdc, ui);
            SetTextColor(hdc, C_TEXT);
            let p = l.panel;
            let head = RECT { left: p.left, top: p.top, right: p.right, bottom: p.top + self.scale(28) };
            let mut head_l = head;
            let w: Vec<u16> = "コメント".encode_utf16().collect();
            DrawTextW(hdc, w.as_ptr(), w.len() as i32, &mut head_l, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

            SelectObject(hdc, old_font);
            SelectObject(hdc, old_pen);
            for f in [small, font_up, font_down, ui, small_up, small_down, font_msg] {
                DeleteObject(f);
            }
            DeleteObject(pen);
        }
    }
}

unsafe fn make_font(height: i32, escapement: i32, weight: i32, face: &str) -> HFONT {
    let face = wide(face);
    CreateFontW(
        height,
        0,
        escapement,
        escapement,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as _,
        OUT_DEFAULT_PRECIS as _,
        CLIP_DEFAULT_PRECIS as _,
        CLEARTYPE_QUALITY as _,
        DEFAULT_PITCH as _,
        face.as_ptr(),
    )
}

unsafe fn fill(hdc: HDC, rc: &RECT, color: COLORREF) {
    let b = CreateSolidBrush(color);
    FillRect(hdc, rc, b);
    DeleteObject(b);
}

unsafe fn draw_text(hdc: HDC, s: &str, mut rc: RECT) {
    if s.is_empty() {
        return;
    }
    let w: Vec<u16> = s.encode_utf16().collect();
    DrawTextW(hdc, w.as_ptr(), w.len() as i32, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
}

/// 五角形の駒を描く。down = 相手向き(180 度回転)
unsafe fn draw_piece(hdc: HDC, rc: &RECT, kind: PieceKind, down: bool, up_font: HFONT, down_font: HFONT, size_pct: i32) {
    let s = (rc.right - rc.left).min(rc.bottom - rc.top) * size_pct / 100;
    let (cx, cy) = ((rc.left + rc.right) / 2, (rc.top + rc.bottom) / 2);
    let sign = if down { -1 } else { 1 };
    let pt = |x: i32, y: i32| POINT { x: cx + sign * x * s / 100, y: cy + sign * y * s / 100 };
    let pts = [pt(0, -44), pt(30, -32), pt(37, 42), pt(-37, 42), pt(-30, -32)];
    let br = CreateSolidBrush(C_PIECE);
    let pen = CreatePen(PS_SOLID, 1, C_LINE);
    let ob = SelectObject(hdc, br);
    let op = SelectObject(hdc, pen);
    Polygon(hdc, pts.as_ptr(), pts.len() as i32);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
    DeleteObject(br);
    DeleteObject(pen);

    let text: Vec<u16> = kind.kanji1().encode_utf16().collect();
    SetTextColor(hdc, if kind.is_promoted() { C_PROMOTED } else { C_TEXT });
    let old = SelectObject(hdc, up_font);
    let mut size: SIZE = std::mem::zeroed();
    GetTextExtentPoint32W(hdc, text.as_ptr(), text.len() as i32, &mut size);
    let ty = cy + sign * s * 5 / 100;
    if down {
        SelectObject(hdc, down_font);
        TextOutW(hdc, cx + size.cx / 2, ty + size.cy / 2, text.as_ptr(), text.len() as i32);
    } else {
        TextOutW(hdc, cx - size.cx / 2, ty - size.cy / 2, text.as_ptr(), text.len() as i32);
    }
    SelectObject(hdc, old);
}

// ---------- クリップボード ----------

fn set_clipboard(hwnd: HWND, text: &str) -> bool {
    let w: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return false;
        }
        EmptyClipboard();
        let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        if h.is_null() {
            CloseClipboard();
            return false;
        }
        let p = GlobalLock(h) as *mut u16;
        std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
        GlobalUnlock(h);
        let ok = !SetClipboardData(CF_UNICODETEXT, h).is_null();
        CloseClipboard();
        ok
    }
}

fn get_clipboard(hwnd: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        let mut out = None;
        if !h.is_null() {
            let p = GlobalLock(h) as *const u16;
            if !p.is_null() {
                let mut len = 0;
                while *p.add(len) != 0 {
                    len += 1;
                }
                out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, len)));
                GlobalUnlock(h);
            }
        }
        CloseClipboard();
        out.map(|s| s.replace("\r\n", "\n"))
    }
}

// ---------- ファイル ----------

fn file_dialog(hwnd: HWND, save: bool) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let filter: Vec<u16> = "棋譜 (*.kifu;*.kif)\0*.kifu;*.kif\0すべてのファイル\0*.*\0\0".encode_utf16().collect();
    let ext = wide("kifu");
    let mut buf = [0u16; 520];
    if save {
        let name: Vec<u16> = format!("shogi-{}.kifu", now_string().replace(['/', ':', ' '], "")).encode_utf16().collect();
        buf[..name.len()].copy_from_slice(&name);
    }
    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrDefExt = ext.as_ptr();
        let ok = if save {
            ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
            GetSaveFileNameW(&mut ofn)
        } else {
            ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
            GetOpenFileNameW(&mut ofn)
        };
        if ok == 0 {
            return None;
        }
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(std::ffi::OsString::from_wide(&buf[..len]).into())
}

/// UTF-8 でなければ Shift_JIS(CP932)として読む
fn decode_text(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    unsafe {
        let n = MultiByteToWideChar(932, 0, bytes.as_ptr(), bytes.len() as i32, null_mut(), 0);
        let mut w = vec![0u16; n.max(0) as usize];
        MultiByteToWideChar(932, 0, bytes.as_ptr(), bytes.len() as i32, w.as_mut_ptr(), n);
        String::from_utf16_lossy(&w)
    }
}

/// .kif は Shift_JIS、それ以外は UTF-8 で書く(多くの将棋ソフトの慣例)
fn encode_for_path(path: &std::path::Path, text: &str) -> Vec<u8> {
    let text = text.replace('\n', "\r\n");
    let is_kif = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("kif"));
    if !is_kif {
        return text.into_bytes();
    }
    let w: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let n = WideCharToMultiByte(932, 0, w.as_ptr(), w.len() as i32, null_mut(), 0, null(), null_mut());
        let mut out = vec![0u8; n.max(0) as usize];
        WideCharToMultiByte(932, 0, w.as_ptr(), w.len() as i32, out.as_mut_ptr(), n, null(), null_mut());
        out
    }
}

fn now_string() -> String {
    unsafe {
        let mut t: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut t);
        format!("{:04}/{:02}/{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
}

fn message_box(hwnd: HWND, text: &str, flags: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let t = wide(text);
    let c = wide("shogi-lite");
    unsafe { MessageBoxW(hwnd, t.as_ptr(), c.as_ptr(), flags) }
}

const HELP: &str = "使い方\n\n\
1. 「対局」→「対局の始め方をコピー」を claude.ai のチャットに貼ります(最初の 1 回だけ)。\n\
2. あなたの番: 駒をクリックし、青い印の升をクリックして指します。持ち駒は盤の横をクリックします。\n\
   指すと局面が自動でコピーされるので、チャットに貼ってください。\n\
3. Claude の返答(全文で OK)をコピーし、「指し手を貼り付け」を押すと盤に反映されます。\n\
   反則なら理由つきの指し直し依頼文がコピーされます。\n\
4. 自分の番に相談したいときは「局面をコピー」を押してチャットに貼ります。\n\n\
キー: Ctrl+C 局面をコピー / Ctrl+V 指し手を貼り付け / ← → 戻す・進む / Ctrl+S 保存 / Ctrl+O 開く / F 盤を反転";

// ---------- ウィンドウ ----------

fn on_command(hwnd: HWND, id: u16) {
    match id {
        ID_NEW => {
            let has_moves = with_app(|a| !a.game.is_empty()).unwrap_or(false);
            if has_moves && message_box(hwnd, "新しい対局を始めますか?\n今の棋譜は保存されません。", MB_YESNO | MB_ICONQUESTION) != IDYES {
                return;
            }
            with_app(|a| a.new_game(Position::startpos()));
        }
        ID_FROM_SFEN => {
            with_app(|a| match get_clipboard(a.hwnd).map(|t| t.trim().to_string()) {
                Some(t) => {
                    let line = t.lines().find(|l| l.contains("sfen")).unwrap_or(&t);
                    let s = line.split_once("sfen").map_or(line, |(_, r)| r).trim();
                    match Position::from_sfen(s) {
                        Ok(p) => {
                            a.new_game(p);
                            a.status = "クリップボードの SFEN から始めました".into();
                        }
                        Err(e) => a.status = format!("SFEN を読めません: {e}"),
                    }
                }
                None => a.status = "クリップボードに文字がありません".into(),
            });
        }
        ID_OPEN => {
            if let Some(path) = file_dialog(hwnd, false) {
                let result = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| read_kif(&decode_text(&b)));
                with_app(|a| match result {
                    Ok(g) => {
                        a.game = g;
                        a.sel = Sel::None;
                        a.status = format!("棋譜を開きました({}手)", a.game.len());
                    }
                    Err(e) => a.status = format!("棋譜を開けません: {e}"),
                });
            }
        }
        ID_SAVE => {
            if let Some(path) = file_dialog(hwnd, true) {
                let text = with_app(|a| {
                    let (b, w) = if a.claude == Color::White { ("あなた", "Claude") } else { ("Claude", "あなた") };
                    let header = KifHeader {
                        start_time: Some(a.start_time.clone()),
                        black_name: Some(b.into()),
                        white_name: Some(w.into()),
                    };
                    write_kif(&a.game, &header)
                })
                .unwrap_or_default();
                let r = std::fs::write(&path, encode_for_path(&path, &text));
                with_app(|a| {
                    a.status = match r {
                        Ok(()) => format!("保存しました: {}", path.display()),
                        Err(e) => format!("保存できません: {e}"),
                    }
                });
            }
        }
        ID_EXIT => unsafe {
            DestroyWindow(hwnd);
        },
        ID_COPY => {
            with_app(|a| a.copy_position());
        }
        ID_PASTE => {
            with_app(|a| a.paste_move());
        }
        ID_INTRO => {
            with_app(|a| {
                let ok = set_clipboard(a.hwnd, &intro_text(a.claude));
                a.status = if ok {
                    "対局の始め方をコピーしました。チャットの最初に貼ってください".into()
                } else {
                    "コピーできませんでした".into()
                };
            });
        }
        ID_COPY_KIF => {
            with_app(|a| {
                let ok = set_clipboard(a.hwnd, &write_kif(&a.game, &KifHeader::default()));
                a.status = if ok { "棋譜(KIF)をコピーしました".into() } else { "コピーできませんでした".into() };
            });
        }
        ID_UNDO | ID_REDO | ID_FIRST | ID_LAST => {
            with_app(|a| {
                match id {
                    ID_UNDO => {
                        a.game.undo();
                    }
                    ID_REDO => {
                        a.game.redo();
                    }
                    ID_FIRST => a.game.goto(0),
                    _ => a.game.goto(usize::MAX),
                }
                a.sel = Sel::None;
                a.status = if a.game.cursor() < a.game.len() {
                    "途中の局面です。ここから指すと、先の手順は消えます".into()
                } else {
                    "最新の局面です".into()
                };
            });
        }
        ID_RESIGN => {
            if message_box(hwnd, "投了しますか?", MB_YESNO | MB_ICONQUESTION) == IDYES {
                with_app(|a| {
                    a.game.resign();
                    a.status = a.game.result().map(|r| r.describe()).unwrap_or_default();
                });
            }
        }
        ID_CLAUDE_WHITE | ID_CLAUDE_BLACK => {
            with_app(|a| {
                a.claude = if id == ID_CLAUDE_WHITE { Color::White } else { Color::Black };
                a.flipped = a.claude == Color::Black;
                a.status = format!("Claude は{}です", a.claude.name_ja());
                a.update_menu_checks();
            });
        }
        ID_FLIP => {
            with_app(|a| {
                a.flipped = !a.flipped;
                a.update_menu_checks();
            });
        }
        ID_AUTOCOPY => {
            with_app(|a| {
                a.auto_copy = !a.auto_copy;
                a.update_menu_checks();
            });
        }
        ID_HELP => {
            message_box(hwnd, HELP, MB_OK | MB_ICONINFORMATION);
        }
        _ => return,
    }
    with_app(|a| {
        a.relayout_buttons();
        a.sync_comment();
    });
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            // ちらつき防止のため、メモリ上に描いてから転送する
            let mem = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, rc.right.max(1), rc.bottom.max(1));
            let old = SelectObject(mem, bmp);
            with_app(|a| a.paint(mem));
            BitBlt(hdc, 0, 0, rc.right, rc.bottom, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_LBUTTONDOWN => {
            let x = (lp & 0xffff) as i16 as i32;
            let y = ((lp >> 16) & 0xffff) as i16 as i32;
            let ask = with_app(|a| a.click(x, y)).flatten();
            if let Some((pro, non)) = ask {
                InvalidateRect(hwnd, null(), 0);
                let r = message_box(hwnd, "成りますか?", MB_YESNOCANCEL | MB_ICONQUESTION);
                with_app(|a| {
                    if r == IDYES {
                        a.play_user_move(pro);
                    } else if r == IDNO {
                        a.play_user_move(non);
                    } else {
                        a.sel = Sel::None;
                    }
                });
            }
            with_app(|a| a.sync_comment());
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_RBUTTONDOWN => {
            with_app(|a| a.sel = Sel::None);
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_COMMAND => {
            on_command(hwnd, loword(wp));
            0
        }
        WM_SIZE => {
            with_app(|a| a.relayout_buttons());
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_DPICHANGED => {
            with_app(|a| {
                a.dpi = loword(wp) as u32;
                a.recreate_font();
            });
            let rc = &*(lp as *const RECT);
            SetWindowPos(hwnd, null_mut(), rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, SWP_NOZORDER | SWP_NOACTIVATE);
            0
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lp as *mut MINMAXINFO);
            info.ptMinTrackSize = POINT { x: 480, y: 480 };
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn build_menu() -> HMENU {
    unsafe {
        let bar = CreateMenu();
        let add = |m: HMENU, id: u16, s: &str| {
            let w = wide(s);
            AppendMenuW(m, MF_STRING, id as usize, w.as_ptr());
        };
        let sep = |m: HMENU| {
            AppendMenuW(m, MF_SEPARATOR, 0, null());
        };
        let popup = |title: &str, sub: HMENU| {
            let w = wide(title);
            AppendMenuW(bar, MF_POPUP, sub as usize, w.as_ptr());
        };

        let file = CreatePopupMenu();
        add(file, ID_NEW, "新規対局(&N)\tCtrl+N");
        add(file, ID_FROM_SFEN, "クリップボードの SFEN から開始");
        sep(file);
        add(file, ID_OPEN, "棋譜を開く(&O)...\tCtrl+O");
        add(file, ID_SAVE, "棋譜を保存(&S)...\tCtrl+S");
        add(file, ID_COPY_KIF, "棋譜(KIF)をコピー");
        sep(file);
        add(file, ID_EXIT, "終了(&X)");
        popup("ファイル(&F)", file);

        let game = CreatePopupMenu();
        add(game, ID_INTRO, "対局の始め方をコピー(最初に 1 回)");
        sep(game);
        add(game, ID_COPY, "局面をコピー\tCtrl+C");
        add(game, ID_PASTE, "指し手を貼り付け\tCtrl+V");
        sep(game);
        add(game, ID_UNDO, "一手戻す\t←");
        add(game, ID_REDO, "一手進む\t→");
        add(game, ID_FIRST, "最初へ\tHome");
        add(game, ID_LAST, "最後へ\tEnd");
        sep(game);
        add(game, ID_RESIGN, "投了");
        popup("対局(&G)", game);

        let opt = CreatePopupMenu();
        add(opt, ID_CLAUDE_WHITE, "Claude は後手");
        add(opt, ID_CLAUDE_BLACK, "Claude は先手");
        sep(opt);
        add(opt, ID_FLIP, "盤を反転\tF");
        add(opt, ID_AUTOCOPY, "指したら局面を自動でコピー");
        popup("設定(&O)", opt);

        let help = CreatePopupMenu();
        add(help, ID_HELP, "使い方");
        popup("ヘルプ(&H)", help);
        bar
    }
}

fn accelerators() -> HACCEL {
    let v = |key: u16, cmd: u16, ctrl: bool| ACCEL { fVirt: FVIRTKEY | if ctrl { FCONTROL } else { 0 }, key, cmd };
    let table = [
        v(b'N' as u16, ID_NEW, true),
        v(b'O' as u16, ID_OPEN, true),
        v(b'S' as u16, ID_SAVE, true),
        v(b'C' as u16, ID_COPY, true),
        v(b'V' as u16, ID_PASTE, true),
        v(b'Z' as u16, ID_UNDO, true),
        v(b'Y' as u16, ID_REDO, true),
        v(VK_LEFT, ID_UNDO, false),
        v(VK_RIGHT, ID_REDO, false),
        v(VK_HOME, ID_FIRST, false),
        v(VK_END, ID_LAST, false),
        v(b'F' as u16, ID_FLIP, false),
    ];
    unsafe { CreateAcceleratorTableW(table.as_ptr(), table.len() as i32) }
}

pub fn run() {
    unsafe {
        // パニック時は黙って落ちずに、場所を表示する(報告用)
        std::panic::set_hook(Box::new(|info| {
            message_box(null_mut(), &format!("内部エラーのため終了します。\n\n{info}"), MB_OK | MB_ICONERROR);
        }));
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hinst = GetModuleHandleW(null());
        let class = wide("ShogiLiteWindow");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: LoadIconW(hinst, 1 as _),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);

        let dpi = GetDpiForSystem();
        let sc = |v: i32| v * dpi as i32 / 96;
        let menu = build_menu();
        let title = wide("shogi-lite");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            sc(820),
            sc(820),
            null_mut(),
            menu,
            hinst,
            null(),
        );
        let dpi = GetDpiForWindow(hwnd);

        let mut buttons = Vec::new();
        let btn_class = wide("BUTTON");
        for (id, label) in BUTTONS {
            let w = wide(label);
            let b = CreateWindowExW(
                0,
                btn_class.as_ptr(),
                w.as_ptr(),
                WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
                0,
                0,
                10,
                10,
                hwnd,
                id as usize as HMENU,
                hinst,
                null(),
            );
            buttons.push(b);
        }

        let edit_class = wide("EDIT");
        let comment_edit = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            edit_class.as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE | WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
            0,
            0,
            10,
            10,
            hwnd,
            null_mut(),
            hinst,
            null(),
        );

        let mut app = App {
            hwnd,
            game: Game::default(),
            claude: Color::White,
            flipped: false,
            auto_copy: true,
            sel: Sel::None,
            status: String::new(),
            dpi,
            ui_font: null_mut(),
            buttons,
            comment_edit,
            shown_comment: String::new(),
            menu,
            start_time: String::new(),
        };
        app.new_game(Position::startpos());
        app.status = "まず「対局」→「対局の始め方をコピー」をチャットに貼ってください。使い方は「ヘルプ」にあります".into();
        app.recreate_font();
        app.update_menu_checks();
        app.relayout_buttons();
        app.sync_comment();
        APP.with(|a| *a.borrow_mut() = Some(app));

        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);

        let accel = accelerators();
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if TranslateAcceleratorW(hwnd, accel, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
