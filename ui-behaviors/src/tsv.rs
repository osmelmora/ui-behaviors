//! Cells as tab-separated text: what spreadsheets put on the clipboard and read from it. A tab
//! is between two cells and a line break between two rows. A cell that holds a tab, a line break
//! or a double quote is in double quotes, with each of its own doubled.
//!
//! ```
//! use ui_behaviors::tsv;
//!
//! let rows = vec![
//!     vec!["Rent".to_owned(), "1200".to_owned()],
//!     vec!["Food, \"eating out\"".to_owned(), "420".to_owned()],
//! ];
//! let text = tsv::to_text(&rows);
//! assert_eq!(text, "Rent\t1200\n\"Food, \"\"eating out\"\"\"\t420");
//! assert_eq!(tsv::from_text(&text), rows);
//!
//! // Spreadsheets end a copy with a line break, which is no row.
//! assert_eq!(tsv::from_text("1\t2\r\n3\t4\r\n"), [["1", "2"], ["3", "4"]]);
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! [`to_text`] and [`from_text`] are vercel's `cellsToText` and `textToCells`, except where the
//! last row is one empty cell. vercel writes nothing for it, so a column that ends in an empty
//! cell reads back a row short, and one empty cell copies as no text at all. Here the text ends
//! with one more line break, as a spreadsheet's does, and reads back whole. Text with nothing in
//! it is no rows here, and one empty cell in vercel.

use std::mem;

/// `rows` as text, with `\n` between two rows. [`from_text`] reads the same rows back, as long
/// as each has a cell.
pub fn to_text(rows: &[Vec<String>]) -> String {
    let lines: Vec<String> = rows
        .iter()
        .map(|row| row.iter().map(|cell| quoted(cell)).collect::<Vec<_>>())
        .map(|cells| cells.join("\t"))
        .collect();
    let mut text = lines.join("\n");
    if lines.last().is_some_and(String::is_empty) {
        text.push('\n');
    }
    text
}

fn quoted(cell: &str) -> String {
    if cell.contains(['\t', '\n', '\r', '"']) {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_owned()
    }
}

/// The rows of cells `text` holds, which can differ in length. A line break is `\n`, `\r\n` or
/// `\r`, and one at the end of the text starts no row. A cell that opens with a double quote runs
/// to the next one that isn't doubled, or to the end of the text without one, and keeps its tabs
/// and line breaks. A quoted empty cell at the very end is a cell, so `""` is one empty cell, as
/// text with nothing in it is no rows.
pub fn from_text(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let mut in_quotes = false;
    // Whether the text after the last tab or line break holds a cell, which `""` does.
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes => match chars.next_if_eq(&'"') {
                Some(quote) => cell.push(quote),
                None => in_quotes = false,
            },
            _ if in_quotes => cell.push(c),
            '"' if cell.is_empty() => (in_quotes, quoted) = (true, true),
            '\t' => {
                row.push(mem::take(&mut cell));
                quoted = false;
            }
            '\n' | '\r' => {
                if c == '\r' {
                    chars.next_if_eq(&'\n');
                }
                row.push(mem::take(&mut cell));
                rows.push(mem::take(&mut row));
                quoted = false;
            }
            _ => cell.push(c),
        }
    }
    if !(row.is_empty() && cell.is_empty() && !quoted) {
        row.push(cell);
        rows.push(row);
    }
    rows
}
