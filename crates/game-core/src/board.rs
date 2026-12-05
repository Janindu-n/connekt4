use serde::{Deserialize, Serialize};

use crate::protocol::{ErrorCode, GameError};
use crate::{COLS, ROWS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disc {
    Red,
    Yellow,
}

impl Disc {
    pub const fn other(self) -> Self {
        match self {
            Self::Red => Self::Yellow,
            Self::Yellow => Self::Red,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CellPos {
    pub row: u8,
    pub col: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board(pub [[Option<Disc>; COLS]; ROWS]);

impl Default for Board {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropResult {
    pub row: u8,
    pub winning_cells: Vec<CellPos>,
    pub is_draw: bool,
}

impl Board {
    pub const fn new() -> Self {
        Self([[None; COLS]; ROWS])
    }

    pub fn cells(&self) -> &[[Option<Disc>; COLS]; ROWS] {
        &self.0
    }

    pub fn get(&self, row: usize, col: usize) -> Option<Disc> {
        self.0.get(row).and_then(|r| r.get(col)).copied().flatten()
    }

    pub fn is_full(&self) -> bool {
        self.0[0].iter().all(Option::is_some)
    }

    pub fn drop_disc(&mut self, col: usize, disc: Disc) -> Result<DropResult, GameError> {
        if col >= COLS {
            return Err(GameError::new(
                ErrorCode::InvalidColumn,
                format!("Column {col} is out of bounds"),
            ));
        }

        let target_row = (0..ROWS).rev().find(|&r| self.0[r][col].is_none());
        let row = match target_row {
            Some(r) => r,
            None => {
                return Err(GameError::new(
                    ErrorCode::ColumnFull,
                    format!("Column {col} is full"),
                ));
            }
        };

        self.0[row][col] = Some(disc);

        let winning_cells = self.find_winning_cells(row, col, disc);
        let is_draw = winning_cells.is_empty() && self.is_full();

        Ok(DropResult {
            row: row as u8,
            winning_cells,
            is_draw,
        })
    }

    fn find_winning_cells(&self, row: usize, col: usize, disc: Disc) -> Vec<CellPos> {
        const AXES: [(isize, isize); 4] = [(0, 1), (1, 0), (1, 1), (1, -1)];
        let mut winning_cells = Vec::new();

        for (dr, dc) in AXES {
            let mut line = vec![CellPos {
                row: row as u8,
                col: col as u8,
            }];

            for dir in [-1isize, 1isize] {
                let mut step = 1isize;
                loop {
                    let nr = row as isize + dr * dir * step;
                    let nc = col as isize + dc * dir * step;
                    if nr < 0 || nr >= ROWS as isize || nc < 0 || nc >= COLS as isize {
                        break;
                    }
                    if self.0[nr as usize][nc as usize] == Some(disc) {
                        line.push(CellPos {
                            row: nr as u8,
                            col: nc as u8,
                        });
                        step += 1;
                    } else {
                        break;
                    }
                }
            }

            if line.len() >= 4 {
                winning_cells.extend(line);
            }
        }

        winning_cells.sort_unstable();
        winning_cells.dedup();
        winning_cells
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(row: u8, col: u8) -> CellPos {
        CellPos { row, col }
    }

    #[test]
    fn disc_other_and_serde() {
        assert_eq!(Disc::Red.other(), Disc::Yellow);
        assert_eq!(Disc::Yellow.other(), Disc::Red);
        assert_eq!(serde_json::to_string(&Disc::Red).unwrap(), "\"red\"");
        assert_eq!(serde_json::to_string(&Disc::Yellow).unwrap(), "\"yellow\"");
    }

    #[test]
    fn drop_stacks_bottom_to_top_and_rejects_full_or_invalid() {
        let mut board = Board::new();
        for expected_row in (0..ROWS).rev() {
            let res = board.drop_disc(0, Disc::Red).unwrap();
            assert_eq!(res.row, expected_row as u8);
        }

        let err = board.drop_disc(0, Disc::Yellow).unwrap_err();
        assert_eq!(err.code, ErrorCode::ColumnFull);

        let err = board.drop_disc(COLS, Disc::Red).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidColumn);
        let err = board.drop_disc(99, Disc::Yellow).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidColumn);
    }

    #[test]
    fn horizontal_win_bottom_and_right_edge() {
        let mut board = Board::new();
        for c in 3..6 {
            let res = board.drop_disc(c, Disc::Red).unwrap();
            assert!(res.winning_cells.is_empty());
        }
        let res = board.drop_disc(6, Disc::Red).unwrap();
        assert_eq!(res.row, 5);
        assert!(!res.is_draw);
        assert_eq!(
            res.winning_cells,
            vec![pos(5, 3), pos(5, 4), pos(5, 5), pos(5, 6)]
        );
    }

    #[test]
    fn vertical_win() {
        let mut board = Board::new();
        board.drop_disc(6, Disc::Yellow).unwrap();
        board.drop_disc(6, Disc::Red).unwrap();
        board.drop_disc(6, Disc::Red).unwrap();
        board.drop_disc(6, Disc::Red).unwrap();
        let res = board.drop_disc(6, Disc::Red).unwrap();
        assert_eq!(res.row, 1);
        assert_eq!(
            res.winning_cells,
            vec![pos(1, 6), pos(2, 6), pos(3, 6), pos(4, 6)]
        );
    }

    #[test]
    fn main_diagonal_win_from_top_left_corner() {
        // Connect (0,0), (1,1), (2,2), (3,3) for Red
        let mut board = Board::new();
        // col 0: 5 yellows, 1 red at row 0
        for _ in 0..5 {
            board.drop_disc(0, Disc::Yellow).unwrap();
        }
        // col 1: 4 yellows, 1 red at row 1
        for _ in 0..4 {
            board.drop_disc(1, Disc::Yellow).unwrap();
        }
        board.drop_disc(1, Disc::Red).unwrap();
        // col 2: 3 yellows, 1 red at row 2
        for _ in 0..3 {
            board.drop_disc(2, Disc::Yellow).unwrap();
        }
        board.drop_disc(2, Disc::Red).unwrap();
        // col 3: 2 yellows, 1 red at row 3
        for _ in 0..2 {
            board.drop_disc(3, Disc::Yellow).unwrap();
        }
        board.drop_disc(3, Disc::Red).unwrap();

        let res = board.drop_disc(0, Disc::Red).unwrap();
        assert_eq!(res.row, 0);
        assert_eq!(
            res.winning_cells,
            vec![pos(0, 0), pos(1, 1), pos(2, 2), pos(3, 3)]
        );
    }

    #[test]
    fn anti_diagonal_win_bottom_left_corner() {
        // Connect (5,0), (4,1), (3,2), (2,3) for Yellow
        let mut board = Board::new();
        board.drop_disc(0, Disc::Yellow).unwrap(); // (5,0)

        board.drop_disc(1, Disc::Red).unwrap();
        board.drop_disc(1, Disc::Yellow).unwrap(); // (4,1)

        board.drop_disc(2, Disc::Red).unwrap();
        board.drop_disc(2, Disc::Red).unwrap();
        board.drop_disc(2, Disc::Yellow).unwrap(); // (3,2)

        board.drop_disc(3, Disc::Red).unwrap();
        board.drop_disc(3, Disc::Red).unwrap();
        board.drop_disc(3, Disc::Red).unwrap();
        let res = board.drop_disc(3, Disc::Yellow).unwrap(); // (2,3)

        assert_eq!(
            res.winning_cells,
            vec![pos(2, 3), pos(3, 2), pos(4, 1), pos(5, 0)]
        );
    }

    #[test]
    fn five_six_and_seven_in_a_row_return_all_contiguous_cells() {
        // 7-in-a-row horizontal by dropping center last
        let mut board = Board::new();
        for c in [0, 1, 2, 4, 5, 6] {
            let res = board.drop_disc(c, Disc::Red).unwrap();
            assert!(res.winning_cells.is_empty());
        }
        let res = board.drop_disc(3, Disc::Red).unwrap();
        assert_eq!(
            res.winning_cells,
            vec![
                pos(5, 0),
                pos(5, 1),
                pos(5, 2),
                pos(5, 3),
                pos(5, 4),
                pos(5, 5),
                pos(5, 6),
            ]
        );

        // 5-in-a-row
        let mut board5 = Board::new();
        for c in [1, 2, 4, 5] {
            board5.drop_disc(c, Disc::Yellow).unwrap();
        }
        let res5 = board5.drop_disc(3, Disc::Yellow).unwrap();
        assert_eq!(
            res5.winning_cells,
            vec![pos(5, 1), pos(5, 2), pos(5, 3), pos(5, 4), pos(5, 5)]
        );

        // 6-in-a-row
        let mut board6 = Board::new();
        for c in [0, 1, 2, 4, 5] {
            board6.drop_disc(c, Disc::Red).unwrap();
        }
        let res6 = board6.drop_disc(3, Disc::Red).unwrap();
        assert_eq!(
            res6.winning_cells,
            vec![
                pos(5, 0),
                pos(5, 1),
                pos(5, 2),
                pos(5, 3),
                pos(5, 4),
                pos(5, 5),
            ]
        );
    }

    #[test]
    fn simultaneous_two_line_intersection_win_deduplicates_and_sorts() {
        let mut board = Board::new();
        // Set up horizontal 3 at row 2: (2,0), (2,1), (2,2) + vertical 3 at col 3: (5,3), (4,3), (3,3)
        // Drop intersection (2,3) last!
        for c in 0..3 {
            board.drop_disc(c, Disc::Yellow).unwrap();
            board.drop_disc(c, Disc::Yellow).unwrap();
            board.drop_disc(c, Disc::Yellow).unwrap();
            board.drop_disc(c, Disc::Red).unwrap(); // row 2
        }
        board.drop_disc(3, Disc::Red).unwrap(); // row 5
        board.drop_disc(3, Disc::Red).unwrap(); // row 4
        board.drop_disc(3, Disc::Red).unwrap(); // row 3

        let res = board.drop_disc(3, Disc::Red).unwrap(); // row 2 -> completes both!
        assert_eq!(res.row, 2);
        assert_eq!(
            res.winning_cells,
            vec![
                pos(2, 0),
                pos(2, 1),
                pos(2, 2),
                pos(2, 3),
                pos(3, 3),
                pos(4, 3),
                pos(5, 3),
            ]
        );
    }

    #[test]
    fn forty_second_move_draw_vs_forty_second_move_win() {
        // Construct a known 42-move draw board (alternating 2-wide stripes per row pair):
        // Pattern by column for rows 5..0:
        // Cols 0,1,4,5: R, Y, R, Y, R, Y (or shifted)
        // Standard draw construction on 7x6:
        // Even cols (0,2,4,6) vs Odd cols (1,3,5):
        // Actually: let's verify a concrete 42-cell draw pattern where no 4-in-a-row exists:
        // Row 5 (bottom): R R Y Y R R Y
        // Row 4:          Y Y R R Y Y R
        // Row 3:          R R Y Y R R Y
        // Row 2:          Y Y R R Y Y R
        // Row 1:          R R Y Y R R Y
        // Row 0 (top):    Y Y R R Y Y R
        // Wait: check diagonals in that pattern!
        // (5,0)=R, (4,1)=Y, ... wait: (5,2)=Y, (4,3)=R, (3,4)=R, (2,5)=Y...
        // What about (5,1)=R, (4,2)=R, (3,3)=Y? What about (5,0)=R, (4,1)=Y, (3,2)=Y?
        // Check (5,2)=Y, (4,3)=R? Wait: (5,3)=Y, (4,2)=R? Let's check (4,1)=Y, (3,2)=Y, (2,3)=R?
        // Actually in 2-col blocks: col0&col1 = R,Y,R,Y,R,Y; col2&col3 = Y,R,Y,R,Y,R; col4&col5 = R,Y,R,Y,R,Y; col6 = Y,R,Y,R,Y,R
        // Diagonal (dr=-1, dc=+1): (5,1)=R, (4,2)=R, (3,3)=R? Let's check:
        // col 1 row 5 = R; col 2 row 4 = R; col 3 row 3 = Y (because col 3 is Y,R,Y,R,Y,R from row5..0 -> row5=Y, row4=R, row3=Y!)
        // Wait: let's check col 1 row 4 = Y, col 2 row 3 = Y, col 3 row 2 = R!
        // Let's test it directly with drop_disc, leaving the 42nd cell for the final drop!
        let cols_disc = [
            [Disc::Red, Disc::Yellow, Disc::Red, Disc::Yellow, Disc::Red, Disc::Yellow], // col 0
            [Disc::Red, Disc::Yellow, Disc::Red, Disc::Yellow, Disc::Red, Disc::Yellow], // col 1
            [Disc::Yellow, Disc::Red, Disc::Yellow, Disc::Red, Disc::Yellow, Disc::Red], // col 2
            [Disc::Yellow, Disc::Red, Disc::Yellow, Disc::Red, Disc::Yellow, Disc::Red], // col 3
            [Disc::Red, Disc::Yellow, Disc::Red, Disc::Yellow, Disc::Red, Disc::Yellow], // col 4
            [Disc::Red, Disc::Yellow, Disc::Red, Disc::Yellow, Disc::Red, Disc::Yellow], // col 5
            [Disc::Yellow, Disc::Red, Disc::Yellow, Disc::Red, Disc::Yellow, Disc::Red], // col 6
        ];

        let mut draw_board = Board::new();
        for (c, col_discs) in cols_disc.iter().enumerate() {
            let limit = if c == 6 { ROWS - 1 } else { ROWS };
            for &d in col_discs.iter().take(limit) {
                let res = draw_board.drop_disc(c, d).unwrap();
                assert!(res.winning_cells.is_empty(), "unexpected win at col {c}");
                assert!(!res.is_draw);
            }
        }
        let final_draw = draw_board.drop_disc(6, cols_disc[6][5]).unwrap();
        assert_eq!(final_draw.row, 0);
        assert!(final_draw.winning_cells.is_empty());
        assert!(final_draw.is_draw);

        // Now modify the 42nd cell to create a win on move 42:
        // At (0, 3) we have Red, (0, 2) we have Red, (0, 1) is Yellow.
        // Wait: let's use col 0..6 where (0,3),(0,4),(0,5) are Yellow and (0,6) completes 4-in-a-row on move 42!
        // Let's construct: fill first 41 cells with no wins by checking every drop,
        // specifically cols 0..=6:
        // Wait: in cols_disc above, row 0 (index 5) has:
        // col 0: Y, col 1: Y, col 2: R, col 3: R, col 4: Y, col 5: Y, col 6: R.
        // If col 3 top is Y? No, col 3 row 0 = Y would match (0,4)=Y and (0,5)=Y -> 3 yellows!
        // Let's make col 3 row 0 = Y (instead of R, wait that breaks col3 alternating? Let's check!).
        // If col 3 is [Y, R, Y, R, Y, Y] -> col3 has 2 Y at top: (1,3)=Y, (0,3)=Y.
        // Does that create any win before move 42?
        // Row 0 before move 42: Y, Y, R, Y, Y, Y, _  -> (0,3),(0,4),(0,5) = 3 Y!
        // Then drop Yellow at col 6 on move 42 -> (0,3),(0,4),(0,5),(0,6) = 4 Yellow!
        let mut win_cols_disc = cols_disc;
        win_cols_disc[3][5] = Disc::Yellow;
        win_cols_disc[6][5] = Disc::Yellow;

        let mut win_board = Board::new();
        for (c, col_discs) in win_cols_disc.iter().enumerate() {
            let limit = if c == 6 { ROWS - 1 } else { ROWS };
            for &d in col_discs.iter().take(limit) {
                let res = win_board.drop_disc(c, d).unwrap();
                assert!(res.winning_cells.is_empty(), "unexpected early win at col {c}");
                assert!(!res.is_draw);
            }
        }
        let final_win = win_board.drop_disc(6, win_cols_disc[6][5]).unwrap();
        assert_eq!(final_win.row, 0);
        assert!(!final_win.is_draw, "win on 42nd move must take priority over draw");
        assert_eq!(
            final_win.winning_cells,
            vec![pos(0, 3), pos(0, 4), pos(0, 5), pos(0, 6)]
        );
    }
}
