//! Rendering of lowered statement facts for the UI harness.
//!
//! The renderer is test-facing: it produces the text a snapshot pins, using
//! fixture-relative line numbers and per-body first-appearance ordinals so a
//! shadowed local is distinguishable without exposing spans or compiler ids.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustc_hir::{HirId, ItemLocalId};
use rustc_lint::LateContext;
use rustc_span::Span;
use whitaker_common::paragraph::{
    GuardKind,
    GuardSet,
    MutationKind,
    MutationKinds,
    StmtForm,
    StmtIo,
};

use crate::stmt_io::{BlockIo, StmtEntry};

/// Renders every lowered block of one body, or nothing when none were listed.
pub(crate) fn render_body(cx: &LateContext<'_>, kind: &str, blocks: &[BlockIo]) -> String {
    if blocks.is_empty() {
        return String::new();
    }
    let names = NameTable::new(cx, blocks);
    let mut output = String::new();
    if let Some(first) = blocks.first() {
        let line = line_of(cx, first.span);
        let header = format!("body {kind} L{line}\n");
        output.push_str(&header);
    }
    for block in blocks {
        output.push_str(&render_block(cx, &names, block));
    }
    output
}

/// Renders a block's well-formedness status token.
///
/// Kept separate from [`render_block`] so the violation path can be tested
/// without a `LateContext`. A clean block reads `ok`; otherwise the
/// violations are joined in the order they were recorded, which keeps the
/// rendered text deterministic.
fn block_status(violations: &[String]) -> String {
    if violations.is_empty() {
        String::from("ok")
    } else {
        format!("violated({})", violations.join(","))
    }
}

/// Renders one block and its statements.
fn render_block(cx: &LateContext<'_>, names: &NameTable, block: &BlockIo) -> String {
    let status = block_status(&block.violations);
    let line = line_of(cx, block.span);
    let mut output = format!("block L{line} wf={status}\n");
    for entry in block.stmts.iter().flatten() {
        output.push_str(&render_entry(cx, names, "", entry));
    }
    if let Some(tail) = &block.tail {
        output.push_str(&render_entry(cx, names, "tail ", tail));
    }
    output
}

/// Renders one statement or tail entry.
fn render_entry(
    cx: &LateContext<'_>,
    names: &NameTable,
    prefix: &str,
    entry: &StmtEntry,
) -> String {
    let io = &entry.io;
    let line = line_of(cx, entry.span);
    let form = form_token(names, io.form());
    let defs = render_locals(names, io.defs());
    let kills = render_locals(names, io.kills());
    let uses = render_locals(names, io.uses());
    let muts = render_muts(names, io.muts());
    let guards = render_guards(io.guards());
    format!(
        "{prefix}L{line} {form} defs={defs} kills={kills} uses={uses} muts={muts} \
         guards={guards}\n"
    )
}

/// Renders a statement's form.
fn form_token(names: &NameTable, form: StmtForm<ItemLocalId>) -> String {
    match form {
        StmtForm::SimpleLet {
            binding,
            is_ascribed,
        } => {
            let (name, ordinal) = names.key(binding);
            if is_ascribed {
                format!("let-ascribed({name}#{ordinal})")
            } else {
                format!("let({name}#{ordinal})")
            }
        }
        StmtForm::PatternLet => String::from("pattern-let"),
        StmtForm::Expr => String::from("expr"),
        StmtForm::Semi => String::from("semi"),
        StmtForm::Item => String::from("item"),
    }
}

/// Renders a sorted set of locals.
fn render_locals(names: &NameTable, locals: &BTreeSet<ItemLocalId>) -> String {
    let mut rendered: Vec<(String, usize)> = locals.iter().map(|local| names.key(*local)).collect();
    rendered.sort();
    let text = rendered
        .iter()
        .map(|(name, ordinal)| format!("{name}#{ordinal}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{text}]")
}

/// Renders a local-to-kinds mutation map in local order.
fn render_muts(names: &NameTable, muts: &BTreeMap<ItemLocalId, MutationKinds>) -> String {
    let rendered: BTreeMap<(String, usize), String> = muts
        .iter()
        .map(|(local, kinds)| (names.key(*local), render_mutation_kinds(*kinds)))
        .collect();
    let text = rendered
        .into_iter()
        .map(|((name, ordinal), kinds)| format!("{name}#{ordinal}:{kinds}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{text}]")
}

/// Renders the ways one local is modified.
fn render_mutation_kinds(kinds: MutationKinds) -> String {
    kinds
        .iter()
        .map(mutation_kind_token)
        .collect::<Vec<_>>()
        .join("+")
}

/// Renders one mutation kind.
const fn mutation_kind_token(kind: MutationKind) -> &'static str {
    match kind {
        MutationKind::CompoundAssign => "compound",
        MutationKind::ProjectionWrite => "projection",
        MutationKind::MutBorrow => "borrow",
        MutationKind::MethodReceiver => "receiver",
    }
}

/// Renders a guard set.
fn render_guards(guards: GuardSet) -> String {
    let text = guards
        .iter()
        .map(guard_token)
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{text}]")
}

