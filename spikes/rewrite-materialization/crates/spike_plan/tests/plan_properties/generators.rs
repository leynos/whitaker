//! Strategies and independent oracles for the plan property tests.
//!
//! Every generated class is counted, so a generator that quietly stopped
//! producing, say, zero-width edits would be visible rather than vacuous.

use std::collections::BTreeSet;

use proptest::prelude::*;
use spike_contract::{
    ByteRange,
    FileEdits,
    SourceMap,
    TextEdit,
    TextEditPlan,
    WorkspaceRelativePath,
};

/// The path every generated plan edits.
const PATH: &str = "src/lib.rs";

pub(super) fn path() -> WorkspaceRelativePath {
    WorkspaceRelativePath::new(PATH)
        .unwrap_or_else(|fault| panic!("the literal path `{PATH}` must be valid: {fault}"))
}

/// Return a source map holding `body` at [`PATH`].
pub(super) fn sources(body: &str) -> SourceMap {
    let mut map = SourceMap::new();
    map.insert(path(), String::from(body));
    map
}

/// Return the declared-path set the generated plans are checked against.
pub(super) fn declared() -> BTreeSet<WorkspaceRelativePath> { [path()].into_iter().collect() }

/// One generated edit, as offsets and a replacement.
#[derive(Clone, Debug)]
pub(super) struct GeneratedEdit {
    start: usize,
    end: usize,
    replacement: String,
}

impl GeneratedEdit {
    /// Convert to the contract's edit type.
    pub(super) fn to_edit(&self) -> TextEdit {
        TextEdit::new(
            ByteRange::new(self.start, self.end),
            self.replacement.clone(),
        )
    }

    /// Return the edit's range as a tuple, for the oracle.
    const fn tuple(&self) -> (usize, usize) { (self.start, self.end) }
}

/// The shape classes a generated plan is recorded under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ShapeClass {
    EmptyPlan,
    Touching,
    ZeroWidth,
    SameStart,
    StrictOverlap,
    OutOfBounds,
    MidCharacter,
    NoOp,
    Identity,
    DuplicateRange,
}

/// A body of up to 64 bytes, mixing ASCII and multi-byte characters.
pub(super) fn body_strategy() -> impl Strategy<Value = String> {
    let pieces = prop::collection::vec(
        prop_oneof![
            Just(String::from("a")),
            Just(String::from("bc")),
            Just(String::from(" ")),
            Just(String::from("é")),
            Just(String::from("日")),
            Just(String::from("\n")),
        ],
        0..=16,
    );
    pieces.prop_map(|parts| parts.concat())
}

/// One edit over a body of `length` bytes, biased toward the interesting cases.
pub(super) fn edit_strategy(length: usize) -> impl Strategy<Value = GeneratedEdit> {
    let bound = length.saturating_add(2);
    let offsets = (0..=bound).prop_map(move |offset| offset.min(bound));
    // `(start, delta, replacement)` keeps the offsets at or under the bound
    // while still reaching out-of-bounds and reversed cases.
    (
        offsets.clone(),
        0..=4usize,
        offsets,
        prop_oneof![
            Just(String::new()),
            Just(String::from("x")),
            Just(String::from("yy")),
            Just(String::from("é")),
        ],
    )
        .prop_map(move |(start, delta, raw_end, replacement)| {
            let clamped = raw_end.max(start.saturating_sub(delta));
            GeneratedEdit {
                start,
                end: if delta == 0 && clamped < start {
                    start
                } else {
                    clamped
                },
                replacement,
            }
        })
}

/// Zero to eight edits over one body.
pub(super) fn plan_strategy() -> impl Strategy<Value = (String, Vec<GeneratedEdit>)> {
    body_strategy().prop_flat_map(|body| {
        let length = body.len();
        let edits = prop::collection::vec(edit_strategy(length), 0..=8);
        (Just(body), edits)
    })
}

