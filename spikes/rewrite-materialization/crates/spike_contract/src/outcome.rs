//! The process-boundary payload a backend writes to its outcome file.
//!
//! A backend process writes [`MaterializeOutcome`] to the file named by
//! `--outcome`, never to standard output, so a stray `println!` in a library
//! cannot corrupt it. The harness compares the file's bytes across fresh
//! processes; that comparison is the determinism gate, so the shape is fixed
//! here rather than in either side's code.
//!
//! The version is carried *inside* the payload as well as being the reason to
//! bump it: a report written by an older harness must be able to say why it
//! refused a newer backend's output rather than failing to parse it.
//!
//! [`MaterializeOutcome`] serializes through [`MaterializeOutcomeWire`], a
//! flat struct, because a fieldless enum variant tag is easy to get wrong and
//! a flat record is easy to read in a diff. `error` is the rendered
//! [`crate::error::SpikeError`] itself, so the harness verifies the typed error
//! rather than a rendered message; `diagnostic` is the bounded data beside it.

use serde::{Deserialize, Serialize};

use crate::{
    error::{SpikeError, StableDiagnostic},
    plan::TextEditPlan,
};

/// What a backend process produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MaterializeOutcome {
    /// The backend produced a plan.
    Planned {
        /// The schema version of this payload.
        outcome_schema_version: u16,
        /// The plan, exactly as emitted and not yet canonicalized.
        raw_plan: TextEditPlan,
    },
    /// The backend rejected the intent.
    Rejected {
        /// The schema version of this payload.
        outcome_schema_version: u16,
        /// The typed error the backend returned.
        error: SpikeError,
        /// The bounded data a report records.
        diagnostic: StableDiagnostic,
    },
}

/// The flat wire form of [`MaterializeOutcome`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterializeOutcomeWire {
    /// The schema version of this payload.
    pub outcome_schema_version: u16,
    /// `planned` or `rejected`.
    pub kind: OutcomeKind,
    /// The raw plan, present exactly when `kind` is `planned`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_plan: Option<TextEditPlan>,
    /// The typed error, present exactly when `kind` is `rejected`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<SpikeError>,
    /// The bounded diagnostic, present exactly when `kind` is `rejected`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<StableDiagnostic>,
}

/// Which arm a wire outcome holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeKind {
    /// The backend produced a plan.
    Planned,
    /// The backend rejected the intent.
    Rejected,
}

/// Why a wire outcome could not be converted.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum OutcomeFault {
    /// A `planned` outcome carried no plan.
    #[error("a planned outcome must carry a `raw_plan`")]
    PlannedWithoutPlan,
    /// A `planned` outcome carried rejection fields.
    #[error("a planned outcome must not carry `error` or `diagnostic`")]
    PlannedWithRejection,
    /// A `rejected` outcome carried no error or no diagnostic.
    #[error("a rejected outcome must carry both `error` and `diagnostic`")]
    RejectedIncomplete,
    /// A `rejected` outcome carried a plan.
    #[error("a rejected outcome must not carry a `raw_plan`")]
    RejectedWithPlan,
}

impl MaterializeOutcome {
    /// Return the payload's schema version.
    #[must_use]
    pub const fn schema_version(&self) -> u16 {
        match self {
            Self::Planned {
                outcome_schema_version,
                ..
            }
            | Self::Rejected {
                outcome_schema_version,
                ..
            } => *outcome_schema_version,
        }
    }

    /// Return the raw plan, when the backend produced one.
    #[must_use]
    pub const fn raw_plan(&self) -> Option<&TextEditPlan> {
        match self {
            Self::Planned { raw_plan, .. } => Some(raw_plan),
            Self::Rejected { .. } => None,
        }
    }

    /// Convert to the flat wire form.
    #[must_use]
    pub fn to_wire(&self) -> MaterializeOutcomeWire {
        match self {
            Self::Planned {
                outcome_schema_version,
                raw_plan,
            } => MaterializeOutcomeWire {
                outcome_schema_version: *outcome_schema_version,
                kind: OutcomeKind::Planned,
                raw_plan: Some(raw_plan.clone()),
                error: None,
                diagnostic: None,
            },
            Self::Rejected {
                outcome_schema_version,
                error,
                diagnostic,
            } => MaterializeOutcomeWire {
                outcome_schema_version: *outcome_schema_version,
                kind: OutcomeKind::Rejected,
                raw_plan: None,
                error: Some(error.clone()),
                diagnostic: Some(diagnostic.clone()),
            },
        }
    }
}