/// Renders one guard kind.
const fn guard_token(kind: GuardKind) -> &'static str {
    match kind {
        GuardKind::Branch => "branch",
        GuardKind::Loop => "loop",
        GuardKind::EscapingExit => "escaping-exit",
        GuardKind::Diverging => "diverging",
        GuardKind::Await => "await",
        GuardKind::Closure => "closure",
        GuardKind::AsyncBlock => "async-block",
        GuardKind::LetElse => "let-else",
        GuardKind::MacroGenerated => "macro",
        GuardKind::ExternalMacroGenerated => "external-macro",
    }
}

/// Returns the one-based source line of a span's call site.
///
/// A macro-generated statement's own span can point into the macro
/// definition, so the line is taken from the source call site, which keeps
/// every reported line fixture-relative.
fn line_of(cx: &LateContext<'_>, span: Span) -> usize {
    let callsite = span.source_callsite();
    cx.tcx.sess.source_map().lookup_char_pos(callsite.lo()).line
}

/// Maps every local in one body to its rendered name and shadowing ordinal.
struct NameTable {
    keys: HashMap<ItemLocalId, (String, usize)>,
}

impl NameTable {
    /// Builds the table for one body's locals.
    fn new(cx: &LateContext<'_>, blocks: &[BlockIo]) -> Self {
        let owner = blocks.first().map(|block| block.hir_id.owner);
        let mut grouped: BTreeMap<String, Vec<ItemLocalId>> = BTreeMap::new();
        for local in all_locals(blocks) {
            let name = owner
                .and_then(|owner_id| {
                    cx.tcx.hir_opt_name(HirId {
                        owner: owner_id,
                        local_id: local,
                    })
                })
                .map_or_else(|| String::from("_"), |symbol| symbol.to_string());
            grouped.entry(name).or_default().push(local);
        }
        let mut keys = HashMap::new();
        for (name, mut locals) in grouped {
            locals.sort();
            for (ordinal, local) in locals.into_iter().enumerate() {
                keys.insert(local, (name.clone(), ordinal));
            }
        }
        Self { keys }
    }

    /// Returns a local's rendered name and ordinal.
    fn key(&self, local: ItemLocalId) -> (String, usize) {
        self.keys
            .get(&local)
            .map_or_else(|| (String::from("_"), 0), Clone::clone)
    }
}

/// Collects every local mentioned by any statement of a body.
fn all_locals(blocks: &[BlockIo]) -> BTreeSet<ItemLocalId> {
    let mut locals = BTreeSet::new();
    for block in blocks {
        for entry in block.stmts.iter().flatten().chain(block.tail.iter()) {
            add_entry_locals(entry, &mut locals);
        }
    }
    locals
}

/// Adds the locals one entry mentions.
fn add_entry_locals(entry: &StmtEntry, locals: &mut BTreeSet<ItemLocalId>) {
    let io: &StmtIo<ItemLocalId> = &entry.io;
    locals.extend(io.defs().iter().copied());
    locals.extend(io.kills().iter().copied());
    locals.extend(io.uses().iter().copied());
    locals.extend(io.muts().keys().copied());
}

#[cfg(test)]
mod tests {
    //! Unit tests for the renderer's pure formatting helpers.

    use super::block_status;

    /// Verifies that a clean block reads `ok`.
    #[test]
    fn a_clean_block_reads_ok() {
        assert_eq!(block_status(&[]), "ok");
    }

    /// Verifies that violations are joined in recorded order.
    #[test]
    fn violations_are_joined_in_recorded_order() {
        let violations = [
            String::from("defined-and-used"),
            String::from("use-before-def:2"),
        ];

        assert_eq!(
            block_status(&violations),
            "violated(defined-and-used,use-before-def:2)"
        );
    }
}