/// Build a plan from generated edits.
pub(super) fn plan_of(edits: &[GeneratedEdit]) -> TextEditPlan {
    // `D4` forbids a file entry with no edits, so an empty edit list becomes
    // an empty plan rather than a plan naming the file with nothing to do.
    if edits.is_empty() {
        return TextEditPlan::new(vec![]);
    }
    TextEditPlan::new(vec![FileEdits::new(
        path(),
        edits.iter().map(GeneratedEdit::to_edit).collect(),
    )])
}

/// Classify a plan by the shapes it contains, for the class-count evidence.
pub(super) fn classify(body: &str, edits: &[GeneratedEdit], classes: &mut BTreeSet<ShapeClass>) {
    if edits.is_empty() {
        classes.insert(ShapeClass::EmptyPlan);
    }
    for edit in edits {
        classify_edit(body, edit, classes);
    }
    classify_ranges(edits, classes);
}

/// Record the shape classes one edit exhibits on its own.
pub(super) fn classify_edit(body: &str, edit: &GeneratedEdit, classes: &mut BTreeSet<ShapeClass>) {
    if edit.start > edit.end || edit.end > body.len() {
        classes.insert(ShapeClass::OutOfBounds);
    }
    if edit.start == edit.end {
        classes.insert(ShapeClass::ZeroWidth);
    }
    if edit.start <= edit.end
        && edit.end <= body.len()
        && (!body.is_char_boundary(edit.start) || !body.is_char_boundary(edit.end))
    {
        classes.insert(ShapeClass::MidCharacter);
    }
    if body.get(edit.start..edit.end) == Some(edit.replacement.as_str()) {
        classes.insert(ShapeClass::NoOp);
        if edit.start != edit.end {
            classes.insert(ShapeClass::Identity);
        }
    }
}

/// Record the shape classes the relationships between edits exhibit.
pub(super) fn classify_ranges(edits: &[GeneratedEdit], classes: &mut BTreeSet<ShapeClass>) {
    let mut seen_ranges: BTreeSet<(usize, usize)> = BTreeSet::new();
    for edit in edits {
        if !seen_ranges.insert(edit.tuple()) {
            classes.insert(ShapeClass::DuplicateRange);
        }
    }
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(GeneratedEdit::tuple);
    for pair in sorted.windows(2) {
        let (Some(first), Some(second)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        if first.start == second.start {
            classes.insert(ShapeClass::SameStart);
        } else if first.end == second.start {
            classes.insert(ShapeClass::Touching);
        } else if first.end > second.start {
            classes.insert(ShapeClass::StrictOverlap);
        }
    }
}

/// The independent oracle: is this edit list well formed under `D4`?
pub(super) fn is_well_formed(body: &str, edits: &[TextEdit]) -> bool {
    let length = body.len();
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|edit| (edit.range.start, edit.range.end));
    for edit in &sorted {
        let range = edit.range;
        if range.start > range.end || range.end > length {
            return false;
        }
        if !body.is_char_boundary(range.start) || !body.is_char_boundary(range.end) {
            return false;
        }
        let Some(replaced) = body.get(range.start..range.end) else {
            return false;
        };
        if replaced == edit.replacement {
            return false;
        }
    }
    // Every pair, not just adjacent ones.
    for (index, first) in sorted.iter().enumerate() {
        for second in sorted.iter().skip(index.saturating_add(1)) {
            if first.range.start == second.range.start || first.range.end > second.range.start {
                return false;
            }
        }
    }
    true
}

/// Apply `edits` end to start with string splicing: RFC 0007 §10.2's shape.
pub(super) fn apply_end_to_start(body: &str, edits: &[TextEdit]) -> String {
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|edit| (edit.range.start, edit.range.end));
    let mut output = String::from(body);
    for edit in sorted.iter().rev() {
        output.replace_range(edit.range.start..edit.range.end, &edit.replacement);
    }
    output
}
