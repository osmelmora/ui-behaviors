mod common;

use std::borrow::Cow;

use common::*;
use ui_behaviors::{Collection, CollectionError, Item, RowKind, audit};

#[test]
fn audit_accepts_lawful_rows() {
    assert_eq!(audit(&rows(FRUIT)), Ok(()));
    assert_eq!(audit(&rows("")), Ok(()));
}

#[test]
fn audit_reports_a_duplicate_key() {
    assert_eq!(
        audit(&rows("Apple, Banana, Apple")),
        Err(CollectionError::DuplicateKey {
            key: "Apple",
            first: 0,
            second: 2
        })
    );
}

struct Skewed;

impl Collection for Skewed {
    type Key = u32;
    fn len(&self) -> usize {
        2
    }
    fn key(&self, index: usize) -> u32 {
        index as u32
    }
    fn label(&self, _: usize) -> Cow<'_, str> {
        Cow::Borrowed("")
    }
    fn index_of(&self, key: &u32) -> Option<usize> {
        Some(*key as usize + 1)
    }
}

#[test]
fn audit_reports_a_broken_index() {
    assert_eq!(
        audit(&Skewed),
        Err(CollectionError::BrokenIndex {
            index: 0,
            found: Some(1)
        })
    );
}

struct Bare(&'static str);

impl Item for Bare {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.0
    }
    fn label(&self) -> &str {
        self.0
    }
}

#[test]
fn a_row_is_a_choice_unless_it_says_otherwise() {
    assert_eq!(Skewed.row_kind(0), RowKind::Choice);
    assert_eq!(vec![Bare("Apple")].row_kind(0), RowKind::Choice);
    assert_eq!([Bare("Apple")][..].row_kind(0), RowKind::Choice);
    let rows = rows("Apple, #Fruit, ~Line");
    assert_eq!(
        [0, 1, 2].map(|i| rows.row_kind(i)),
        [RowKind::Choice, RowKind::GroupHeader, RowKind::Separator],
        "a Vec of items reads each item's kind"
    );
}
