use std::fmt;

use serde::{Deserialize, Serialize};

use crate::board::{CellPos, Disc};
use crate::othello::{DiscCounts, OTHELLO_SIZE};
use crate::{COLS, ROWS};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameKind {
    #[default]
    Connect4,
    Othello,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Drop {
        col: u8,
        #[serde(default)]
        expected_move_count: Option<u8>,
    },
    Place {
        row: u8,
        col: u8,
        #[serde(default)]
        expected_move_count: Option<u8>,
    },
    PlayAgain,
    Exit,
    Sync,
}

impl ClientMsg {
    pub fn from_json(raw: &str) -> Result<Self, GameError> {
        serde_json::from_str(raw)
            .map_err(|_| GameError::new(ErrorCode::InvalidMessage, "Invalid client message"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum ServerMsg {
    State { snapshot: RoomSnapshot },
    Error { code: ErrorCode, message: String },
}

impl ServerMsg {
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    RoomNotFound,
    RoomFull,
    SessionClosed,
    GameNotActive,
    NotYourTurn,
    InvalidColumn,
    ColumnFull,
    InvalidMove,
    WrongGame,
    StaleMove,
    InvalidMessage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameError {
    pub code: ErrorCode,
    pub message: String,
}

impl GameError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn into_server_msg(self) -> ServerMsg {
        ServerMsg::Error {
            code: self.code,
            message: self.message,
        }
    }
}

impl From<GameError> for ServerMsg {
    fn from(err: GameError) -> Self {
        err.into_server_msg()
    }
}

impl fmt::Display for GameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

impl std::error::Error for GameError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameStatus {
    Waiting,
    Playing,
    Won { winner: Disc },
    Draw,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerPublic {
    pub name: String,
    pub connected: bool,
    pub wants_rematch: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastMove {
    pub row: u8,
    pub col: u8,
    pub disc: Disc,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scoreboard {
    pub red: u32,
    pub yellow: u32,
    pub draws: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OthelloSnapshot {
    pub board: [[Option<Disc>; OTHELLO_SIZE]; OTHELLO_SIZE],
    pub valid_moves: Vec<CellPos>,
    pub last_flipped: Vec<CellPos>,
    pub counts: DiscCounts,
    pub passed_by: Option<Disc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSnapshot {
    pub code: String,
    pub you: Disc,
    pub red: Option<PlayerPublic>,
    pub yellow: Option<PlayerPublic>,
    #[serde(default)]
    pub game: GameKind,
    pub board: [[Option<Disc>; COLS]; ROWS],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub othello: Option<OthelloSnapshot>,
    pub turn: Disc,
    pub round: u32,
    pub move_count: u8,
    pub last_move: Option<LastMove>,
    pub winning_cells: Vec<CellPos>,
    pub status: GameStatus,
    pub scores: Scoreboard,
    pub closed_by: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::othello::OthelloBoard;

    #[test]
    fn client_msg_deserializes_with_and_without_expected_move_count() {
        let msg: ClientMsg = serde_json::from_str(r#"{"type":"drop","col":3}"#).unwrap();
        assert_eq!(
            msg,
            ClientMsg::Drop {
                col: 3,
                expected_move_count: None,
            }
        );

        let msg: ClientMsg =
            serde_json::from_str(r#"{"type":"drop","col":4,"expected_move_count":7}"#).unwrap();
        assert_eq!(
            msg,
            ClientMsg::Drop {
                col: 4,
                expected_move_count: Some(7),
            }
        );

        let place_no_count: ClientMsg =
            serde_json::from_str(r#"{"type":"place","row":2,"col":3}"#).unwrap();
        assert_eq!(
            place_no_count,
            ClientMsg::Place {
                row: 2,
                col: 3,
                expected_move_count: None,
            }
        );

        let place_with_count: ClientMsg =
            serde_json::from_str(r#"{"type":"place","row":4,"col":5,"expected_move_count":12}"#)
                .unwrap();
        assert_eq!(
            place_with_count,
            ClientMsg::Place {
                row: 4,
                col: 5,
                expected_move_count: Some(12),
            }
        );

        assert_eq!(
            serde_json::from_str::<ClientMsg>(r#"{"type":"play_again"}"#).unwrap(),
            ClientMsg::PlayAgain
        );
        assert_eq!(
            serde_json::from_str::<ClientMsg>(r#"{"type":"exit"}"#).unwrap(),
            ClientMsg::Exit
        );
        assert_eq!(
            serde_json::from_str::<ClientMsg>(r#"{"type":"sync"}"#).unwrap(),
            ClientMsg::Sync
        );
    }

    #[test]
    fn server_msg_and_status_serialize_snake_case() {
        let err_msg: ServerMsg =
            GameError::new(ErrorCode::StaleMove, "stale move").into_server_msg();
        let json = serde_json::to_value(&err_msg).unwrap();
        assert_eq!(json["type"], "error");
        assert_eq!(json["code"], "stale_move");
        assert_eq!(json["message"], "stale move");

        assert_eq!(
            serde_json::to_value(ErrorCode::InvalidMove).unwrap(),
            serde_json::json!("invalid_move")
        );
        assert_eq!(
            serde_json::to_value(ErrorCode::WrongGame).unwrap(),
            serde_json::json!("wrong_game")
        );

        assert_eq!(
            serde_json::to_value(GameStatus::Waiting).unwrap(),
            serde_json::json!("waiting")
        );
        assert_eq!(
            serde_json::to_value(GameStatus::Won { winner: Disc::Red }).unwrap(),
            serde_json::json!({"won": {"winner": "red"}})
        );
    }

    #[test]
    fn game_kind_and_othello_snapshot_serde() {
        assert_eq!(GameKind::default(), GameKind::Connect4);
        assert_eq!(
            serde_json::to_value(GameKind::Connect4).unwrap(),
            serde_json::json!("connect4")
        );
        assert_eq!(
            serde_json::to_value(GameKind::Othello).unwrap(),
            serde_json::json!("othello")
        );
        assert_eq!(
            serde_json::from_str::<GameKind>(r#""connect4""#).unwrap(),
            GameKind::Connect4
        );
        assert_eq!(
            serde_json::from_str::<GameKind>(r#""othello""#).unwrap(),
            GameKind::Othello
        );

        let board = OthelloBoard::initial();
        let othello_snap = OthelloSnapshot {
            board: board.0,
            valid_moves: board.legal_moves(Disc::Red),
            last_flipped: vec![CellPos { row: 3, col: 3 }],
            counts: board.counts(),
            passed_by: Some(Disc::Yellow),
        };
        let raw = serde_json::to_string(&othello_snap).unwrap();
        let back: OthelloSnapshot = serde_json::from_str(&raw).unwrap();
        assert_eq!(back, othello_snap);

        // Legacy Connect 4 snapshot without `game` or `othello` deserializes cleanly
        let legacy_json = serde_json::json!({
            "code": "ABC234",
            "you": "red",
            "red": null,
            "yellow": null,
            "board": crate::board::Board::new().0,
            "turn": "red",
            "round": 0,
            "move_count": 0,
            "last_move": null,
            "winning_cells": [],
            "status": "waiting",
            "scores": { "red": 0, "yellow": 0, "draws": 0 },
            "closed_by": null
        });
        let parsed: RoomSnapshot = serde_json::from_value(legacy_json).unwrap();
        assert_eq!(parsed.game, GameKind::Connect4);
        assert_eq!(parsed.othello, None);
        // Serializing Connect 4 snapshot omits `othello` when None
        let reserialized = serde_json::to_value(&parsed).unwrap();
        assert!(reserialized.get("othello").is_none());
        assert_eq!(reserialized["game"], "connect4");
    }
}
