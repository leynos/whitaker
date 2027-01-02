//! Shared lint infrastructure providing attribute helpers, context tracking,
//! path, expression, span, diagnostic, cohesion analysis, and brain
//! type/trait metric collection utilities for Whitaker lints.

pub mod async_trait_hygiene;
pub mod attributes;
pub mod brain_trait_metrics;
pub mod brain_type_metrics;
pub mod complexity_signal;
pub mod context;
pub mod decomposition_advice;
pub mod diagnostics;
pub mod dylint_entry;
pub mod experimental;
pub mod expr;
pub mod i18n;
pub mod lcom4;
pub mod lexical_path;
pub mod node_origin;
pub mod paragraph;
pub mod path;
pub mod rstest;
pub mod span;
pub mod test_support;
pub mod test_support_dead_code;

pub use async_trait_hygiene::{
    AsyncTraitFamilyFacts,
    AsyncTraitFamilyIndex,
    FamilyIndexError,
    FamilyNamingPolicy,
};
pub use attributes::{
    Attribute,
    AttributeKind,
    AttributePath,
    PARSED_ATTRIBUTE_PLACEHOLDER,
    has_test_like_attribute,
    has_test_like_attribute_with,
    outer_attributes,
    split_doc_attributes,
};
pub use brain_trait_metrics::{
    TraitItemKind,
    TraitItemMetrics,
    TraitMetrics,
    TraitMetricsBuilder,
    default_method_cc_sum,
    default_method_count,
    evaluation::{
        BrainTraitDiagnostic,
        BrainTraitDisposition,
        BrainTraitThresholds,
        BrainTraitThresholdsBuilder,
        evaluate_brain_trait,
    },
    required_method_count,
    trait_item_count,
};
pub use brain_type_metrics::{
    CognitiveComplexityBuilder,
    ForeignReferenceSet,
    MethodMetrics,
    TypeMetrics,
    TypeMetricsBuilder,
    brain_methods,
    evaluation::{
        BrainTypeDiagnostic,
        BrainTypeDisposition,
        BrainTypeThresholds,
        BrainTypeThresholdsBuilder,
        evaluate_brain_type,
        format_help,
        format_note,
        format_primary_message,
    },
    foreign_reach_count,
    weighted_methods_count,
};
pub use context::{
    ContextEntry,
    ContextKind,
    in_test_like_context,
    in_test_like_context_with,
    is_in_main_fn,
    is_test_fn,
    is_test_fn_with,
};
pub use decomposition_advice::{
    DecompositionContext,
    DecompositionError,
    DecompositionSuggestion,
    MethodProfile,
    MethodProfileBuilder,
    SubjectKind,
    SuggestedExtractionKind,
    format_diagnostic_note,
    suggest_decomposition,
};
pub use diagnostics::{Applicability, Diagnostic, DiagnosticBuilder, Suggestion, span_lint};
pub use expr::{Expr, def_id_of_expr_callee, is_path_to, recv_is_option_or_result};
pub use i18n::{
    Arguments,
    FALLBACK_LOCALE,
    I18nError,
    LabelResolution,
    LocaleSelection,
    LocaleSource,
    Localizer,
    MessageResolution,
    available_locales,
    branch_phrase,
    get_localizer_for_lint,
    noop_reporter,
    normalize_fluent_output,
    normalize_locale,
    resolve_localizer,
    safe_resolve_label,
    safe_resolve_message_set,
    supports_locale,
};
pub use lcom4::{MethodInfo, MethodInfoBuilder, cohesion_components, collect_method_infos};
pub use node_origin::{ExpansionMark, NodeOrigin, classify};
pub use path::SimplePath;
pub use rstest::{
    ArgAtom,
    ArgFingerprint,
    CalleeShape,
    ExpansionTrace,
    ExprShape,
    LocalSlot,
    ParagraphFingerprint,
    ParagraphNormalizer,
    ParameterBinding,
    RstestDetectionOptions,
    RstestParameter,
    RstestParameterKind,
    SpanRecoveryFrame,
    StmtShape,
    UserEditableSpan,
    classify_rstest_parameter,
    fixture_local_names,
    is_rstest_fixture,
    is_rstest_fixture_with,
    is_rstest_test,
    is_rstest_test_with,
    recover_user_editable_span,
};
pub use span::{SourceLocation, SourceSpan, SpanError, span_line_count, span_to_lines};
