//! Solve Sudoku puzzles from stdin using the four-constraint encoding in
//! knuth-resources/sudoku.w. Print each puzzle's total solution count and first
//! solution as a board.
//!
//! Accept Norvig's notation, also used by https://github.com/eliben/go-sudoku:
//! digits 1 through 9 are givens, and 0 or . represent empty cells. All other
//! characters are ignored, so compact strings and expanded grids use the same
//! parser. Exactly 81 cells must remain after ignoring formatting.
//! Batch input skips blank lines and lines whose first non-whitespace character
//! is #. A puzzle ends at the line that brings its cell count to 81.
//!
//! Each table row represents placing one digit in one cell. Table columns
//! represent the constraints that placement satisfies. Index board rows by r
//! from top to bottom and board columns by c from left to right, starting at 0.
//! Digits d range from 1 through 9. The 3-by-3 boxes are numbered 0 through 8,
//! left to right and top to bottom; cell (r, c) belongs to box
//! b = (r / 3) * 3 + c / 3, using integer division.
//!
//! There are four kinds of constraint columns:
//!
//! - p{r}{c}: cell (r, c) must receive exactly one digit.
//! - r{r}{d}: board row r must contain digit d exactly once.
//! - c{c}{d}: board column c must contain digit d exactly once.
//! - b{b}{d}: box b must contain digit d exactly once.
//!
//! Placing d at (r, c) produces the table row `p{r}{c} r{r}{d} c{c}{d} b{b}{d}`.
//! These are its four nonzero entries; all other table columns have a zero.
//! For example, placing 3 at (4, 7), in box 5, gives `p47 r43 c73 b53`.
//! Some placements that conflict with it are:
//!
//! ```text
//! Placement      Table row          Shared constraint
//! 6 at (4, 7)    p47 r46 c76 b56     p47: same cell
//! 3 at (4, 0)    p40 r43 c03 b33     r43: same digit in row 4
//! 3 at (0, 7)    p07 r03 c73 b23     c73: same digit in column 7
//! 3 at (3, 6)    p36 r33 c63 b53     b53: same digit in box 5
//! ```
//!
//! All columns are primary: each must be covered exactly once. Selecting a
//! placement covers its four columns, blocking every candidate that shares any
//! of them. An exact cover therefore assigns one digit to every cell and uses
//! each digit exactly once in every row, column, and box.
//!
//! We keep all 324 constraint columns, including those for givens. Each empty
//! cell gets nine candidate rows; a given cell gets only the row for its given
//! digit. For example, if (4, 7) contains 3, p47 has just one candidate,
//! `p47 r43 c73 b53`. The alternative 6 at (4, 7) is never added. Placements of
//! 3 in other cells of row 4, column 7, or box 5 remain until DLX eliminates
//! them when it selects the given. Its smallest-column heuristic selects these
//! forced placements before branching.
//!
//! This leaves constraint propagation to DLX instead of pruning the table at
//! construction as sudoku.w does. An empty board has 81 * 9 = 729 candidate
//! rows, a completed board has 81, and a board with g givens has 729 - 8*g.
//! Every solution selects 81 rows, including placements for the givens.

use std::collections::{HashMap, HashSet};
use std::io;
use std::process::ExitCode;

use dlx::{ColumnKind, Table, search};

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

        // DLX would find no solution for conflicting givens. Detect them here
        // to report the offending digit and unit instead of just "no solution".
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

    /// Build an exact-cover table using the encoding above.
    /// Assumes this board has been validated by `Board::parse`.
    fn to_table(&self) -> Table {
        // Map all 324 constraints to their Table column IDs. Use Knuth's order:
        // positions first, then row/column/box constraints for each unit and
        // digit.
        let mut table = Table::new();
        let mut columns = HashMap::new();
        for row in 0..9 {
            for column in 0..9 {
                let id = table.add_column(&format!("p{row}{column}"), ColumnKind::Primary);
                columns.insert(('p', row, column), id);
            }
        }
        for unit in 0..9 {
            for digit in 1..=9 {
                for kind in ['r', 'c', 'b'] {
                    let id = table.add_column(&format!("{kind}{unit}{digit}"), ColumnKind::Primary);
                    columns.insert((kind, unit, digit), id);
                }
            }
        }

        // Empty cells allow every digit; givens force a single placement.
        // DLX will remove conflicts with other cells when it covers columns.
        for column in 0..9 {
            for row in 0..9 {
                let given = usize::from(self.cells[row * 9 + column]);
                let box_index = (row / 3) * 3 + column / 3;
                for digit in 1..=9 {
                    if given != 0 && given != digit {
                        continue;
                    }
                    table.add_row(&[
                        columns[&('p', row, column)],
                        columns[&('r', row, digit)],
                        columns[&('c', column, digit)],
                        columns[&('b', box_index, digit)],
                    ]);
                }
            }
        }
        table
    }
}

