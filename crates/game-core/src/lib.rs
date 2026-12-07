pub mod board;
pub mod othello;
pub mod protocol;
pub mod room;

pub const COLS: usize = 7;
pub const ROWS: usize = 6;
pub const CODE_LEN: usize = 6;
pub const CODE_ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

pub use board::{Board, CellPos, Disc, DropResult};
pub use othello::{DiscCounts, OthelloBoard, OTHELLO_SIZE};
pub use protocol::{
    ClientMsg, ErrorCode, GameError, GameKind, GameStatus, LastMove, OthelloSnapshot,
    PlayerPublic, RoomSnapshot, Scoreboard, ServerMsg,
};
pub use room::{generate_code_from_bytes, normalize_code, sanitize_name, PlayerSlot, RoomState};
