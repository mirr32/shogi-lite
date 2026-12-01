use shogi::kif::{read_kif, write_kif, KifHeader};
use shogi::notation::{extract_move, parse_ja_move};
use shogi::prompt::chat_text;
use shogi::*;

fn perft(pos: &Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let moves = pos.legal_moves();
    if depth == 1 {
        return moves.len() as u64;
    }
    moves.iter().map(|&m| perft(&pos.play(m).unwrap(), depth - 1)).sum()
}

fn usi(s: &str) -> Move {
    Move::from_usi(s).unwrap()
}

#[test]
fn perft_startpos() {
    let p = Position::startpos();
    assert_eq!(perft(&p, 1), 30);
    assert_eq!(perft(&p, 2), 900);
    assert_eq!(perft(&p, 3), 25470);
}

#[test]
#[ignore] // 時間がかかるので `cargo test --release -- --ignored` で実行
fn perft_startpos_depth4() {
    assert_eq!(perft(&Position::startpos(), 4), 719731);
}

#[test]
fn sfen_roundtrip() {
    for s in [
        STARTPOS_SFEN,
        "lnsgkgsnl/1r5b1/ppppppppp/9/9/2P6/PP1PPPPPP/1B5R1/LNSGKGSNL w - 2",
        "8l/1l+R2P3/p2pBG1pp/kps1p4/Nn1P2G2/P1P1P2PP/1PS6/1KSG3+r1/LN2+p3L w Sbgn3p 124",
    ] {
        assert_eq!(Position::from_sfen(s).unwrap().to_sfen(), s);
    }
}

#[test]
fn rejects_bad_sfen() {
    assert!(Position::from_sfen("lnsgkgsnl/1r5b1 b - 1").is_err());
    assert!(Position::from_sfen("lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSN b - 1").is_err());
}

#[test]
fn usi_move_format() {
    assert_eq!(usi("7g7f").to_usi(), "7g7f");
    assert_eq!(usi("8h2b+").to_usi(), "8h2b+");
    assert_eq!(usi("P*5e").to_usi(), "P*5e");
    assert!(Move::from_usi("K*5e").is_none());
    assert!(Move::from_usi("0a1b").is_none());
    assert!(Move::from_usi("hello").is_none());
}

#[test]
fn illegal_reasons() {
    let p = Position::startpos();
    assert_eq!(p.check_move(usi("7g7e")), Err(IllegalReason::CannotReach));
    assert_eq!(p.check_move(usi("7c7d")), Err(IllegalReason::NotYourPiece));
    assert_eq!(p.check_move(usi("5e5d")), Err(IllegalReason::NoPiece));
    assert_eq!(p.check_move(usi("P*5e")), Err(IllegalReason::NotInHand));
    assert_eq!(p.check_move(usi("7g7f+")), Err(IllegalReason::CannotPromote));
    // 角道を開けて角交換
    let p = ["7g7f", "3c3d"].iter().fold(p, |p, m| p.play(usi(m)).unwrap());
    assert!(p.is_legal(usi("8h2b+")));
    assert!(p.is_legal(usi("8h2b")));
}

#[test]
fn nifu_and_dead_piece() {
    // 先手が歩を持っていて、5筋に歩がある
    let p = Position::from_sfen("4k4/9/9/9/9/9/4P4/9/4K4 b P 1").unwrap();
    assert_eq!(p.check_move(usi("P*5e")), Err(IllegalReason::Nifu));
    assert_eq!(p.check_move(usi("P*4a")), Err(IllegalReason::DeadPiece));
    assert!(p.is_legal(usi("P*4e")));
    // 1段目への歩の不成は反則
    let p = Position::from_sfen("4k4/P8/9/9/9/9/9/9/4K4 b - 1").unwrap();
    assert_eq!(p.check_move(usi("9b9a")), Err(IllegalReason::MustPromote));
    assert!(p.is_legal(usi("9b9a+")));
}