/// Parse compact or expanded puzzles, retaining each puzzle's starting line.
/// Blank lines, formatting-only lines, and full-line # comments are ignored.
/// A puzzle ends at a line boundary once it has 81 cells; excess cells are an
/// error, rather than being carried into the next puzzle. EOF with a partial
/// puzzle and input containing no puzzles are also errors.
fn parse_puzzles(input: &str) -> Result<Vec<(usize, Board)>, String> {
    let mut puzzles = Vec::new();
    let mut pending = String::new();
    let mut start_line = 0;
    for (index, line) in input.lines().enumerate() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let cells: String = line
            .chars()
            .filter(|ch| ch.is_ascii_digit() || *ch == '.')
            .collect();
        if cells.is_empty() {
            continue;
        }
        if pending.is_empty() {
            start_line = index + 1;
        }
        pending.push_str(&cells);
        if pending.len() >= 81 {
            // Let Board::parse reject excess cells and conflicting givens.
            // Completing only at line boundaries keeps a malformed compact
            // puzzle from being silently split into several puzzles.
            let board = Board::parse(&pending).map_err(|error| {
                format!(
                    "puzzle {} (starting on line {start_line}): {error}",
                    puzzles.len() + 1,
                )
            })?;
            puzzles.push((start_line, board));
            pending.clear();
        }
    }
    if !pending.is_empty() {
        return Err(format!(
            "puzzle {} (starting on line {start_line}): expected 81 cells, found {}",
            puzzles.len() + 1,
            pending.len(),
        ));
    }
    if puzzles.is_empty() {
        return Err("no puzzles found".to_owned());
    }
    Ok(puzzles)
}

/// Draw a Sudoku solution as a grid with spaces and 3-by-3 box separators.
///
/// `rows` is the result of `Solution::rows()` for a solution of
/// `Board::to_table`. It contains all 81 placements, including givens. For
/// example, a row with p47 and r43 places digit 3 at board row 4, column 7.
/// Placements and their column names may be in any order; c and b names are
/// ignored.
///
/// Assumes a valid Sudoku solution; conflicts and missing placements are not
/// checked. Missing or malformed column names may panic.
fn format_board(rows: &[Vec<String>]) -> String {
    let mut board = [["."; 9]; 9];
    for placement in rows {
        // Search can start a selected row at any node. Locate the position and
        // row-digit constraints by name, then decode their single-digit
        // indices.
        let position = placement
            .iter()
            .find_map(|name| name.strip_prefix('p'))
            .unwrap();
        let row_digit = placement
            .iter()
            .find_map(|name| name.strip_prefix('r'))
            .unwrap();
        let row: usize = position[..1].parse().unwrap();
        let column: usize = position[1..].parse().unwrap();
        board[row][column] = &row_digit[1..];
    }

    let mut lines = Vec::new();
    for (index, row) in board.iter().enumerate() {
        if index > 0 && index % 3 == 0 {
            lines.push("------+-------+------".to_owned());
        }
        lines.push(
            row.chunks(3)
                .map(|group| group.join(" "))
                .collect::<Vec<_>>()
                .join(" | "),
        );
    }
    lines.join("\n")
}