impl MaterializeOutcomeWire {
    /// Validate the shape and convert to the typed outcome.
    ///
    /// The conversion refuses a payload whose `kind` disagrees with which
    /// fields it carries. Without that check, a backend that wrote a plan
    /// *and* an error would be read as whichever arm the harness happened to
    /// check first, and a bug in one double would be scored as a plan.
    ///
    /// # Errors
    ///
    /// Returns the [`OutcomeFault`] describing the disagreement.
    pub fn into_outcome(self) -> Result<MaterializeOutcome, OutcomeFault> {
        match self.kind {
            OutcomeKind::Planned => {
                if self.error.is_some() || self.diagnostic.is_some() {
                    return Err(OutcomeFault::PlannedWithRejection);
                }
                let Some(raw_plan) = self.raw_plan else {
                    return Err(OutcomeFault::PlannedWithoutPlan);
                };
                Ok(MaterializeOutcome::Planned {
                    outcome_schema_version: self.outcome_schema_version,
                    raw_plan,
                })
            }
            OutcomeKind::Rejected => {
                if self.raw_plan.is_some() {
                    return Err(OutcomeFault::RejectedWithPlan);
                }
                let (Some(error), Some(diagnostic)) = (self.error, self.diagnostic) else {
                    return Err(OutcomeFault::RejectedIncomplete);
                };
                Ok(MaterializeOutcome::Rejected {
                    outcome_schema_version: self.outcome_schema_version,
                    error,
                    diagnostic,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        OUTCOME_SCHEMA_VERSION,
        capture_name::CaptureName,
        plan::{FileEdits, TextEdit},
        range::ByteRange,
    };

    fn path() -> crate::path::WorkspaceRelativePath {
        crate::path::WorkspaceRelativePath::new("src/lib.rs").expect("the test path is valid")
    }

    fn planned() -> MaterializeOutcome {
        MaterializeOutcome::Planned {
            outcome_schema_version: OUTCOME_SCHEMA_VERSION,
            raw_plan: TextEditPlan::new(vec![FileEdits::new(
                path(),
                vec![TextEdit::new(ByteRange::new(0, 3), "x")],
            )]),
        }
    }

    fn rejected() -> MaterializeOutcome {
        MaterializeOutcome::Rejected {
            outcome_schema_version: OUTCOME_SCHEMA_VERSION,
            error: SpikeError::StaleCapture {
                capture: CaptureName::parse("binding").expect("valid"),
                kind: crate::error::StaleKind::Snippet,
            },
            diagnostic: StableDiagnostic::new(
                "spike.capture.stale.snippet",
                Some(CaptureName::parse("binding").expect("valid")),
                None,
            ),
        }
    }

    #[test]
    fn a_planned_outcome_round_trips() {
        let outcome = planned();
        let wire = outcome.to_wire();
        assert_eq!(
            wire.into_outcome(),
            Ok(outcome.clone()),
            "a planned outcome must round-trip"
        );
        assert_eq!(
            outcome
                .raw_plan()
                .map(crate::plan::TextEditPlan::edit_count),
            Some(1),
            "the raw plan must be reachable"
        );
    }

    #[test]
    fn a_rejected_outcome_round_trips() {
        let outcome = rejected();
        let wire = outcome.to_wire();
        assert_eq!(
            wire.into_outcome(),
            Ok(outcome.clone()),
            "a rejected outcome must round-trip"
        );
        assert!(outcome.raw_plan().is_none(), "a rejection carries no plan");
    }

    #[test]
    fn a_planned_outcome_without_a_plan_is_refused() {
        let mut wire = planned().to_wire();
        wire.raw_plan = None;
        assert_eq!(
            wire.into_outcome(),
            Err(OutcomeFault::PlannedWithoutPlan),
            "a plan arm must carry a plan"
        );
    }

    #[test]
    fn a_planned_outcome_with_rejection_fields_is_refused() {
        let mut wire = planned().to_wire();
        wire.error = Some(SpikeError::StaleCapture {
            capture: CaptureName::parse("binding").expect("valid"),
            kind: crate::error::StaleKind::Snippet,
        });
        assert_eq!(
            wire.into_outcome(),
            Err(OutcomeFault::PlannedWithRejection),
            "a plan arm must not also carry a rejection"
        );
    }

    #[test]
    fn a_rejected_outcome_with_a_plan_is_refused() {
        let mut wire = rejected().to_wire();
        wire.raw_plan = Some(TextEditPlan::default());
        assert_eq!(
            wire.into_outcome(),
            Err(OutcomeFault::RejectedWithPlan),
            "a rejection arm must not carry a plan"
        );
    }

    #[test]
    fn a_rejected_outcome_missing_its_diagnostic_is_refused() {
        let mut wire = rejected().to_wire();
        wire.diagnostic = None;
        assert_eq!(
            wire.into_outcome(),
            Err(OutcomeFault::RejectedIncomplete),
            "a rejection must carry a diagnostic"
        );
    }

    #[test]
    fn the_version_is_carried_on_both_arms() {
        for outcome in [planned(), rejected()] {
            assert_eq!(
                outcome.schema_version(),
                OUTCOME_SCHEMA_VERSION,
                "both arms must carry the schema version"
            );
        }
    }
}
