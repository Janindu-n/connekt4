use serde::{Deserialize, Serialize};

use crate::board::{CellPos, Disc};
use crate::protocol::{ErrorCode, GameError};

pub const OTHELLO_SIZE: usize = 8;

const DIRECTIONS: [(isize, isize); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscCounts {
    pub red: u8,
    pub yellow: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OthelloBoard(pub [[Option<Disc>; OTHELLO_SIZE]; OTHELLO_SIZE]);

impl Default for OthelloBoard {
    fn default() -> Self {
        Self::initial()
    }
}

impl OthelloBoard {
    pub fn initial() -> Self {
        let mut grid = [[None; OTHELLO_SIZE]; OTHELLO_SIZE];
        grid[3][3] = Some(Disc::Yellow);
        grid[3][4] = Some(Disc::Red);
        grid[4][3] = Some(Disc::Red);
        grid[4][4] = Some(Disc::Yellow);
        Self(grid)
    }

    pub fn flipped_for_move(&self, row: usize, col: usize, disc: Disc) -> Vec<CellPos> {
        if row >= OTHELLO_SIZE || col >= OTHELLO_SIZE || self.0[row][col].is_some() {
            return Vec::new();
        }

        let opponent = disc.other();
        let mut flipped = Vec::new();

        for (dr, dc) in DIRECTIONS {
            let mut ray = Vec::new();
            let mut step = 1isize;
            loop {
                let nr = row as isize + dr * step;
                let nc = col as isize + dc * step;
                if nr < 0 || nr >= OTHELLO_SIZE as isize || nc < 0 || nc >= OTHELLO_SIZE as isize {
                    break;
                }
                match self.0[nr as usize][nc as usize] {
                    Some(cell_disc) if cell_disc == opponent => {
                        ray.push(CellPos {
                            row: nr as u8,
                            col: nc as u8,
                        });
                        step += 1;
                    }
                    Some(cell_disc) if cell_disc == disc => {
                        if !ray.is_empty() {
                            flipped.extend(ray);
                        }
                        break;
                    }
                    _ => break,
                }
            }
        }

        flipped.sort_by_key(|c| {
            let dist = row.abs_diff(c.row as usize).max(col.abs_diff(c.col as usize));
            (dist, c.row, c.col)
        });
        flipped.dedup();
        flipped
    }

    pub fn legal_moves(&self, disc: Disc) -> Vec<CellPos> {
        let mut moves = Vec::new();
        for row in 0..OTHELLO_SIZE {
            for col in 0..OTHELLO_SIZE {
                if !self.flipped_for_move(row, col, disc).is_empty() {
                    moves.push(CellPos {
                        row: row as u8,
                        col: col as u8,
                    });
                }
            }
        }
        moves
    }

    pub fn place_disc(
        &mut self,
        row: usize,
        col: usize,
        disc: Disc,
    ) -> Result<Vec<CellPos>, GameError> {
        if row >= OTHELLO_SIZE || col >= OTHELLO_SIZE {
            return Err(GameError::new(
                ErrorCode::InvalidMove,
                format!("Cell ({row}, {col}) is out of bounds"),
            ));
        }

        if self.0[row][col].is_some() {
            return Err(GameError::new(
                ErrorCode::InvalidMove,
                format!("Cell ({row}, {col}) is already occupied"),
            ));
        }

        let flipped = self.flipped_for_move(row, col, disc);
        if flipped.is_empty() {
            return Err(GameError::new(
                ErrorCode::InvalidMove,
                format!("Move ({row}, {col}) does not flip any opponent discs"),
            ));
        }

        self.0[row][col] = Some(disc);
        for pos in &flipped {
            self.0[pos.row as usize][pos.col as usize] = Some(disc);
        }

        Ok(flipped)
    }

    pub fn counts(&self) -> DiscCounts {
        let mut red = 0u8;
        let mut yellow = 0u8;
        for row in &self.0 {
            for cell in row.iter().flatten() {
                match cell {
                    Disc::Red => red += 1,
                    Disc::Yellow => yellow += 1,
                }
            }
        }
        DiscCounts { red, yellow }
    }

    pub fn cells_for(&self, disc: Disc) -> Vec<CellPos> {
        let mut cells = Vec::new();
        for (row, cells_row) in self.0.iter().enumerate() {
            for (col, &cell) in cells_row.iter().enumerate() {
                if cell == Some(disc) {
                    cells.push(CellPos {
                        row: row as u8,
                        col: col as u8,
                    });
                }
            }
        }
        cells
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(row: u8, col: u8) -> CellPos {
        CellPos { row, col }
    }

    #[test]
    fn initial_layout_counts_and_legal_moves() {
        let board = OthelloBoard::default();
        assert_eq!(board, OthelloBoard::initial());

        assert_eq!(board.0[3][3], Some(Disc::Yellow));
        assert_eq!(board.0[3][4], Some(Disc::Red));
        assert_eq!(board.0[4][3], Some(Disc::Red));
        assert_eq!(board.0[4][4], Some(Disc::Yellow));

        assert_eq!(board.counts(), DiscCounts { red: 2, yellow: 2 });
        assert_eq!(board.cells_for(Disc::Red), vec![pos(3, 4), pos(4, 3)]);
        assert_eq!(board.cells_for(Disc::Yellow), vec![pos(3, 3), pos(4, 4)]);

        assert_eq!(
            board.legal_moves(Disc::Red),
            vec![pos(2, 3), pos(3, 2), pos(4, 5), pos(5, 4)]
        );
        assert_eq!(
            board.legal_moves(Disc::Yellow),
            vec![pos(2, 4), pos(3, 5), pos(4, 2), pos(5, 3)]
        );
    }

    #[test]
    fn flips_in_all_eight_directions_individually() {
        let anchor_offsets: [(isize, isize); 8] = [
            (-2, -2),
            (-2, 0),
            (-2, 2),
            (0, -2),
            (0, 2),
            (2, -2),
            (2, 0),
            (2, 2),
        ];

        for (dr, dc) in anchor_offsets {
            let mut board = OthelloBoard([[None; OTHELLO_SIZE]; OTHELLO_SIZE]);
            let mid_r = (3isize + dr / 2) as usize;
            let mid_c = (3isize + dc / 2) as usize;
            let end_r = (3isize + dr) as usize;
            let end_c = (3isize + dc) as usize;

            board.0[mid_r][mid_c] = Some(Disc::Yellow);
            board.0[end_r][end_c] = Some(Disc::Red);

            let flipped = board.place_disc(3, 3, Disc::Red).unwrap();
            assert_eq!(flipped, vec![pos(mid_r as u8, mid_c as u8)]);
            assert_eq!(board.0[3][3], Some(Disc::Red));
            assert_eq!(board.0[mid_r][mid_c], Some(Disc::Red));
            assert_eq!(board.0[end_r][end_c], Some(Disc::Red));
            assert_eq!(board.counts(), DiscCounts { red: 3, yellow: 0 });
        }
    }

    #[test]
    fn multi_direction_simultaneous_flip_and_chebyshev_distance_order() {
        let mut board = OthelloBoard([[None; OTHELLO_SIZE]; OTHELLO_SIZE]);
        // Center move at (3, 3) for Red:
        // Ray up (-1, 0): (2,3)=Y, (1,3)=R (dist 1)
        board.0[2][3] = Some(Disc::Yellow);
        board.0[1][3] = Some(Disc::Red);

        // Ray right (0, 1): (3,4)=Y, (3,5)=Y, (3,6)=R (dists 1, 2)
        board.0[3][4] = Some(Disc::Yellow);
        board.0[3][5] = Some(Disc::Yellow);
        board.0[3][6] = Some(Disc::Red);

        // Ray down-right (1, 1): (4,4)=Y, (5,5)=Y, (6,6)=Y, (7,7)=R (dists 1, 2, 3)
        board.0[4][4] = Some(Disc::Yellow);
        board.0[5][5] = Some(Disc::Yellow);
        board.0[6][6] = Some(Disc::Yellow);
        board.0[7][7] = Some(Disc::Red);

        // Ray up-left (-1, -1): (2,2)=Y, (1,1)=Y, (0,0)=R (dists 1, 2)
        board.0[2][2] = Some(Disc::Yellow);
        board.0[1][1] = Some(Disc::Yellow);
        board.0[0][0] = Some(Disc::Red);

        // Unbracketed ray left (0, -1): (3,2)=Y, (3,1)=None -> must NOT flip
        board.0[3][2] = Some(Disc::Yellow);

        // Unbracketed ray down (1, 0): (4,3)=Y, (5,3)=Y (hits board edge with no Red) -> must NOT flip
        board.0[4][3] = Some(Disc::Yellow);
        board.0[5][3] = Some(Disc::Yellow);
        board.0[6][3] = Some(Disc::Yellow);
        board.0[7][3] = Some(Disc::Yellow);

        let flipped = board.place_disc(3, 3, Disc::Red).unwrap();
        assert_eq!(
            flipped,
            vec![
                // dist 1 in row-major order
                pos(2, 2),
                pos(2, 3),
                pos(3, 4),
                pos(4, 4),
                // dist 2 in row-major order
                pos(1, 1),
                pos(3, 5),
                pos(5, 5),
                // dist 3
                pos(6, 6),
            ]
        );

        // Unbracketed discs remain Yellow
        assert_eq!(board.0[3][2], Some(Disc::Yellow));
        assert_eq!(board.0[4][3], Some(Disc::Yellow));
        assert_eq!(board.0[7][3], Some(Disc::Yellow));

        // 4 initial Red anchors + 1 placed + 8 flipped = 13 Red; 5 unbracketed Yellow remain
        assert_eq!(board.counts(), DiscCounts { red: 13, yellow: 5 });
    }

    #[test]
    fn rejects_occupied_oob_and_zero_flip_moves() {
        let mut board = OthelloBoard::initial();
        let original = board.clone();

        // Out-of-bounds
        assert_eq!(
            board.place_disc(8, 0, Disc::Red).unwrap_err().code,
            ErrorCode::InvalidMove
        );
        assert_eq!(
            board.place_disc(0, 8, Disc::Yellow).unwrap_err().code,
            ErrorCode::InvalidMove
        );
        assert_eq!(
            board.place_disc(99, 99, Disc::Red).unwrap_err().code,
            ErrorCode::InvalidMove
        );
        assert!(board.flipped_for_move(8, 3, Disc::Red).is_empty());

        // Occupied
        assert_eq!(
            board.place_disc(3, 3, Disc::Red).unwrap_err().code,
            ErrorCode::InvalidMove
        );
        assert_eq!(
            board.place_disc(3, 4, Disc::Yellow).unwrap_err().code,
            ErrorCode::InvalidMove
        );
        assert!(board.flipped_for_move(3, 3, Disc::Red).is_empty());

        // Zero-flip empty cells
        assert_eq!(
            board.place_disc(0, 0, Disc::Red).unwrap_err().code,
            ErrorCode::InvalidMove
        );
        assert_eq!(
            board.place_disc(2, 4, Disc::Red).unwrap_err().code,
            ErrorCode::InvalidMove
        );
        assert_eq!(
            board.place_disc(2, 3, Disc::Yellow).unwrap_err().code,
            ErrorCode::InvalidMove
        );

        assert_eq!(board, original);
    }

    #[test]
    fn counts_and_cells_for_accuracy() {
        let mut board = OthelloBoard::initial();
        let flipped = board.place_disc(2, 3, Disc::Red).unwrap();
        assert_eq!(flipped, vec![pos(3, 3)]);
        assert_eq!(board.counts(), DiscCounts { red: 4, yellow: 1 });
        assert_eq!(
            board.cells_for(Disc::Red),
            vec![pos(2, 3), pos(3, 3), pos(3, 4), pos(4, 3)]
        );
        assert_eq!(board.cells_for(Disc::Yellow), vec![pos(4, 4)]);
    }
}