fn main() -> ExitCode {
    let result = io::read_to_string(io::stdin().lock())
        .map_err(|error| error.to_string())
        .and_then(|input| parse_puzzles(&input));
    match result {
        Ok(puzzles) => {
            for (index, (line, board)) in puzzles.into_iter().enumerate() {
                if index > 0 {
                    println!();
                }
                println!("Puzzle {} (starting on line {line}):", index + 1);
                let givens = board.cells.iter().filter(|&&digit| digit != 0).count();
                println!("Read Sudoku board with {givens} givens.");
                let mut table = board.to_table();
                println!(
                    "Built table with {} columns and {} candidate rows.",
                    table.columns().len() - 1,
                    (table.nodes().len() - table.columns().len()) / 4,
                );
                let mut count = 0u64;
                let mut first_solution = None;
                search(&mut table, |solution| {
                    count += 1;
                    if first_solution.is_none() {
                        first_solution = Some(solution.rows());
                    }
                });
                println!("Solutions: {count}");
                if let Some(rows) = first_solution {
                    println!("First solution:");
                    println!("{}", format_board(&rows));
                }
            }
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
    const COMPLETED: &str = "417369825\n632158947\n958724316\n825437169\n791586432\n346912758\n289643571\n573291684\n164875293";
    const FORMATTED_SOLUTION: &str = "4 1 7 | 3 6 9 | 8 2 5
6 3 2 | 1 5 8 | 9 4 7
9 5 8 | 7 2 4 | 3 1 6
------+-------+------
8 2 5 | 4 3 7 | 1 6 9
7 9 1 | 5 8 6 | 4 3 2
3 4 6 | 9 1 2 | 7 5 8
------+-------+------
2 8 9 | 6 4 3 | 5 7 1
5 7 3 | 2 9 1 | 6 8 4
1 6 4 | 8 7 5 | 2 9 3";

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
        let board = Board::parse(COMPLETED).unwrap();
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

    #[test]
    fn parses_compact_batch_with_comments_and_blank_lines() {
        // Comments contain digits and dots that must not count as cells. Also
        // exercise CRLF input and a final puzzle without a trailing newline.
        let input = format!(
            "\r\n  # puzzles 1..9\r\n{COMPACT}\r\n\r\n\t# puzzle 2\r\n{}",
            COMPACT.replace('.', "0"),
        );
        let board = Board::parse(COMPACT).unwrap();
        assert_eq!(
            parse_puzzles(&input).unwrap(),
            [(3, board.clone()), (6, board)],
        );
    }

    #[test]
    fn parses_mixed_compact_and_expanded_puzzles() {
        let expanded = EXPANDED.replace(
            "------+-------+------",
            "\n  # box separator 1..9\n------+-------+------",
        );
        let input = format!("{COMPACT}\n{expanded}\n{COMPACT}");
        let puzzles = parse_puzzles(&input).unwrap();
        assert_eq!(puzzles.len(), 3);
        assert_eq!(puzzles[0].0, 1);
        assert_eq!(puzzles[1].0, 3);
        let expected = Board::parse(COMPACT).unwrap();
        assert!(puzzles.iter().all(|(_, board)| board == &expected));
    }

    #[test]
    fn accepts_puzzle_wrapped_across_arbitrary_lines() {
        let input = format!(
            "{}\n---+---\n\n# continued 1..9\n{}",
            &COMPACT[..30],
            &COMPACT[30..],
        );
        assert_eq!(
            parse_puzzles(&input).unwrap(),
            [(1, Board::parse(COMPACT).unwrap())],
        );
    }

    #[test]
    fn batch_length_errors_identify_puzzle_and_starting_line() {
        for count in [1, 72, 80, 82, 162] {
            let input = format!("# header\n{COMPACT}\n\n{}", ".".repeat(count));
            assert_eq!(
                parse_puzzles(&input).unwrap_err(),
                format!("puzzle 2 (starting on line 4): expected 81 cells, found {count}"),
            );
        }
        // An incomplete puzzle must not take just part of the next compact line.
        let input = format!("{}\n{COMPACT}", ".".repeat(80));
        assert_eq!(
            parse_puzzles(&input).unwrap_err(),
            "puzzle 1 (starting on line 1): expected 81 cells, found 161",
        );
    }

    #[test]
    fn batch_conflict_errors_identify_puzzle_and_starting_line() {
        let input = format!("{COMPACT}\n# puzzle 2\n11{}", ".".repeat(79));
        assert_eq!(
            parse_puzzles(&input).unwrap_err(),
            "puzzle 2 (starting on line 3): duplicate digit 1 in row 1",
        );
    }

    #[test]
    fn rejects_input_without_puzzles() {
        for input in ["", " \n\t\n", "  # 0123456789...\n---+---\n"] {
            assert_eq!(parse_puzzles(input).unwrap_err(), "no puzzles found");
        }
    }

    /// Read candidate rows through a position column, starting each at its p entry.
    fn candidates<'a>(table: &'a Table, position: &str) -> Vec<Vec<&'a str>> {
        let column = table.columns().iter().find(|c| c.name == position).unwrap();
        let mut rows = Vec::new();
        let mut row = table.nodes()[column.head].down;
        while row != column.head {
            let mut names = Vec::new();
            let mut node = row;
            loop {
                names.push(table.columns()[table.nodes()[node].column].name.as_str());
                node = table.nodes()[node].right;
                if node == row {
                    break;
                }
            }
            assert_eq!(names.len(), 4, "candidate must have exactly four entries");
            rows.push(names);
            row = table.nodes()[row].down;
        }
        rows
    }

    #[test]
    fn empty_board_has_full_table() {
        let table = Board::parse(&".".repeat(81)).unwrap().to_table();
        assert_eq!(table.columns().len() - 1, 324);
        assert_eq!(table.nodes().len() - table.columns().len(), 729 * 4);

        // All constraints must be primary: each belongs to ROOT's active list.
        let mut column = table.columns()[dlx::ROOT].next;
        for expected in 1..=324 {
            assert_eq!(column, expected);
            assert_eq!(table.columns()[column].len, 9);
            column = table.columns()[column].next;
        }
        assert_eq!(column, dlx::ROOT);

        let rows = candidates(&table, "p47");
        assert_eq!(rows.len(), 9);
        assert_eq!(rows[0], ["p47", "r41", "c71", "b51"]);
        assert_eq!(rows[8], ["p47", "r49", "c79", "b59"]);
    }

    #[test]
    fn given_restricts_only_its_own_cell() {
        let mut input = ['.'; 81];
        input[4 * 9 + 7] = '3';
        let board = Board::parse(&input.iter().collect::<String>()).unwrap();
        let table = board.to_table();
        assert_eq!(table.columns().len() - 1, 324);
        assert_eq!(table.nodes().len() - table.columns().len(), (729 - 8) * 4);
        assert_eq!(candidates(&table, "p47"), [["p47", "r43", "c73", "b53"]]);

        // Row, column, and box peers still allow digit 3 until DLX selects the given.
        for (position, placement) in [
            ("p40", ["p40", "r43", "c03", "b33"]),
            ("p07", ["p07", "r03", "c73", "b23"]),
            ("p36", ["p36", "r33", "c63", "b53"]),
        ] {
            let rows = candidates(&table, position);
            assert_eq!(rows.len(), 9);
            assert_eq!(rows[2], placement);
        }
        // A cell outside all three units can still contain any digit.
        let rows = candidates(&table, "p00");
        assert_eq!(rows.len(), 9);
        assert_eq!(rows[2], ["p00", "r03", "c03", "b03"]);
    }

    #[test]
    fn one_empty_cell_has_nine_candidates_but_one_solution() {
        let mut board = Board::parse(COMPLETED).unwrap();
        board.cells[4 * 9 + 7] = 0;
        let mut table = board.to_table();
        assert_eq!(table.columns().len() - 1, 324);
        assert_eq!(table.nodes().len() - table.columns().len(), (80 + 9) * 4);
        assert_eq!(candidates(&table, "p47").len(), 9);

        let mut count = 0;
        dlx::search(&mut table, |solution| {
            count += 1;
            assert_eq!(solution.row_nodes().len(), 81);
            let rows = solution.rows();
            assert_eq!(format_board(&rows), FORMATTED_SOLUTION);
        });
        assert_eq!(count, 1);
    }

    #[test]
    fn completed_board_has_one_placement_per_cell() {
        let mut table = Board::parse(COMPLETED).unwrap().to_table();
        assert_eq!(table.columns().len() - 1, 324);
        assert_eq!(table.nodes().len() - table.columns().len(), 81 * 4);
        assert!(table.columns().iter().skip(1).all(|column| column.len == 1));

        let mut count = 0;
        dlx::search(&mut table, |solution| {
            count += 1;
            assert_eq!(solution.row_nodes().len(), 81);
            assert_eq!(format_board(&solution.rows()), FORMATTED_SOLUTION);
        });
        assert_eq!(count, 1);
    }

    #[test]
    fn dlx_detects_impossible_cell() {
        // The first cell needs 9 in its row, but 9 is already in its column.
        let input = ".12345678\n9........\n.........\n.........\n.........\n.........\n.........\n.........\n.........";
        let mut table = Board::parse(input).unwrap().to_table();
        assert_eq!(table.columns().len() - 1, 324);
        assert_eq!(candidates(&table, "p00").len(), 9);

        let mut count = 0;
        dlx::search(&mut table, |_| count += 1);
        assert_eq!(count, 0);
    }

    #[test]
    fn solves_norvig_puzzle_in_both_formats() {
        for input in [COMPACT, EXPANDED] {
            let mut table = Board::parse(input).unwrap().to_table();
            let mut solutions = Vec::new();
            search(&mut table, |solution| {
                solutions.push(format_board(&solution.rows()));
            });
            assert_eq!(solutions, [FORMATTED_SOLUTION]);
        }
    }

    #[test]
    fn finds_both_solutions_of_four_empty_cells() {
        let completed = Board::parse(COMPLETED).unwrap();
        let mut puzzle = completed.clone();
        // Rows 0 and 1 contain (1, 3) and (3, 1) in columns 1 and 3. Removing
        // these four givens allows either arrangement while preserving each box.
        for index in [1, 3, 10, 12] {
            puzzle.cells[index] = 0;
        }
        let mut alternative = completed.clone();
        alternative.cells.swap(1, 3);
        alternative.cells.swap(10, 12);

        let mut table = puzzle.to_table();
        let mut solutions = Vec::new();
        search(&mut table, |solution| {
            solutions.push(Board::parse(&format_board(&solution.rows())).unwrap());
        });
        assert_eq!(solutions.len(), 2);
        assert!(solutions.contains(&completed));
        assert!(solutions.contains(&alternative));
    }

    #[test]
    fn board_uses_constraint_names_regardless_of_order() {
        let completed = Board::parse(COMPLETED).unwrap();
        let mut rows = Vec::new();
        for (index, digit) in completed.cells.iter().enumerate() {
            let row = index / 9;
            let column = index % 9;
            let box_index = (row / 3) * 3 + column / 3;
            let mut names = vec![
                format!("p{row}{column}"),
                format!("r{row}{digit}"),
                format!("c{column}{digit}"),
                format!("b{box_index}{digit}"),
            ];
            names.rotate_left(index % 4);
            rows.push(names);
        }
        rows.reverse();
        assert_eq!(format_board(&rows), FORMATTED_SOLUTION);
    }

    #[test]
    fn solves_representative_norvig_puzzles() {
        let puzzles = parse_puzzles(include_str!("../../tests/data/norvig-hard.txt")).unwrap();
        assert_eq!(puzzles.len(), 106);
        // Sample both ends of the corpus; the full set can be run with the CLI.
        for index in [0, puzzles.len() - 1] {
            let (line, board) = &puzzles[index];
            let context = format!("puzzle {} (starting on line {line})", index + 1);
            let mut table = board.to_table();
            let mut count = 0;
            search(&mut table, |solution| {
                count += 1;
                // Parsing checks for duplicate digits in every row, column, and
                // box. Requiring every cell to be filled makes this a complete
                // Sudoku solution, rather than just a consistent partial board.
                let solved = Board::parse(&format_board(&solution.rows()))
                    .unwrap_or_else(|error| panic!("{context}: {error}"));
                assert!(solved.cells.iter().all(|&digit| digit != 0), "{context}");
                for (cell, (&given, &digit)) in board.cells.iter().zip(&solved.cells).enumerate() {
                    assert!(
                        given == 0 || given == digit,
                        "{context}: given at cell {cell} changed from {given} to {digit}",
                    );
                }
            });
            assert_eq!(count, 1, "{context}");
        }
    }
}