#[test]
fn uchifuzume() {
    // 後手玉 1a(2a は自分の香で塞がる)、先手の金が 2c(1b に利く)。1b に歩を打つと詰みなので反則
    let p = Position::from_sfen("7lk/9/7G1/9/9/9/9/9/K8 b P 1").unwrap();
    assert_eq!(p.check_move(usi("P*1b")), Err(IllegalReason::Uchifuzume));
    // 突き歩詰めは反則ではない
    let p = Position::from_sfen("7lk/9/7GP/9/9/9/9/9/K8 b - 1").unwrap();
    let after = p.play(usi("1c1b")).unwrap();
    assert!(after.is_checkmate());
}

#[test]
fn leaves_king_in_check() {
    // 先手玉 5i に後手飛車 5a から王手。関係ない手は指せない
    let p = Position::from_sfen("4r4/9/9/9/9/9/P8/9/4K4 b - 1").unwrap();
    assert!(p.in_check());
    assert_eq!(p.check_move(usi("9g9f")), Err(IllegalReason::LeavesKingInCheck));
    assert!(p.is_legal(usi("5i4i")));
}

#[test]
fn checkmate_ends_game() {
    // 頭金
    let p = Position::from_sfen("4k4/9/4P4/9/9/9/9/9/4K4 b G 1").unwrap();
    let mut g = Game::new(p);
    g.play(usi("G*5b")).unwrap();
    assert_eq!(g.result(), Some(GameResult::Checkmate { winner: Color::Black }));
}

#[test]
fn japanese_notation() {
    let p = Position::startpos();
    assert_eq!(parse_ja_move(&p, "▲7六歩", None).unwrap(), usi("7g7f"));
    assert_eq!(parse_ja_move(&p, "７六歩(77)", None).unwrap(), usi("7g7f"));
    assert_eq!(parse_ja_move(&p, "76歩", None).unwrap(), usi("7g7f"));
    // 金が 2 枚とも 5h に行ける: 右・左で区別
    assert_eq!(parse_ja_move(&p, "5八金右", None).unwrap(), usi("4i5h"));
    assert_eq!(parse_ja_move(&p, "5八金左", None).unwrap(), usi("6i5h"));
    assert!(parse_ja_move(&p, "5八金", None).is_err());
    // 後手から見た右は筋の大きい側
    let p = p.play(usi("2g2f")).unwrap();
    assert_eq!(parse_ja_move(&p, "△5二金右", None).unwrap(), usi("6a5b"));
    // 同、打、成
    let p = Position::startpos();
    let p = ["7g7f", "3c3d"].iter().fold(p, |p, m| p.play(usi(m)).unwrap());
    let m = parse_ja_move(&p, "2二角成", None).unwrap();
    assert_eq!(m, usi("8h2b+"));
    let p = p.play(m).unwrap();
    let m = parse_ja_move(&p, "△同 銀", Some(m.to())).unwrap();
    assert_eq!(m, usi("3a2b"));
    let p = p.play(m).unwrap();
    assert_eq!(parse_ja_move(&p, "▲4五角打", None).unwrap(), usi("B*4e"));
}

#[test]
fn extract_move_from_reply() {
    let p = Position::startpos().play(usi("7g7f")).unwrap();
    let reply = "角道を開けましたね。こちらも 3c3d で応じます。\n候補: 8c8d, 3c3d\n\n指し手: 3c3d";
    assert_eq!(extract_move(&p, reply, Some(usi("7g7f").to())).unwrap(), usi("3c3d"));
    let reply = "**指し手:** 8c8d";
    assert_eq!(extract_move(&p, reply, None).unwrap(), usi("8c8d"));
    let reply = "指し手：△3四歩";
    assert_eq!(extract_move(&p, reply, None).unwrap(), usi("3c3d"));
    // 指し手の行がなければ最後の USI 表記
    let reply = "8c8d も考えましたが 3c3d にします。";
    assert_eq!(extract_move(&p, reply, None).unwrap(), usi("3c3d"));
    // 反則は理由つきで拒否
    let err = extract_move(&p, "指し手: 3c3b", None).unwrap_err();
    assert!(err.contains("3c3b"), "{err}");
}

