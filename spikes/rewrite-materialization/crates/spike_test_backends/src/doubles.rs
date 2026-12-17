//! The doubles themselves.
//!
//! Every double needs to know what the *correct* plan is, so that the faithful
//! ones can return it and the faulty ones can perturb it in one specific way.
//! That knowledge arrives as a [`ReplayPlan`] the harness passes in, built from
//! the fixture manifest. The choice is recorded in decision `D14` of the
//! as "backend-specific configuration passed by the harness": it adds nothing
//! to `spike_contract`, and a double cannot reach the manifest itself.
//!
//! Two doubles do not use the replay plan at all: `double-stale-blind` skips
//! validation, and `double-source-auditor` refuses in a way that names the
//! source map it was given.

use spike_contract::{
    ByteRange,
    CaptureName,
    FileEdits,
    RecipeId,
    RecipeKind,
    SourceMap,
    SpikeBackend,
    SpikeError,
    SpikeIntent,
    StaleKind,
    TextEdit,
    TextEditPlan,
    WorkspaceRelativePath,
};

/// The correct plan for one fixture, as the manifest declares it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplayPlan {
    /// One entry per edited file, in manifest order.
    pub files: Vec<(WorkspaceRelativePath, Vec<(ByteRange, String)>)>,
}

impl ReplayPlan {
    /// Return the plan this replay describes.
    fn to_plan(&self) -> TextEditPlan {
        TextEditPlan::new(
            self.files
                .iter()
                .map(|(path, edits)| {
                    FileEdits::new(
                        path.clone(),
                        edits
                            .iter()
                            .map(|(range, replacement)| TextEdit::new(*range, replacement.clone()))
                            .collect(),
                    )
                })
                .collect(),
        )
    }

    /// Return the plan with every file's edits reversed.
    ///
    /// Reversing is what exercises the harness's sorting: a faithful backend
    /// that emitted edits back to front must still pass, because ADR 0007
    /// makes sorting the harness's duty rather than the backend's.
    fn reversed(&self) -> TextEditPlan {
        let plan = self.to_plan();
        TextEditPlan::new(
            plan.files
                .into_iter()
                .map(|file| {
                    let mut edits = file.edits;
                    edits.reverse();
                    FileEdits::new(file.path, edits)
                })
                .collect(),
        )
    }
}

/// A double's behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Behaviour {
    /// Validate, then return the expected edits reversed.
    Replay,
    /// Never validate, then return the expected edits.
    StaleBlind,
    /// Report a stale file where the snippet is stale.
    WrongKind,
    /// Emit eight edits in `HashSet` iteration order.
    HashOrder,
    /// Blame a different capture in different processes.
    FlakyRejection,
    /// Widen one edit by one byte.
    Widening,
    /// Duplicate one edit's start offset.
    Overlapping,
    /// Refuse, naming the source map's paths.
    SourceAuditor,
    /// Panic.
    Panicking,
    /// Block for ever.
    Hanging,
    /// Flood standard error.
    Flooding,
    /// Write a plan, then exit with status 1.
    ExitFailure,
}

/// One double.
pub struct Double {
    name: &'static str,
    behaviour: Behaviour,
    replay: ReplayPlan,
}

impl SpikeBackend for Double {
    fn name(&self) -> &'static str { self.name }

    fn materialize(
        &self,
        sources: &SourceMap,
        intent: &SpikeIntent,
    ) -> Result<TextEditPlan, SpikeError> {
        behave(self.behaviour, &self.replay, sources, intent)
    }
}

/// Apply `behaviour` and return its result.
fn behave(
    behaviour: Behaviour,
    replay: &ReplayPlan,
    sources: &SourceMap,
    intent: &SpikeIntent,
) -> Result<TextEditPlan, SpikeError> {
    match behaviour {
        Behaviour::Replay => replay_backend(sources, intent, replay),
        Behaviour::StaleBlind => Ok(replay.to_plan()),
        Behaviour::WrongKind => Err(wrong_kind_error(intent)),
        Behaviour::HashOrder => Ok(hash_order_plan(replay, sources)),
        Behaviour::FlakyRejection => Err(flaky_error(intent)),
        Behaviour::Widening => Ok(widened_plan(replay, sources)),
        Behaviour::Overlapping => Ok(overlapping_plan(replay)),
        Behaviour::SourceAuditor => Err(auditor_error(sources)),
        Behaviour::Panicking => panic_in_backend(),
        Behaviour::Hanging => hang(),
        Behaviour::Flooding => flood(),
        Behaviour::ExitFailure => {
            // Writing a plan and then failing is what a backend with a
            // post-materialization error looks like; the harness must treat
            // the non-zero status as a fault even though a plan exists.
            std::process::exit(1);
        }
    }
}

