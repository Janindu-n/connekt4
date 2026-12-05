use serde::{Deserialize, Serialize};

use crate::board::{Board, CellPos, Disc};
use crate::protocol::{
    ErrorCode, GameError, GameStatus, LastMove, PlayerPublic, RoomSnapshot, Scoreboard,
};
use crate::{CODE_ALPHABET, CODE_LEN};

pub const MAX_NAME_CHARS: usize = 16;

pub fn normalize_code(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(CODE_LEN);
    for ch in raw.chars() {
        if ch.is_whitespace() || ch == '-' {
            continue;
        }
        if !ch.is_ascii() {
            return None;
        }
        let upper = (ch as u8).to_ascii_uppercase();
        if !CODE_ALPHABET.contains(&upper) || out.len() >= CODE_LEN {
            return None;
        }
        out.push(upper as char);
    }

    if out.len() == CODE_LEN {
        Some(out)
    } else {
        None
    }
}

pub fn generate_code_from_bytes(bytes: [u8; CODE_LEN]) -> String {
    bytes
        .iter()
        .map(|&b| CODE_ALPHABET[(b as usize) % CODE_ALPHABET.len()] as char)
        .collect()
}

pub fn sanitize_name(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let truncated: String = collapsed.chars().take(MAX_NAME_CHARS).collect();
    let trimmed = truncated.trim_end();
    if trimmed.is_empty() {
        "Player".to_string()
    } else {
        trimmed.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSlot {
    pub token: String,
    pub name: String,
    pub connected: bool,
    pub wants_rematch: bool,
}

impl PlayerSlot {
    fn to_public(&self) -> PlayerPublic {
        PlayerPublic {
            name: self.name.clone(),
            connected: self.connected,
            wants_rematch: self.wants_rematch,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomState {
    pub created: bool,
    pub code: String,
    pub red: Option<PlayerSlot>,
    pub yellow: Option<PlayerSlot>,
    pub board: Board,
    pub turn: Disc,
    pub round_starter: Disc,
    pub round: u32,
    pub move_count: u8,
    pub last_move: Option<LastMove>,
    pub winning_cells: Vec<CellPos>,
    pub status: GameStatus,
    pub scores: Scoreboard,
    pub closed_by: Option<String>,
    pub last_activity_ms: u64,
    pub next_conn_id: u64,
}

impl Default for RoomState {
    fn default() -> Self {
        Self {
            created: false,
            code: String::new(),
            red: None,
            yellow: None,
            board: Board::new(),
            turn: Disc::Red,
            round_starter: Disc::Red,
            round: 0,
            move_count: 0,
            last_move: None,
            winning_cells: Vec::new(),
            status: GameStatus::Waiting,
            scores: Scoreboard::default(),
            closed_by: None,
            last_activity_ms: 0,
            next_conn_id: 1,
        }
    }
}

impl RoomState {
    pub fn create(code: String, now_ms: u64) -> Self {
        Self {
            created: true,
            code,
            last_activity_ms: now_ms,
            ..Self::default()
        }
    }

    pub fn is_joinable(&self, token: Option<&str>) -> bool {
        if !self.created || self.status == GameStatus::Closed {
            return false;
        }
        if let Some(tok) = token {
            if !tok.is_empty() && self.seat_for_token(tok).is_some() {
                return true;
            }
        }
        self.red.is_none() || self.yellow.is_none()
    }

    pub fn join_or_reconnect(
        &mut self,
        token: &str,
        name: &str,
        now_ms: u64,
    ) -> Result<Disc, GameError> {
        if !self.created {
            return Err(GameError::new(
                ErrorCode::RoomNotFound,
                "Room does not exist",
            ));
        }
        if self.status == GameStatus::Closed {
            return Err(GameError::new(
                ErrorCode::SessionClosed,
                "Session has been closed",
            ));
        }

        if let Some(seat) = self.seat_for_token(token) {
            let slot = self.slot_mut(seat).expect("seat matched token");
            slot.connected = true;
            if !name.trim().is_empty() {
                slot.name = sanitize_name(name);
            }
            self.last_activity_ms = now_ms;
            return Ok(seat);
        }

        let sanitized_name = sanitize_name(name);

        if self.red.is_none() {
            self.red = Some(PlayerSlot {
                token: token.to_string(),
                name: sanitized_name,
                connected: true,
                wants_rematch: false,
            });
            self.last_activity_ms = now_ms;
            return Ok(Disc::Red);
        }

        if self.yellow.is_none() {
            self.yellow = Some(PlayerSlot {
                token: token.to_string(),
                name: sanitized_name,
                connected: true,
                wants_rematch: false,
            });
            if self.status == GameStatus::Waiting {
                self.status = GameStatus::Playing;
                self.turn = Disc::Red;
                self.round_starter = Disc::Red;
                self.round = 1;
            }
            self.last_activity_ms = now_ms;
            return Ok(Disc::Yellow);
        }

        Err(GameError::new(ErrorCode::RoomFull, "Room is already full"))
    }

    pub fn set_connected(&mut self, seat: Disc, connected: bool, now_ms: u64) {
        if let Some(slot) = self.slot_mut(seat) {
            slot.connected = connected;
            self.last_activity_ms = now_ms;
        }
    }

    pub fn apply_drop(
        &mut self,
        seat: Disc,
        col: u8,
        expected_move_count: Option<u8>,
        now_ms: u64,
    ) -> Result<(), GameError> {
        if self.status != GameStatus::Playing {
            return Err(GameError::new(
                ErrorCode::GameNotActive,
                "Game is not currently active",
            ));
        }

        if seat != self.turn {
            return Err(GameError::new(
                ErrorCode::NotYourTurn,
                "It is not your turn",
            ));
        }

        if let Some(expected) = expected_move_count {
            if expected != self.move_count {
                return Err(GameError::new(
                    ErrorCode::StaleMove,
                    format!(
                        "Move count mismatch: expected {expected}, actual {}",
                        self.move_count
                    ),
                ));
            }
        }

        let drop_res = self.board.drop_disc(col as usize, seat)?;

        self.move_count = self.move_count.saturating_add(1);
        self.last_move = Some(LastMove {
            row: drop_res.row,
            col,
            disc: seat,
        });
        self.last_activity_ms = now_ms;

        if !drop_res.winning_cells.is_empty() {
            self.winning_cells = drop_res.winning_cells;
            self.status = GameStatus::Won { winner: seat };
            match seat {
                Disc::Red => self.scores.red += 1,
                Disc::Yellow => self.scores.yellow += 1,
            }
        } else if drop_res.is_draw {
            self.winning_cells.clear();
            self.status = GameStatus::Draw;
            self.scores.draws += 1;
        } else {
            self.winning_cells.clear();
            self.turn = seat.other();
        }

        Ok(())
    }

    pub fn request_rematch(&mut self, seat: Disc, now_ms: u64) -> Result<(), GameError> {
        if !matches!(self.status, GameStatus::Won { .. } | GameStatus::Draw) {
            return Err(GameError::new(
                ErrorCode::GameNotActive,
                "Rematch can only be requested after a finished round",
            ));
        }

        if let Some(slot) = self.slot_mut(seat) {
            slot.wants_rematch = true;
        }
        self.last_activity_ms = now_ms;

        let both_want = self.red.as_ref().is_some_and(|p| p.wants_rematch)
            && self.yellow.as_ref().is_some_and(|p| p.wants_rematch);

        if both_want {
            self.board = Board::new();
            self.move_count = 0;
            self.last_move = None;
            self.winning_cells.clear();
            if let Some(p) = self.red.as_mut() {
                p.wants_rematch = false;
            }
            if let Some(p) = self.yellow.as_mut() {
                p.wants_rematch = false;
            }
            self.round_starter = self.round_starter.other();
            self.turn = self.round_starter;
            self.round += 1;
            self.status = GameStatus::Playing;
        }

        Ok(())
    }

    pub fn leave_session(&mut self, seat: Disc, now_ms: u64) {
        let player_name = self.slot(seat).map(|s| s.name.clone()).unwrap_or_else(|| {
            match seat {
                Disc::Red => "Red",
                Disc::Yellow => "Yellow",
            }
            .to_string()
        });

        if let Some(slot) = self.slot_mut(seat) {
            slot.connected = false;
            slot.wants_rematch = false;
        }

        if self.status != GameStatus::Closed {
            self.status = GameStatus::Closed;
            self.closed_by = Some(player_name);
        }
        self.last_activity_ms = now_ms;
    }

    pub fn snapshot(&self, you: Disc) -> RoomSnapshot {
        RoomSnapshot {
            code: self.code.clone(),
            you,
            red: self.red.as_ref().map(PlayerSlot::to_public),
            yellow: self.yellow.as_ref().map(PlayerSlot::to_public),
            board: self.board.0,
            turn: self.turn,
            round: self.round,
            move_count: self.move_count,
            last_move: self.last_move,
            winning_cells: self.winning_cells.clone(),
            status: self.status,
            scores: self.scores,
            closed_by: self.closed_by.clone(),
        }
    }

    pub fn seat_for_token(&self, token: &str) -> Option<Disc> {
        if self.red.as_ref().is_some_and(|p| p.token == token) {
            Some(Disc::Red)
        } else if self.yellow.as_ref().is_some_and(|p| p.token == token) {
            Some(Disc::Yellow)
        } else {
            None
        }
    }

    pub fn allocate_conn_id(&mut self) -> u64 {
        let id = self.next_conn_id;
        self.next_conn_id += 1;
        id
    }

    fn slot(&self, seat: Disc) -> Option<&PlayerSlot> {
        match seat {
            Disc::Red => self.red.as_ref(),
            Disc::Yellow => self.yellow.as_ref(),
        }
    }

    fn slot_mut(&mut self, seat: Disc) -> Option<&mut PlayerSlot> {
        match seat {
            Disc::Red => self.red.as_mut(),
            Disc::Yellow => self.yellow.as_mut(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_normalization_and_generation() {
        assert_eq!(normalize_code("ab3-4xy"), Some("AB34XY".to_string()));
        assert_eq!(normalize_code("  23 45-67 "), Some("234567".to_string()));
        assert_eq!(normalize_code("99zz22"), Some("99ZZ22".to_string()));

        // Reject wrong length
        assert_eq!(normalize_code("23456"), None);
        assert_eq!(normalize_code("2345678"), None);
        assert_eq!(normalize_code(""), None);

        // Reject ambiguous characters (0, 1, I, O) and non-ASCII
        assert_eq!(normalize_code("034567"), None);
        assert_eq!(normalize_code("134567"), None);
        assert_eq!(normalize_code("I34567"), None);
        assert_eq!(normalize_code("i34567"), None);
        assert_eq!(normalize_code("O34567"), None);
        assert_eq!(normalize_code("o34567"), None);
        assert_eq!(normalize_code("ß34567"), None);

        let code = generate_code_from_bytes([0, 31, 32, 63, 255, 5]);
        assert_eq!(code, "2Z2ZZ7");
        assert_eq!(normalize_code(&code), Some(code));
    }

    #[test]
    fn name_sanitization_handles_whitespace_unicode_and_fallback() {
        assert_eq!(sanitize_name("  Alice   Bob  "), "Alice Bob");
        assert_eq!(sanitize_name("   \t\n "), "Player");
        assert_eq!(sanitize_name(""), "Player");
        assert_eq!(sanitize_name("12345678901234567890"), "1234567890123456");

        // Multi-byte UTF-8 characters (18 emojis -> truncated safely to 16 chars)
        let emojis = "😀".repeat(18);
        let sanitized = sanitize_name(&emojis);
        assert_eq!(sanitized.chars().count(), 16);
        assert_eq!(sanitized, "😀".repeat(16));
    }

    #[test]
    fn uncreated_room_rejects_join_and_not_joinable() {
        let mut room = RoomState::default();
        assert!(!room.is_joinable(None));
        assert!(!room.is_joinable(Some("tok")));
        let err = room.join_or_reconnect("tok", "Alice", 100).unwrap_err();
        assert_eq!(err.code, ErrorCode::RoomNotFound);
    }

    #[test]
    fn room_join_full_and_reconnect_seat_reclaim() {
        let mut room = RoomState::create("ABC234".to_string(), 1000);
        assert!(room.is_joinable(None));

        let s1 = room.join_or_reconnect("tok1", "  Alice ", 1001).unwrap();
        assert_eq!(s1, Disc::Red);
        assert_eq!(room.status, GameStatus::Waiting);
        assert!(room.is_joinable(None));

        let s2 = room.join_or_reconnect("tok2", "", 1002).unwrap();
        assert_eq!(s2, Disc::Yellow);
        assert_eq!(room.status, GameStatus::Playing);
        assert_eq!(room.turn, Disc::Red);
        assert_eq!(room.round_starter, Disc::Red);
        assert_eq!(room.round, 1);
        assert_eq!(room.yellow.as_ref().unwrap().name, "Player");

        // Room is full for strangers, still joinable for returning tokens
        assert!(!room.is_joinable(None));
        assert!(!room.is_joinable(Some("stranger")));
        assert!(room.is_joinable(Some("tok1")));
        assert!(room.is_joinable(Some("tok2")));

        let err = room.join_or_reconnect("tok3", "Bob", 1003).unwrap_err();
        assert_eq!(err.code, ErrorCode::RoomFull);

        // Disconnect Red and reconnect with empty name -> keeps "Alice"
        room.set_connected(Disc::Red, false, 1004);
        assert!(!room.red.as_ref().unwrap().connected);

        let reclaimed = room.join_or_reconnect("tok1", "   ", 1005).unwrap();
        assert_eq!(reclaimed, Disc::Red);
        assert!(room.red.as_ref().unwrap().connected);
        assert_eq!(room.red.as_ref().unwrap().name, "Alice");

        // Reconnect Yellow with new non-empty name -> updates name
        let reclaimed_y = room.join_or_reconnect("tok2", "  Bob  ", 1006).unwrap();
        assert_eq!(reclaimed_y, Disc::Yellow);
        assert_eq!(room.yellow.as_ref().unwrap().name, "Bob");
    }

    #[test]
    fn drop_validation_turn_and_stale_move_checks() {
        let mut room = RoomState::create("ABC234".to_string(), 1000);
        room.join_or_reconnect("tok1", "Alice", 1001).unwrap();

        // Game not started yet (Waiting)
        let err = room.apply_drop(Disc::Red, 0, None, 1002).unwrap_err();
        assert_eq!(err.code, ErrorCode::GameNotActive);

        room.join_or_reconnect("tok2", "Bob", 1003).unwrap();

        // Out of turn
        let err = room.apply_drop(Disc::Yellow, 0, Some(0), 1004).unwrap_err();
        assert_eq!(err.code, ErrorCode::NotYourTurn);

        // Stale move count
        let err = room.apply_drop(Disc::Red, 0, Some(1), 1005).unwrap_err();
        assert_eq!(err.code, ErrorCode::StaleMove);

        // Invalid column doesn't consume turn or increment move_count
        let err = room.apply_drop(Disc::Red, 7, Some(0), 1006).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidColumn);
        assert_eq!(room.move_count, 0);
        assert_eq!(room.turn, Disc::Red);

        // Valid drop
        room.apply_drop(Disc::Red, 3, Some(0), 1007).unwrap();
        assert_eq!(room.move_count, 1);
        assert_eq!(room.turn, Disc::Yellow);
        assert_eq!(
            room.last_move,
            Some(LastMove {
                row: 5,
                col: 3,
                disc: Disc::Red,
            })
        );
    }

    #[test]
    fn win_rematch_alternating_starter_and_scores_preserved() {
        let mut room = RoomState::create("XYZ789".to_string(), 100);
        room.join_or_reconnect("r", "RedP", 101).unwrap();
        room.join_or_reconnect("y", "YelP", 102).unwrap();

        // Cannot request rematch during active game
        assert_eq!(
            room.request_rematch(Disc::Red, 103).unwrap_err().code,
            ErrorCode::GameNotActive
        );

        // Red wins round 1 vertically in col 0
        for turn_idx in 0..3 {
            room.apply_drop(Disc::Red, 0, Some(turn_idx * 2), 110)
                .unwrap();
            room.apply_drop(Disc::Yellow, 1, Some(turn_idx * 2 + 1), 111)
                .unwrap();
        }
        room.apply_drop(Disc::Red, 0, Some(6), 112).unwrap();

        assert_eq!(room.status, GameStatus::Won { winner: Disc::Red });
        assert_eq!(room.scores.red, 1);
        assert_eq!(room.scores.yellow, 0);
        assert_eq!(room.scores.draws, 0);
        assert_eq!(room.winning_cells.len(), 4);

        // No moves allowed after win
        assert_eq!(
            room.apply_drop(Disc::Yellow, 2, None, 113)
                .unwrap_err()
                .code,
            ErrorCode::GameNotActive
        );

        // Rematch: first player requests
        room.request_rematch(Disc::Red, 120).unwrap();
        assert!(room.red.as_ref().unwrap().wants_rematch);
        assert!(!room.yellow.as_ref().unwrap().wants_rematch);
        assert_eq!(room.status, GameStatus::Won { winner: Disc::Red });

        // Second player requests -> round 2 starts with Yellow!
        room.request_rematch(Disc::Yellow, 121).unwrap();
        assert_eq!(room.status, GameStatus::Playing);
        assert_eq!(room.round, 2);
        assert_eq!(room.round_starter, Disc::Yellow);
        assert_eq!(room.turn, Disc::Yellow);
        assert_eq!(room.move_count, 0);
        assert_eq!(room.last_move, None);
        assert!(room.winning_cells.is_empty());
        assert!(!room.red.as_ref().unwrap().wants_rematch);
        assert!(!room.yellow.as_ref().unwrap().wants_rematch);
        assert_eq!(room.scores.red, 1);

        // Yellow wins round 2
        for turn_idx in 0..3 {
            room.apply_drop(Disc::Yellow, 2, Some(turn_idx * 2), 130)
                .unwrap();
            room.apply_drop(Disc::Red, 3, Some(turn_idx * 2 + 1), 131)
                .unwrap();
        }
        room.apply_drop(Disc::Yellow, 2, Some(6), 132).unwrap();
        assert_eq!(room.status, GameStatus::Won { winner: Disc::Yellow });
        assert_eq!(room.scores.red, 1);
        assert_eq!(room.scores.yellow, 1);

        // Rematch round 3 starts with Red again
        room.request_rematch(Disc::Yellow, 140).unwrap();
        room.request_rematch(Disc::Red, 141).unwrap();
        assert_eq!(room.round, 3);
        assert_eq!(room.round_starter, Disc::Red);
        assert_eq!(room.turn, Disc::Red);
        assert_eq!(room.scores.red, 1);
        assert_eq!(room.scores.yellow, 1);
    }

    #[test]
    fn leave_session_closes_room_and_blocks_rejoin() {
        let mut room = RoomState::create("CLOSE2".to_string(), 100);
        room.join_or_reconnect("r", "Alice", 101).unwrap();
        room.join_or_reconnect("y", "Bob", 102).unwrap();

        room.leave_session(Disc::Red, 103);
        assert_eq!(room.status, GameStatus::Closed);
        assert_eq!(room.closed_by.as_deref(), Some("Alice"));
        assert!(!room.red.as_ref().unwrap().connected);
        assert!(!room.is_joinable(Some("r")));
        assert!(!room.is_joinable(Some("y")));

        // Subsequent leave doesn't overwrite original closed_by
        room.leave_session(Disc::Yellow, 104);
        assert_eq!(room.closed_by.as_deref(), Some("Alice"));

        // Reconnect rejected with SessionClosed
        let err = room.join_or_reconnect("r", "Alice", 105).unwrap_err();
        assert_eq!(err.code, ErrorCode::SessionClosed);

        let snap = room.snapshot(Disc::Yellow);
        assert_eq!(snap.you, Disc::Yellow);
        assert_eq!(snap.closed_by.as_deref(), Some("Alice"));
        assert_eq!(snap.status, GameStatus::Closed);
    }
}
