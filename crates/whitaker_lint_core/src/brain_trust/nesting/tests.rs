//! Property and example tests for balanced nesting (VP-N).
//!
//! The reference score is
//! `sum over authored nodes v of base(v) + [nests(v)] * authored_nesting_ancestors(v)`.
//! A generated level neither charges nor counts as an ancestor, which is what
//! makes macro output transparent to the score.

use proptest::prelude::*;
use whitaker_common::brain_type_metrics::ForeignReferenceSet;

use super::{HasSinks, NestingScope};
use crate::brain_trust::{CcEvent, MethodDeclaration, MethodSinks};

/// A visitor holding the sinks, as the HIR adapter does.
struct TestVisitor {
    sinks: MethodSinks,
}

impl TestVisitor {
    /// Build a visitor with sinks declaring a bodied `visit` method.
    fn new() -> Self {
        Self {
            sinks: MethodSinks::declare(&MethodDeclaration::new("visit", true, Vec::new())),
        }
    }
}

impl HasSinks for TestVisitor {
    /// Borrow the visitor's sinks.
    fn sinks(&mut self) -> &mut MethodSinks { &mut self.sinks }
}

/// One node in a generated event tree.
#[derive(Clone, Debug)]
struct Node {
    event: CcEvent,
    generated: bool,
    children: Vec<Self>,
}

/// Generate an arbitrary complexity event.
fn arb_event() -> impl Strategy<Value = CcEvent> {
    prop_oneof![
        Just(CcEvent::Structural),
        Just(CcEvent::StructuralNested),
        Just(CcEvent::StructuralDepth),
        Just(CcEvent::Hybrid),
        Just(CcEvent::Fundamental),
        Just(CcEvent::NestingOnly),
    ]
}

/// Generate an arbitrary tree of events.
fn arb_tree() -> impl Strategy<Value = Node> {
    let leaf = (arb_event(), any::<bool>()).prop_map(|(event, generated)| Node {
        event,
        generated,
        children: Vec::new(),
    });
    leaf.prop_recursive(6, 64, 4, |inner| {
        (
            arb_event(),
            any::<bool>(),
            prop::collection::vec(inner, 0..=3),
        )
            .prop_map(|(event, generated, children)| Node {
                event,
                generated,
                children,
            })
    })
}

/// Walk a node with the same event-to-scope mapping the HIR visitor uses.
///
/// Only the constructs that open a nesting level take a scope. A `Structural`
/// charge (`?`) or a `Fundamental` run (`&&`/`||`, `break`, `continue`) adds
/// its increment without nesting its operands, which is the rule the reference
/// score below states.
fn walk(visitor: &mut TestVisitor, node: &Node) {
    match node.event {
        CcEvent::Structural | CcEvent::StructuralDepth | CcEvent::Fundamental => {
            visitor.sinks.on_cc(node.event, node.generated);
            for child in &node.children {
                walk(visitor, child);
            }
        }
        CcEvent::NestingOnly => {
            let mut scope = NestingScope::nested_only(visitor, node.generated);
            for child in &node.children {
                walk(&mut scope, child);
            }
        }
        CcEvent::StructuralNested | CcEvent::Hybrid => {
            let mut scope = NestingScope::enter(visitor, node.event, node.generated);
            for child in &node.children {
                walk(&mut scope, child);
            }
        }
    }
}

/// The reference score for a tree.
fn reference_score(node: &Node, authored_ancestors: usize) -> usize {
    if node.generated {
        return node
            .children
            .iter()
            .map(|child| reference_score(child, authored_ancestors))
            .sum();
    }
    let base = match node.event {
        CcEvent::Structural
        | CcEvent::StructuralNested
        | CcEvent::StructuralDepth
        | CcEvent::Hybrid
        | CcEvent::Fundamental => 1,
        CcEvent::NestingOnly => 0,
    };
    let nesting_penalty = match node.event {
        CcEvent::StructuralNested | CcEvent::StructuralDepth => authored_ancestors,
        CcEvent::Structural | CcEvent::Hybrid | CcEvent::Fundamental | CcEvent::NestingOnly => 0,
    };
    let nests = match node.event {
        CcEvent::Structural | CcEvent::StructuralDepth | CcEvent::Fundamental => false,
        CcEvent::StructuralNested | CcEvent::Hybrid | CcEvent::NestingOnly => true,
    };
    let child_ancestors = authored_ancestors + usize::from(nests);
    base + nesting_penalty
        + node
            .children
            .iter()
            .map(|child| reference_score(child, child_ancestors))
            .sum::<usize>()
}

/// Whether a tree contains an authored node at depth at least `depth`.
fn has_authored_depth(node: &Node, depth: usize) -> bool {
    if !node.generated && depth >= 3 {
        return true;
    }
    let nests = matches!(
        node.event,
        CcEvent::StructuralNested | CcEvent::Hybrid | CcEvent::NestingOnly
    );
    let next = if node.generated || !nests {
        depth
    } else {
        depth + 1
    };
    node.children
        .iter()
        .any(|child| has_authored_depth(child, next))
}

proptest! {
    /// The builder's score equals the reference, and the stack is balanced.
    #[test]
    fn score_matches_the_reference_and_never_panics(tree in arb_tree()) {
        let mut visitor = TestVisitor::new();
        walk(&mut visitor, &tree);
        let captured = visitor.sinks.finish(&mut ForeignReferenceSet::new());
        prop_assert_eq!(captured.cognitive_complexity, reference_score(&tree, 0));
    }
}

/// Check the walker fixtures reach real authored depth.
#[test]
fn the_walker_exercises_real_depth() {
    // Non-vacuity for VP-N: at least one generated case reaches authored depth
    // three, and at least one mixes a generated level between authored levels.
    let deep = Node {
        event: CcEvent::StructuralNested,
        generated: false,
        children: vec![Node {
            event: CcEvent::StructuralNested,
            generated: false,
            children: vec![Node {
                event: CcEvent::StructuralNested,
                generated: false,
                children: vec![Node {
                    event: CcEvent::StructuralNested,
                    generated: false,
                    children: Vec::new(),
                }],
            }],
        }],
    };
    assert!(
        has_authored_depth(&deep, 0),
        "the fixture must reach authored depth three"
    );

    let mixed = Node {
        event: CcEvent::StructuralNested,
        generated: false,
        children: vec![Node {
            // The generated middle node must take the scoping arm, so the
            // fixture fails if a generated scope ever raises the effective
            // depth for its authored descendant.
            event: CcEvent::StructuralNested,
            generated: true,
            children: vec![Node {
                event: CcEvent::StructuralNested,
                generated: false,
                children: Vec::new(),
            }],
        }],
    };
    let mut visitor = TestVisitor::new();
    walk(&mut visitor, &mixed);
    let captured = visitor.sinks.finish(&mut ForeignReferenceSet::new());
    assert_eq!(
        captured.cognitive_complexity, 3,
        "outer 1, generated 0, inner 1 + authored depth 1"
    );
}

/// Check a nesting-only node charges nothing but nests its children.
#[test]
fn a_nesting_only_node_charges_nothing_but_nests() {
    let tree = Node {
        event: CcEvent::NestingOnly,
        generated: false,
        children: vec![Node {
            event: CcEvent::StructuralNested,
            generated: false,
            children: Vec::new(),
        }],
    };
    let mut visitor = TestVisitor::new();
    walk(&mut visitor, &tree);
    let captured = visitor.sinks.finish(&mut ForeignReferenceSet::new());
    assert_eq!(
        captured.cognitive_complexity, 2,
        "the closure charges nothing, the inner if charges 1 + depth 1"
    );
}
