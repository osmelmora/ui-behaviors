use ui_behaviors::tsv::{from_text, to_text};

fn rows(cells: &[&[&str]]) -> Vec<Vec<String>> {
    (cells.iter())
        .map(|row| row.iter().map(|cell| (*cell).to_owned()).collect())
        .collect()
}

#[test]
fn cells_join_with_tabs_and_rows_with_line_breaks() {
    for (cells, text) in [
        (rows(&[&["one"]]), "one"),
        (rows(&[&["00", "01"], &["10", "11"]]), "00\t01\n10\t11"),
        (rows(&[&["", "b", ""], &["", "", ""]]), "\tb\t\n\t\t"),
        (rows(&[&["00"], &["a \"b\"\tc"]]), "00\n\"a \"\"b\"\"\tc\""),
        (rows(&[&["two\nlines", "a\rb"]]), "\"two\nlines\"\t\"a\rb\""),
        (rows(&[&["5' 11\"", "it's"]]), "\"5' 11\"\"\"\tit's"),
    ] {
        assert_eq!(to_text(&cells), text);
    }
}

#[test]
fn text_made_from_cells_reads_back_as_the_same_cells() {
    for cells in [
        rows(&[]),
        rows(&[&[""]]),
        rows(&[&["", ""]]),
        rows(&[&["5"], &[""]]),
        rows(&[&[""], &[""], &[""]]),
        rows(&[&["", "x"], &["y", ""]]),
        rows(&[&["\""], &["\"\""]]),
        rows(&[&["\"quoted\"", "ends in \""], &["\t", "\n"]]),
        rows(&[&["\r\n", " spaced "], &["Zürich 🏔", "日本"]]),
        rows(&[&["one"], &["two", "three"]]),
    ] {
        assert_eq!(from_text(&to_text(&cells)), cells, "{:?}", to_text(&cells));
    }
}

#[test]
fn a_spreadsheets_text_reads_as_its_cells() {
    let text = "Item\tNote\tJan\r\nRent\t\"two\nlines\"\t1200\r\nFood\t\"3\"\" pan\"\t\r\n";
    assert_eq!(
        from_text(text),
        [
            ["Item", "Note", "Jan"],
            ["Rent", "two\nlines", "1200"],
            ["Food", "3\" pan", ""],
        ]
    );
}

#[test]
fn any_line_break_ends_a_row_and_a_last_one_starts_none() {
    for text in ["1\t2\n3\t4", "1\t2\r\n3\t4\r\n", "1\t2\r3\t4\r"] {
        assert_eq!(from_text(text), [["1", "2"], ["3", "4"]], "{text:?}");
    }
    assert_eq!(from_text("1\n\n2\n\n"), [["1"], [""], ["2"], [""]]);
    assert_eq!(from_text("\r\n"), [[""]], "a spreadsheet's one empty cell");
    assert!(from_text("").is_empty());
}

#[test]
fn a_quote_opens_a_cell_only_at_its_start() {
    assert_eq!(from_text("6\" pan\tx"), [["6\" pan", "x"]]);
    assert_eq!(from_text("\"a\"b\tc"), [["ab", "c"]]);
    assert_eq!(
        from_text("\"open\tto\nthe end"),
        [["open\tto\nthe end"]],
        "with no closing quote"
    );
}

#[test]
fn a_quoted_empty_cell_at_the_end_is_a_cell() {
    assert_eq!(from_text("\"\""), rows(&[&[""]]));
    assert_eq!(from_text("previous\r\n\"\""), rows(&[&["previous"], &[""]]));
    assert_eq!(from_text("a\t\"\""), rows(&[&["a", ""]]));
    assert!(from_text("").is_empty());
    assert_eq!(from_text("a\n"), rows(&[&["a"]]));
}
