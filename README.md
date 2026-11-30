# knuth-dlx

Knuth's dancing links (DLX) algorithm implementation

The shared table representation and search code live in `src/lib.rs`. The
binaries in `src/bin/` can be run with Cargo.

## dlx (default binary)

`cargo run --bin dlx -- < table.txt` reads a table from stdin, prints its size,
then lists every solution and the total count. Each solution covers every
primary column exactly once and every secondary column at most once. This is
the default binary, so `cargo run -- < table.txt` also works.

The `dlx` input describes a table of zeros and ones using the sparse format from
`knuth-resources/dance.w`. The first line lists the column names. Each
subsequent line describes one row by listing only the columns containing a 1;
all other columns in that row contain 0.

For example:

```text
A B C D E F G
C E F
A D G
B C F
A D
B G
D E G
```

This declares seven columns and six rows. The first row, `C E F`, represents
`0 0 1 0 1 1 0` in the declared column order.

An optional, whitespace-delimited `|` on the first line separates primary
columns from secondary columns. Without it, all columns are primary. At least
one primary column is required; the secondary section may be empty.

For example:

```text
A B | X
A X
A
B X
B
```

Here `A` and `B` must each be covered exactly once. `X` may remain uncovered,
but cannot be covered twice. The three solutions are rows `(A X, B)`,
`(A, B X)`, and `(A, B)`; `(A X, B X)` is invalid because it repeats `X`.
As in `dance.w`, search only selects rows containing a primary column.

## nqueens

`cargo run --bin nqueens -- 8` solves the eight-queens problem. Replace `8`
with any positive integer N for an N-by-N board. It prints the total number of
solutions and the first solution as a board (`Q` for queens, `.` for empty
squares). Rotations and reflections count separately. If no solution exists,
it prints `Solutions: 0` without a board.

## sudoku

`cargo run --release --bin sudoku -- < puzzles.txt` solves Sudoku puzzles from
stdin. For each puzzle, it prints its number and starting input line, the table
size, the total solution count, and the first solution as a grid. It enumerates
all solutions even though only the first is displayed. An unsatisfiable puzzle
prints `Solutions: 0` without a grid; processing continues with the next puzzle.

Input uses [Norvig's notation](https://www.norvig.com/sudoku.html), also used by
[go-sudoku](https://github.com/eliben/go-sudoku): digits `1` through `9` are
givens, and `0` or `.` represent empty cells. Other characters are ignored.
For example, a compact puzzle occupies one line:

```text
4.....8.5.3..........7......2.....6.....8.4......1.......6.3.7.5..2.....1.4......
```

The same puzzle can be written as an expanded grid:

```text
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
```

Compact and expanded puzzles can be mixed in a file. Each puzzle ends at the
line that brings its cell count to exactly 81; no blank separator is required.
Blank lines and lines whose first non-whitespace character is `#` are ignored,
including within expanded grids.

Puzzle collections in `src/bin/testdata` can be run directly, for example:

```sh
cargo run --release --bin sudoku -- < src/bin/testdata/top95.txt
```

Substitute any of these `.txt` files:

| File | Puzzles | Source and format |
| --- | ---: | --- |
| `easy50.txt` | 50 | [Norvig](https://www.norvig.com/easy50.txt), expanded grids separated by `========` |
| `top95.txt` | 95 | [Norvig](https://www.norvig.com/top95.txt), compact grids |
| `hardest.txt` | 11 | [Norvig](https://www.norvig.com/hardest.txt), compact grids |
| `norvig-easy50.txt` | 50 | [go-sudoku](https://github.com/eliben/go-sudoku/blob/main/inputs/norvig-easy50.txt), compact version of `easy50.txt` |
| `norvig-hard.txt` | 106 | [go-sudoku](https://github.com/eliben/go-sudoku/blob/main/inputs/norvig-hard.txt), combines `top95.txt` and `hardest.txt` |
| `norvig-hardlong.txt` | 1 | [go-sudoku](https://github.com/eliben/go-sudoku/blob/main/inputs/norvig-hardlong.txt), Norvig's random puzzle with many solutions |

`norvig-hardlong.txt` is an exhaustive-search stress case: the CLI counts every
solution before printing the first, so it can run for a long time. `cargo test`
solves only two sampled corpus puzzles; the full collections are for manual runs.