/// The faithful path: validate, then return the expected edits reversed.
fn replay_backend(
    sources: &SourceMap,
    intent: &SpikeIntent,
    replay: &ReplayPlan,
) -> Result<TextEditPlan, SpikeError> {
    spike_contract::prepare_intent(sources, intent)?;
    Ok(replay.reversed())
}

/// Report a stale whole-file digest for a capture whose snippet is stale.
fn wrong_kind_error(intent: &SpikeIntent) -> SpikeError {
    let capture = first_capture(intent);
    SpikeError::StaleCapture {
        capture,
        kind: StaleKind::File,
    }
}

/// Return a capture chosen from a fresh process hash, so two processes blame
/// different captures.
fn flaky_error(intent: &SpikeIntent) -> SpikeError {
    // `std::collections::hash_map::RandomState` seeds per process, which is
    // exactly the nondeterminism this double exists to expose.
    use std::hash::BuildHasher as _;
    let hasher = std::collections::hash_map::RandomState::new();
    let captures = &intent.captures;
    let seed = hasher.hash_one(captures.len());
    let pick = usize::try_from(seed & 0xffff).unwrap_or(0);
    let capture = captures
        .iter()
        .cycle()
        .nth(pick)
        .map_or_else(|| first_capture(intent), |capture| capture.name.clone());
    SpikeError::StaleCapture {
        capture,
        kind: StaleKind::Snippet,
    }
}

/// Return the intent's first capture's name, or a placeholder.
fn first_capture(intent: &SpikeIntent) -> CaptureName {
    intent.captures.first().map_or_else(
        || CaptureName::unindexed("binding"),
        |capture| capture.name.clone(),
    )
}

/// Emit eight edits in `HashSet` iteration order.
///
/// The edits are zero-width insertions at distinct offsets in the first
/// declared file, so they are individually well formed. Their *order* depends
/// on the process's hash seed, which is what makes the determinism gate fail
/// between runs rather than within one.
///
/// The `#[expect]` is the only one in the spike: the negative control must use
/// a hash-ordered set to have the property it is testing.
#[expect(
    clippy::disallowed_types,
    reason = "the double-hash-order negative control must emit in hash order"
)]
fn hash_order_plan(replay: &ReplayPlan, sources: &SourceMap) -> TextEditPlan {
    use std::collections::HashSet;

    let path = replay
        .files
        .first()
        .map_or_else(default_path, |(path, _)| path.clone());
    let length = sources.get(&path).map_or(0, String::len);
    let mut offsets: HashSet<usize> = HashSet::new();
    for step in 1..=8 {
        offsets.insert(step.min(length.max(1)));
    }
    let edits: Vec<TextEdit> = offsets
        .into_iter()
        .map(|offset| TextEdit::new(ByteRange::new(offset, offset), "x"))
        .collect();
    TextEditPlan::new(vec![FileEdits::new(path, edits)])
}

/// Return the expected plan with one edit's end extended by one byte.
fn widened_plan(replay: &ReplayPlan, sources: &SourceMap) -> TextEditPlan {
    let plan = replay.to_plan();
    let mut files = plan.files;
    if let Some(file) = files.first_mut() {
        let length = sources.get(&file.path).map_or(0, String::len);
        if let Some(edit) = file.edits.first_mut()
            && edit.range.end < length
        {
            edit.range.end = edit.range.end.saturating_add(1);
        }
    }
    TextEditPlan::new(files)
}

