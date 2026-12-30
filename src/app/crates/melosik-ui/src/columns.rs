//! The place of a list's rows on a strip: two columns read row by row, the first row at the
//! left, the second at the right, the third under the first.
//!
//! The title of a section takes a whole line and the row after it starts at the left. A place
//! depends only on the rows before it: a list that grows moves none of those it shows.

use slint::{ComponentHandle, Model as _, ModelRc};

use crate::{AppWindow, Columns, RowSpot};

const PER_LINE: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    /// The title of a section, over both columns.
    Whole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub line: usize,
    pub side: Side,
}

fn lines_of(rows: usize) -> usize {
    rows.div_ceil(PER_LINE)
}

/// Where the row `index` stands. `titles`: the indexes of the section titles, in order.
pub fn spot(titles: &[usize], index: usize) -> Spot {
    let mut line = 0;
    let mut start = 0;
    for &title in titles.iter().take_while(|&&title| title <= index) {
        line += lines_of(title - start);
        if title == index {
            return Spot {
                line,
                side: Side::Whole,
            };
        }
        line += 1;
        start = title + 1;
    }
    let into = index - start;
    Spot {
        line: line + into / PER_LINE,
        side: if into.is_multiple_of(PER_LINE) {
            Side::Left
        } else {
            Side::Right
        },
    }
}

/// The lines that `total` rows take, an odd one leaving the right of its line empty.
pub fn lines(titles: &[usize], total: usize) -> usize {
    match total.checked_sub(1) {
        Some(last) => spot(titles, last).line + 1,
        None => 0,
    }
}

/// The first row of a line: the one after the last row, past the end of an endless list.
pub fn first_of(titles: &[usize], line: usize) -> usize {
    let mut above = 0;
    let mut start = 0;
    for &title in titles {
        let own = above + lines_of(title - start);
        if line < own {
            break;
        }
        if line == own {
            return title;
        }
        above = own + 1;
        start = title + 1;
    }
    start + (line - above) * PER_LINE
}

/// The row under a finger, None where a line has none.
pub fn row_at(titles: &[usize], total: usize, line: usize, right: bool) -> Option<usize> {
    let first = first_of(titles, line);
    let row = match spot(titles, first).side {
        Side::Whole => first,
        _ => first + usize::from(right),
    };
    (row < total && spot(titles, row).line == line).then_some(row)
}

fn indexes(titles: &ModelRc<i32>) -> Vec<usize> {
    titles.iter().map(index_of).collect()
}

fn index_of(value: i32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

fn int_of(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

pub(crate) fn wire(ui: &AppWindow) {
    let columns = ui.global::<Columns>();
    columns.on_spot(|titles, index| {
        let spot = spot(&indexes(&titles), index_of(index));
        RowSpot {
            line: int_of(spot.line),
            right: spot.side == Side::Right,
            whole: spot.side == Side::Whole,
        }
    });
    columns.on_lines(|titles, total| int_of(lines(&indexes(&titles), index_of(total))));
    columns.on_first_of(|titles, line| int_of(first_of(&indexes(&titles), index_of(line))));
    columns.on_row_at(|titles, total, line, right| {
        row_at(&indexes(&titles), index_of(total), index_of(line), right).map_or(-1, int_of)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: usize, side: Side) -> Spot {
        Spot { line, side }
    }

    fn places(titles: &[usize], total: usize) -> Vec<Spot> {
        (0..total).map(|row| spot(titles, row)).collect()
    }

    #[test]
    fn rows_are_read_from_left_to_right_then_down() {
        use Side::{Left, Right};
        assert_eq!(
            places(&[], 5),
            [
                at(0, Left),
                at(0, Right),
                at(1, Left),
                at(1, Right),
                at(2, Left)
            ]
        );
    }

    #[test]
    fn an_odd_row_takes_a_line_of_its_own() {
        for (total, taken) in [(0, 0), (1, 1), (2, 1), (3, 2), (4, 2), (7, 4), (9001, 4501)] {
            assert_eq!(lines(&[], total), taken, "{total} rows");
        }
        assert_eq!(row_at(&[], 3, 1, false), Some(2));
        assert_eq!(row_at(&[], 3, 1, true), None, "nothing beside the last row");
        assert_eq!(row_at(&[], 3, 2, false), None);
        assert_eq!(row_at(&[], 0, 0, false), None);
    }

    #[test]
    fn a_title_takes_the_width_and_the_next_row_starts_at_the_left() {
        use Side::{Left, Right, Whole};
        // A title first, then an odd section, then two titles in a row.
        let titles = [0, 4, 7, 8];
        assert_eq!(
            places(&titles, 11),
            [
                at(0, Whole),
                at(1, Left),
                at(1, Right),
                at(2, Left),
                at(3, Whole),
                at(4, Left),
                at(4, Right),
                at(5, Whole),
                at(6, Whole),
                at(7, Left),
                at(7, Right),
            ]
        );
        assert_eq!(lines(&titles, 11), 8);
        assert_eq!(row_at(&titles, 11, 2, true), None, "beside an odd row");
        assert_eq!(row_at(&titles, 11, 3, true), Some(4), "all along a title");
    }

    #[test]
    fn a_finger_finds_the_row_that_stands_there() {
        for titles in [&[][..], &[0], &[3], &[0, 4, 7, 8], &[2, 5, 11]] {
            for total in 0..14 {
                for row in 0..total {
                    let spot = spot(titles, row);
                    let right = spot.side == Side::Right;
                    assert_eq!(row_at(titles, total, spot.line, right), Some(row));
                    assert!(first_of(titles, spot.line) <= row);
                    assert!(first_of(titles, spot.line + 1) > row);
                }
                assert_eq!(row_at(titles, total, lines(titles, total), false), None);
            }
        }
    }

    #[test]
    fn a_list_that_grows_moves_no_row() {
        let before = places(&[0, 6], 9);
        // The next page brings its own title.
        let after = places(&[0, 6, 12], 40);
        assert_eq!(after[..9], before);
        assert!(lines(&[0, 6, 12], 40) > lines(&[0, 6], 9));
    }

    #[test]
    fn the_pages_get_the_places_of_the_rule() {
        let ui = crate::offscreen_window().unwrap();
        let columns = ui.global::<Columns>();
        let titles = ModelRc::from([0, 4]);
        let spot = columns.invoke_spot(titles.clone(), 2);
        assert_eq!((spot.line, spot.right, spot.whole), (1, true, false));
        assert!(columns.invoke_spot(titles.clone(), 4).whole);
        assert_eq!(columns.invoke_lines(titles.clone(), 7), 5);
        assert_eq!(columns.invoke_first_of(titles.clone(), 3), 4);
        assert_eq!(columns.invoke_row_at(titles.clone(), 7, 4, true), 6);
        assert_eq!(columns.invoke_row_at(titles, 7, 2, true), -1);
    }
}