#[test]
fn kif_roundtrip() {
    let mut g = Game::default();
    for m in ["7g7f", "3c3d", "8h2b+", "3a2b", "B*4e", "8c8d"] {
        g.play(usi(m)).unwrap();
    }
    g.resign();
    let text = write_kif(&g, &KifHeader::default());
    assert!(text.contains("   3 ２二角成(88)"), "{text}");
    assert!(text.contains("   4 同　銀(31)"), "{text}");
    assert!(text.contains("   5 ４五角打"), "{text}");
    assert!(text.contains("まで6手で後手の勝ち"), "{text}");
    let g2 = read_kif(&text).unwrap();
    assert_eq!(g2.all_moves(), g.all_moves());
    assert_eq!(g2.result(), Some(GameResult::Resign { winner: Color::White }));
}

#[test]
fn kif_with_time_column() {
    let text = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)   ( 0:01/00:00:01)\n   2 ３四歩(33)   ( 0:02/00:00:02)\n";
    let g = read_kif(text).unwrap();
    assert_eq!(g.len(), 2);
}

#[test]
fn kif_reads_headers_and_time_column() {
    // KIF files from other shogi apps carry metadata above the move table and a
    // consumption-time column after each move. Neither should become a move.
    let text = "# KIF形式棋譜ファイル\n開始日時：2026/12/01 10:00:00\n手合割：平手\n先手：先手太郎\n後手：後手花子\n手数----指手---------消費時間--\n   1 ７六歩(77)   ( 0:01/00:00:01)\n   2 ３四歩(33)   ( 0:02/00:00:02)\n   3 ８六歩(87)   ( 0:03/00:00:03)\n";
    let g = read_kif(text).unwrap();
    assert_eq!(g.len(), 3);
    assert_eq!(g.start_position().to_sfen(), STARTPOS_SFEN);
    assert_eq!(g.move_kif(0), "７六歩(77)");
    assert_eq!(g.move_kif(1), "３四歩(33)");
    assert_eq!(g.move_kif(2), "８六歩(87)");
}

#[test]
fn kif_reads_star_comments_at_each_move() {
    // A '*' line is a comment on the move just before it. Comments before the
    // move table are header metadata and are not attached to any move.
    let text = "手合割：平手\n*这是表头注释，不属于任何一手\n手数----指手---------消費時間--\n*开局第一感\n   1 ７六歩(77)\n*后手也应手\n   2 ３四歩(33)\n";
    let g = read_kif(text).unwrap();
    assert_eq!(g.len(), 2);
    // read_kif attaches a '*' line to the move before it; the very first one
    // belongs to the position before move 1 (comment_at(0)).
    assert_eq!(g.comment_at(0), "开局第一感");
    assert_eq!(g.comment_at(1), "后手也应手");
}

#[test]
fn kif_reads_main_line_only_and_stops_at_variation() {
    // 変化： begins a variation. read_kif keeps only the main line up to it.
    let text = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n変化：3手\n   3 ２六歩(27)\n   4 ８四歩(83)\n";
    let g = read_kif(text).unwrap();
    assert_eq!(g.len(), 2);
    assert_eq!(g.move_kif(0), "７六歩(77)");
    assert_eq!(g.move_kif(1), "３四歩(33)");
}

#[test]
fn kif_reads_resign_ending() {
    let text = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n   3 投了\nまで2手で後手の勝ち\n";
    let g = read_kif(text).unwrap();
    assert_eq!(g.len(), 2);
    assert_eq!(
        g.result(),
        Some(GameResult::Resign {
            winner: Color::White
        })
    );
}