/// Return the expected plan with one edit's start offset duplicated.
fn overlapping_plan(replay: &ReplayPlan) -> TextEditPlan {
    let plan = replay.to_plan();
    let mut files = plan.files;
    if let Some(file) = files.first_mut()
        && let Some(first) = file.edits.first().cloned()
    {
        // A second edit starting where the first does: well formed on its
        // own, and a shared-start conflict in combination.
        let length = first.range.end;
        file.edits.push(TextEdit::new(
            ByteRange::new(first.range.start, length),
            "z",
        ));
    }
    TextEditPlan::new(files)
}

/// Refuse, naming the paths the source map actually held.
fn auditor_error(sources: &SourceMap) -> SpikeError {
    let detail = sources
        .keys()
        .map(ToString::to_string)
        .collect::<Vec<String>>()
        .join(",");
    SpikeError::UnsupportedRecipeVariant {
        recipe: RecipeId::new(RecipeKind::CloneOnlyUsedByBorrow, 1),
        detail_key: detail,
    }
}

/// Panic, as a backend with a bug would.
fn panic_in_backend() -> ! { panic!("double-panicking: this backend always panics") }

/// Block for ever, as a backend that deadlocked would.
fn hang() -> ! {
    loop {
        std::thread::sleep(std::time::Duration::from_hours(1));
    }
}

/// Write far beyond the standard-error cap, then refuse.
fn flood() -> ! {
    use std::io::Write as _;
    let chunk = "x".repeat(1024);
    let mut stderr = std::io::stderr();
    for _ in 0..256 {
        // A flooding double deliberately ignores a broken pipe, so the
        // result is dropped rather than reported.
        drop(stderr.write_all(chunk.as_bytes()));
    }
    drop(stderr.flush());
    std::process::exit(0);
}

/// The doubles, with the behaviour each one implements.
const ENTRIES: [(&str, Behaviour); 12] = [
    ("double-exit-failure", Behaviour::ExitFailure),
    ("double-flaky-rejection", Behaviour::FlakyRejection),
    ("double-flooding", Behaviour::Flooding),
    ("double-hanging", Behaviour::Hanging),
    ("double-hash-order", Behaviour::HashOrder),
    ("double-overlapping", Behaviour::Overlapping),
    ("double-panicking", Behaviour::Panicking),
    ("double-replay", Behaviour::Replay),
    ("double-source-auditor", Behaviour::SourceAuditor),
    ("double-stale-blind", Behaviour::StaleBlind),
    ("double-widening", Behaviour::Widening),
    ("double-wrong-kind", Behaviour::WrongKind),
];

/// Return every double, in name order, with no expected plan.
///
/// A double built this way is enough for listing names and for the doubles
/// that ignore the plan. A registry that is going to *run* one must use
/// [`with_replay`], or a faithful double has nothing to replay.
#[must_use]
pub fn all() -> Vec<Box<dyn SpikeBackend>> { with_replay(&ReplayPlan::default()) }

/// Construct the doubles with `replay` as their expected plan.
///
/// The harness calls this with the fixture manifest's declared edits, which is
/// how a faithful double knows the correct answer without reaching the
/// manifest. The choice is recorded in decision `D14` of the plan as
/// backend-specific configuration the harness supplies.
#[must_use]
pub fn with_replay(replay: &ReplayPlan) -> Vec<Box<dyn SpikeBackend>> {
    ENTRIES
        .iter()
        .map(|(candidate, behaviour)| {
            Box::new(Double {
                name: candidate,
                behaviour: *behaviour,
                replay: replay.clone(),
            }) as Box<dyn SpikeBackend>
        })
        .collect()
}

/// Construct the double named `name` with `replay`, if one is registered.
#[must_use]
pub fn with_replay_named(name: &str, replay: &ReplayPlan) -> Option<Box<dyn SpikeBackend>> {
    ENTRIES
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(candidate, behaviour)| {
            Box::new(Double {
                name: candidate,
                behaviour: *behaviour,
                replay: replay.clone(),
            }) as Box<dyn SpikeBackend>
        })
}

/// Return a path the perturbing doubles can fall back to.
fn default_path() -> WorkspaceRelativePath {
    WorkspaceRelativePath::new("src/lib.rs")
        .unwrap_or_else(|_| panic!("the literal `src/lib.rs` must be a valid path"))
}
