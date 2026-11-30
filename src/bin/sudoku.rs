//! Parse and validate one Sudoku puzzle from stdin.
//!
//! Accept Norvig's notation, also used by https://github.com/eliben/go-sudoku:
//! digits 1 through 9 are givens, and 0 or . represent empty cells. All other
//! characters are ignored, so compact strings and expanded grids use the same
//! parser. Exactly 81 cells must remain after ignoring formatting.

use std::collections::HashSet;
use std::io;
use std::process::ExitCode;

/// A Sudoku board in row-major order, with 0 for empty cells and 1..=9 for
/// givens.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Board {
    cells: [u8; 81],
}

impl Board {
    /// Parse one board and reject repeated givens in any row, column, or box.
    /// This preserves empty cells; it does not propagate constraints or check
    /// whether the puzzle has a solution. Error messages use one-based indices,
    /// with boxes numbered left to right, then top to bottom.
    fn parse(input: &str) -> Result<Self, String> {
        let digits: Vec<u8> = input
            .chars()
            .filter_map(|ch| match ch {
                '0'..='9' => Some(ch as u8 - b'0'),
                '.' => Some(0),
                _ => None,
            })
            .collect();
        let cells: [u8; 81] = digits
            .try_into()
            .map_err(|digits: Vec<u8>| format!("expected 81 cells, found {}", digits.len()))?;

        // Knuth's encoding omits constraints already satisfied by givens, so
        // conflicting givens must be rejected before building the table.
        // Otherwise even an invalid filled board would become an empty table,
        // which exact-cover search considers solved.
        let mut seen = HashSet::new();
        for (index, &digit) in cells.iter().enumerate() {
            if digit == 0 {
                continue;
            }
            let row = index / 9;
            let column = index % 9;

            // Group rows and columns into 3-by-3 boxes, numbered 0..8 in
            // row-major order: 0, 1, 2 across the top, then 3, 4, 5, etc.
            let box_index = (row / 3) * 3 + column / 3;

            // Record each digit's use in its row, column, and box. Including
            // the kind in the key keeps, for example, row 0 and column 0
            // distinct. insert returns false if the key was already present.
            for (kind, unit) in [("row", row), ("column", column), ("box", box_index)] {
                if !seen.insert((kind, unit, digit)) {
                    return Err(format!("duplicate digit {digit} in {kind} {}", unit + 1));
                }
            }
        }
        Ok(Self { cells })
    }
}

fn main() -> ExitCode {
    let result = io::read_to_string(io::stdin().lock())
        .map_err(|error| error.to_string())
        .and_then(|input| Board::parse(&input));
    match result {
        Ok(board) => {
            let givens = board.cells.iter().filter(|&&digit| digit != 0).count();
            println!("Read Sudoku board with {givens} givens.");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("sudoku: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Norvig's first hard puzzle
    const COMPACT: &str =
        "4.....8.5.3..........7......2.....6.....8.4......1.......6.3.7.5..2.....1.4......";
    const EXPANDED: &str = "
        4 . . | . . . | 8 . 5
        . 3 . | . . . | . . .
        . . . | 7 . . | . . .
        ------+-------+------
        . 2 . | . . . | . 6 .
        . . . | . 8 . | 4 . .
        . . . | . 1 . | . . .
        ------+-------+------
        . . . | 6 . 3 | . 7 .
        5 . . | 2 . . | . . .
        1 . 4 | . . . | . . .
    ";

    #[test]
    fn parses_compact_board_in_row_major_order() {
        let board = Board::parse(COMPACT).unwrap();
        let expected = [
            [4, 0, 0, 0, 0, 0, 8, 0, 5],
            [0, 3, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 7, 0, 0, 0, 0, 0],
            [0, 2, 0, 0, 0, 0, 0, 6, 0],
            [0, 0, 0, 0, 8, 0, 4, 0, 0],
            [0, 0, 0, 0, 1, 0, 0, 0, 0],
            [0, 0, 0, 6, 0, 3, 0, 7, 0],
            [5, 0, 0, 2, 0, 0, 0, 0, 0],
            [1, 0, 4, 0, 0, 0, 0, 0, 0],
        ];
        assert_eq!(board.cells.as_slice(), expected.as_flattened());
    }

    #[test]
    fn compact_and_expanded_forms_match() {
        let expected = Board::parse(COMPACT).unwrap();
        for input in [
            COMPACT.replace('.', "0"),
            EXPANDED.to_owned(),
            EXPANDED.replace('.', "0"),
            EXPANDED.replace('\n', "\r\n"),
            "400000805\n030000000\n000700000\n020000060\n000080400\n000010000\n000603070\n500200000\n104000000".to_owned(),
        ] {
            assert_eq!(Board::parse(&input).unwrap(), expected);
        }
    }

    #[test]
    fn ignores_all_characters_except_ascii_digits_and_periods() {
        let input = format!("Board:\t│{COMPACT}│\n終１２３٤");
        assert_eq!(
            Board::parse(&input).unwrap(),
            Board::parse(COMPACT).unwrap()
        );
    }

    #[test]
    fn accepts_empty_boards() {
        for input in [".".repeat(81), "0".repeat(81), "0.".repeat(40) + "0"] {
            assert_eq!(Board::parse(&input).unwrap().cells, [0; 81]);
        }
    }

    #[test]
    fn accepts_completed_board() {
        let input = "417369825\n632158947\n958724316\n825437169\n791586432\n346912758\n289643571\n573291684\n164875293";
        let board = Board::parse(input).unwrap();
        assert!(board.cells.iter().all(|&digit| (1..=9).contains(&digit)));
    }

    #[test]
    fn rejects_wrong_cell_counts() {
        for count in [0, 1, 80, 82, 162] {
            let input = format!("\n|{}|\n---+---\n", ".".repeat(count));
            assert_eq!(
                Board::parse(&input).unwrap_err(),
                format!("expected 81 cells, found {count}"),
            );
        }
        // An ignored character replacing a cell must not silently become a blank.
        let input = COMPACT.replacen('.', "x", 1);
        assert_eq!(
            Board::parse(&input).unwrap_err(),
            "expected 81 cells, found 80",
        );
    }

    /// Make a board with two givens, leaving all other cells empty.
    fn two_givens(first: usize, second: usize, digit: char) -> String {
        let mut cells = ['.'; 81];
        cells[first] = digit;
        cells[second] = digit;
        cells.iter().collect()
    }

    #[test]
    fn rejects_duplicate_givens_in_a_row() {
        // Same row, different columns and boxes.
        assert_eq!(
            Board::parse(&two_givens(72, 80, '9')).unwrap_err(),
            "duplicate digit 9 in row 9",
        );
    }

    #[test]
    fn rejects_duplicate_givens_in_a_column() {
        // Same column, different rows and boxes.
        assert_eq!(
            Board::parse(&two_givens(8, 80, '1')).unwrap_err(),
            "duplicate digit 1 in column 9",
        );
    }

    #[test]
    fn rejects_duplicate_givens_in_each_box() {
        for box_index in 0..9 {
            // Top-left and center cells share only a box, not a row or column.
            let first = (box_index / 3) * 27 + (box_index % 3) * 3;
            assert_eq!(
                Board::parse(&two_givens(first, first + 10, '5')).unwrap_err(),
                format!("duplicate digit 5 in box {}", box_index + 1),
            );
        }
    }

    #[test]
    fn accepts_equal_givens_across_box_boundaries() {
        for (first, second) in [(20, 30), (23, 33), (47, 57), (50, 60)] {
            assert!(Board::parse(&two_givens(first, second, '5')).is_ok());
        }
    }
}
