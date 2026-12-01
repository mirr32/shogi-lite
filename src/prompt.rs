//! チャット(claude.ai)に貼り付ける局面テキストを作る

use crate::game::Game;
use crate::types::*;

/// 局面テキストを作る。`claude` は Claude が持つ側。
///
/// Claude の手番なら指し手を求め、ユーザーの手番なら相談(感想と候補手)だけを求める。
pub fn chat_text(game: &Game, claude: Color) -> String {
    let pos = game.position();
    let side = pos.side_to_move();
    let n = game.cursor();
    let mut s = String::new();

    s.push_str(&format!("【局面】{}手目まで(次は{}{}の番)\n", n, side.mark(), side.name_ja()));
    if n > 0 {
        let list = game.move_list_ja();
        s.push_str(&format!("直前の手: {}\n", list[n - 1]));
        let from = n.saturating_sub(10);
        if from > 0 {
            s.push_str(&format!("最近の手順({}手目から): {}\n", from + 1, list[from..n].join(" ")));
        } else {
            s.push_str(&format!("これまでの手順: {}\n", list[..n].join(" ")));
        }
    }
    if pos.in_check() {
        s.push_str(&format!("{}は王手されています。\n", side.name_ja()));
    }
    s.push('\n');
    s.push_str(&pos.to_bod());
    s.push_str(&format!("SFEN: sfen {}\n", pos.to_sfen()));
    s.push('\n');

    if let Some(r) = game.result() {
        s.push_str(&format!("対局は終わりました({})。一局を振り返って、良かった手と悪かった手を教えてください。\n", r.describe()));
        return s;
    }

    let me = claude.flip();
    if side == claude {
        let legal: Vec<String> = pos.legal_moves().iter().map(|m| m.to_usi()).collect();
        s.push_str(&format!(
            "あなたは{}{}を持っています。上の局面図と SFEN が正しい局面です。\n",
            claude.mark(),
            claude.name_ja()
        ));
        s.push_str("次の形で、全体を 200 字程度に収めてください。\n");
        if n > 0 {
            s.push_str("・直前の私の手への感想(1〜2 文)\n");
        }
        s.push_str("・候補手は 2 つまで、狙いをそれぞれ 1 文で\n");
        s.push_str("・最後の行に「指し手: 」に続けて USI 形式で1手だけ書いてください(例: 指し手: 3c3d / 打つ手 P*5e / 成る手 8h2b+)\n");
        s.push_str(&format!("合法手(USI): {}\n", legal.join(" ")));
    } else {
        s.push_str(&format!(
            "私({}{})の番です。上の局面図と SFEN が正しい局面です。まだ指さずに相談させてください。\n",
            me.mark(),
            me.name_ja()
        ));
        s.push_str("局面の評価(1〜2 文)と、私の候補手 2 つまで(狙いをそれぞれ 1 文)を、全体 200 字程度で教えてください。この返答では「指し手: 」の行は書かないでください。\n");
    }
    s
}

/// 対局開始時に最初に送る説明文
pub fn intro_text(claude: Color) -> String {
    format!(
        "これから将棋(平手)を指導対局のように指しましょう。あなたは{}{}、私は{}{}です。\n\
         毎回、私が将棋アプリから局面(局面図と SFEN)を貼ります。局面は会話の記憶ではなく、必ず貼られた局面図と SFEN を正としてください。\n\
         あなたの番では、私の手への感想と候補手の狙いを短く話してから、最後の行に「指し手: 7g7f」のように USI 形式で1手だけ書いてください。\n\
         私の番では、指さずに相談に乗ってください。\n\
         コメントは将棋盤アプリの小さな欄に表示するので、毎回 200 字程度に収め、見出しや長い箇条書きは使わないでください。\n",
        claude.mark(),
        claude.name_ja(),
        claude.flip().mark(),
        claude.flip().name_ja()
    )
}