#[test]
fn kif_reads_interruption_ending_without_result() {
    // 中断 ends the game record but declares no winner, unlike 投了.
    let text = "手合割：平手\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n   3 中断\n";
    let g = read_kif(text).unwrap();
    assert_eq!(g.len(), 2);
    assert_eq!(g.result(), None);
}

#[test]
fn kif_reads_utf8_kifu_with_bom() {
    // .kifu is conventionally UTF-8; a UTF-8 BOM from a text editor must not
    // break the header detection (the board position is written in BOD form).
    let text = "\u{feff}手合割：平手\n先手：先手太郎\n後手：後手花子\n手数----指手---------消費時間--\n   1 ７六歩(77)\n   2 ３四歩(33)\n";
    let g = read_kif(text).unwrap();
    assert_eq!(g.len(), 2);
    assert_eq!(g.start_position().to_sfen(), STARTPOS_SFEN);
    assert_eq!(g.move_kif(0), "７六歩(77)");
}

#[test]
fn undo_redo_and_branch() {
    let mut g = Game::default();
    g.play(usi("7g7f")).unwrap();
    g.play(usi("3c3d")).unwrap();
    assert!(g.undo());
    assert_eq!(g.cursor(), 1);
    assert!(g.redo());
    assert!(g.undo());
    g.play(usi("8c8d")).unwrap();
    assert_eq!(g.len(), 2);
    assert_eq!(g.to_usi_position(), "position startpos moves 7g7f 8c8d");
}

#[test]
fn repetition() {
    let mut g = Game::default();
    for _ in 0..3 {
        for m in ["5i5h", "5a5b", "5h5i", "5b5a"] {
            g.play(usi(m)).unwrap();
        }
    }
    assert_eq!(g.result(), Some(GameResult::Repetition));
}

#[test]
fn chat_text_contents() {
    let mut g = Game::default();
    g.play(usi("7g7f")).unwrap();
    let t = chat_text(&g, Color::White);
    assert!(t.contains("直前の手: ▲７六歩(77)"), "{t}");
    assert!(t.contains("SFEN: sfen lnsgkgsnl/1r5b1/ppppppppp/9/9/2P6/PP1PPPPPP/1B5R1/LNSGKGSNL w - 2"), "{t}");
    assert!(t.contains("指し手: "), "{t}");
    assert!(t.contains("合法手(USI): "), "{t}");
    let t = chat_text(&g, Color::Black);
    assert!(t.contains("まだ指さずに相談"), "{t}");
}

#[test]
fn perft_complex_position() {
    // 持ち駒・成駒・打ち歩詰めが絡む、よく使われる検証局面
    let p = Position::from_sfen("l6nl/5+P1gk/2np1S3/p1p4Pp/3P2Sp1/1PPb2P1P/P5GS1/R8/LN4bKL w RGgsn5p 1").unwrap();
    assert_eq!(perft(&p, 1), 207);
    assert_eq!(perft(&p, 2), 28684);
}

#[test]
fn comments_from_reply_and_kif() {
    let mut g = Game::default();
    g.play(usi("7g7f")).unwrap();
    g.play_text("角道を開ける自然な手です。\n候補は 3c3d と 8c8d。\n\n**指し手:** 3c3d").unwrap();
    assert_eq!(g.comment(), "角道を開ける自然な手です。\n候補は 3c3d と 8c8d。");
    g.undo();
    assert_eq!(g.comment(), "");
    g.append_comment("相談の返答");
    let text = write_kif(&g, &KifHeader::default());
    g.redo();
    let text_all = write_kif(&g, &KifHeader::default());
    assert!(text.contains("   1 ７六歩(77)\n*相談の返答\n"), "{text}");
    let g2 = read_kif(&text_all).unwrap();
    assert_eq!(g2.comment_at(1), "相談の返答");
    assert_eq!(g2.comment_at(2), "角道を開ける自然な手です。\n候補は 3c3d と 8c8d。");
}
