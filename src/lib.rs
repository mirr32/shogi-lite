//! shogi-lite のルール層。GUI に依存しないので、どの OS でもテストできる。

pub mod game;
pub mod kif;
pub mod notation;
pub mod position;
pub mod prompt;
pub mod types;

pub use game::{Game, GameResult};
pub use position::{IllegalReason, Position, STARTPOS_SFEN};
pub use types::{Color, Move, Piece, PieceKind, Square};
