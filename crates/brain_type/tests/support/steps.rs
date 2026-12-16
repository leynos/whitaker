//! The `Given` and `When` steps of the `brain_type` policy feature.

use brain_type::policy::{
    GateInputs,
    OrderKey,
    PhaseOneMethod,
    SourcePosition,
    SubjectAccumulator,
    admits,
    render,
};
use rstest_bdd_macros::{given, when};
use whitaker_common::Localizer;

use super::world::{
    FindingView,
    MethodSpec,
    ScenarioCapture,
    SubjectSpec,
    World,
    last_segment,
    numbers,
    split_names,
    unquote,
};

/// Install the shipped default configuration.
#[given("the default brain_type configuration")]
fn given_default_configuration(world: &World) { world.borrow_mut().set_settings(|_| {}); }

/// Install a configuration with `wmc_deny` set to zero.
#[given("a brain_type configuration with wmc_deny 0")]
fn given_zero_wmc_deny(world: &World) {
    world
        .borrow_mut()
        .set_settings(|config| config.wmc_deny = 0);
}

/// Install a configuration with the advice cap at three methods.
#[given("a brain_type configuration with max_methods_for_advice 3")]
fn given_advice_cap_three(world: &World) {
    world
        .borrow_mut()
        .set_settings(|config| config.max_methods_for_advice = 3);
}

/// Install a configuration with the advice cap at zero.
#[given("a brain_type configuration with max_methods_for_advice 0")]
fn given_advice_cap_zero(world: &World) {
    world
        .borrow_mut()
        .set_settings(|config| config.max_methods_for_advice = 0);
}

/// Begin `name` as the subject and install the generated method specs.
fn begin_with_methods(world: &World, name: &str, methods: Vec<MethodSpec>) {
    let mut state = world.borrow_mut();
    state.begin_subject(&unquote(name));
    state.set_methods(methods);
}

/// Build a method spec with `complexity` and `lines`.
const fn spec(name: String, complexity: usize, lines: usize) -> MethodSpec {
    MethodSpec {
        name,
        complexity,
        lines,
    }
}

/// Begin a subject with no methods.
#[given("a subject {name} with no methods")]
fn given_subject_without_methods(world: &World, name: String) {
    world.borrow_mut().begin_subject(&unquote(&name));
}

/// Begin a subject with the named methods at zero complexity.
#[given("a subject {name} with methods {methods}")]
fn given_subject_with_methods(world: &World, name: String, methods: String) {
    let specs = split_names(&methods)
        .into_iter()
        .map(|method_name| spec(method_name, 0, 1))
        .collect();
    begin_with_methods(world, &name, specs);
}

/// Begin a subject with twelve methods of the given complexity.
#[given("a subject {name} with twelve methods of complexity {cc}")]
fn given_twelve_methods(world: &World, name: String, cc: usize) {
    let specs = (0..12)
        .map(|index| spec(format!("step{index}"), cc, 10))
        .collect();
    begin_with_methods(world, &name, specs);
}

/// Begin a subject with four methods of the given complexity.
#[given("a subject {name} with four methods of complexity {cc}")]
fn given_four_methods(world: &World, name: String, cc: usize) {
    let specs = (0..4)
        .map(|index| spec(format!("m{index}"), cc, 1))
        .collect();
    begin_with_methods(world, &name, specs);
}

/// Begin a subject whose methods take the given complexities.
#[given("a subject {name} with methods of complexity {ccs}")]
fn given_methods_with_complexities(world: &World, name: String, ccs: String) {
    let specs = numbers(&ccs)
        .into_iter()
        .enumerate()
        .map(|(index, complexity)| spec(format!("m{index}"), complexity, 1))
        .collect();
    begin_with_methods(world, &name, specs);
}

/// Set the named method's complexity and line span.
#[given("the method {name} has complexity {cc} and spans {lines} lines")]
fn given_method_line_count(world: &World, name: String, cc: usize, lines: usize) {
    let subject = unquote(&name);
    let mut state = world.borrow_mut();
    if let Some(method) = state
        .primary()
        .methods
        .iter_mut()
        .find(|method| method.name == subject)
    {
        method.complexity = cc;
        method.lines = lines;
    }
}

/// Set the named methods' complexities.
#[given("the methods {names} have complexity {ccs}")]
fn given_method_complexities(world: &World, names: String, ccs: String) {
    let method_names = split_names(&names);
    let complexities = numbers(&ccs);
    let mut state = world.borrow_mut();
    for (name, cc) in method_names.iter().zip(complexities) {
        if let Some(method) = state
            .primary()
            .methods
            .iter_mut()
            .find(|method| method.name == *name)
        {
            method.complexity = cc;
        }
    }
}

/// Cap every method's line span below the given length.
#[given("no method spans {lines} lines")]
fn given_no_method_spans(world: &World, lines: usize) {
    let mut state = world.borrow_mut();
    for method in &mut state.primary().methods {
        if method.lines >= lines {
            method.lines = lines.saturating_sub(1).max(1);
        }
    }
}

/// Lengthen only the first method of the given complexity.
#[given("only the first method of complexity {cc} spans {lines} lines")]
fn given_only_first_spans(world: &World, cc: usize, lines: usize) {
    let mut state = world.borrow_mut();
    let mut seen = false;
    for method in &mut state.primary().methods {
        if method.complexity == cc && !seen {
            method.lines = lines;
            seen = true;
        }
    }
}

/// Lengthen the first method of the given complexity.
#[given("the method of complexity {cc} spans {lines} lines")]
fn given_first_matching_spans(world: &World, cc: usize, lines: usize) {
    let mut state = world.borrow_mut();
    if let Some(method) = state
        .primary()
        .methods
        .iter_mut()
        .find(|method| method.complexity == cc)
    {
        method.lines = lines;
    }
}

/// Set the subject's LCOM4 component count.
#[given("the methods form {components} cohesion components")]
fn given_components(world: &World, components: usize) { world.borrow_mut().lcom4 = components; }

/// Begin the warned parser subject from the first scenario.
#[given("the warned subject {name} from the first scenario")]
fn given_warned_parser(world: &World, name: String) {
    let mut state = world.borrow_mut();
    state.begin_subject(&unquote(&name));
    let specs = vec![
        MethodSpec {
            name: String::from("parse_all"),
            complexity: 31,
            lines: 96,
        },
        MethodSpec {
            name: String::from("emit"),
            complexity: 20,
            lines: 10,
        },
        MethodSpec {
            name: String::from("reset"),
            complexity: 23,
            lines: 10,
        },
    ];
    state.set_methods(specs);
    state.lcom4 = 2;
}

/// Begin two warned subjects in the given order.
#[given("warned subjects {first} and {second} captured in that order")]
fn given_two_subjects(world: &World, first: String, second: String) {
    let mut state = world.borrow_mut();
    // Each subject needs two receiver methods so LCOM4 reaches the default
    // `lcom4_warn` of 2, and the warn rule is AND-based.
    /// Build one warned subject spec for `def_path`.
    fn subject(def_path: String) -> SubjectSpec {
        let name = last_segment(&def_path);
        SubjectSpec {
            def_path,
            name,
            methods: vec![
                MethodSpec {
                    name: String::from("run"),
                    // 60 clears the default `wmc_warn`; 96 lines with CC 60 is
                    // also a brain method under the default thresholds.
                    complexity: 60,
                    lines: 96,
                },
                MethodSpec {
                    name: String::from("emit"),
                    complexity: 0,
                    lines: 1,
                },
            ],
        }
    }
    state.subjects = vec![subject(unquote(&first)), subject(unquote(&second))];
    state.lcom4 = 2;
}

/// Finalize the recorded subjects and render their findings.
#[when("the subject is finalized")]
fn when_finalized(world: &World) {
    let state = world.borrow();
    let settings = state.settings();
    let components = state.lcom4;

    let mut accumulator: SubjectAccumulator<u32> = SubjectAccumulator::new();
    let mut next_def_index: u32 = 0;
    let mut next_method_index: u32 = 0;
    let mut complexities: Vec<(String, usize)> = Vec::new();

    for subject in &state.subjects {
        accumulator.record(next_def_index).declare(
            next_def_index,
            OrderKey::new(
                subject.def_path.clone(),
                subject.name.clone(),
                SourcePosition::new(1, 1),
                next_def_index,
            ),
        );
        for method in &subject.methods {
            next_method_index = next_method_index.saturating_add(1);
            accumulator
                .record(next_def_index)
                .add_method(PhaseOneMethod::new(
                    next_method_index,
                    method.name.clone(),
                    method.lines,
                    true,
                ));
            complexities.push((method.name.clone(), method.complexity));
        }
        next_def_index = next_def_index.saturating_add(1);
    }

    let final_gate = state.subjects.last().map(|subject| {
        admits(
            GateInputs::from_thresholds(&settings.thresholds),
            subject.methods.len(),
        )
    });

    let mut capture = ScenarioCapture {
        complexities,
        components,
    };
    let findings = accumulator.finalize(settings, &mut capture);
    let localizer = Localizer::new(None);
    let mut views = Vec::new();
    for finding in findings.findings() {
        views.push(FindingView {
            name: finding.order.subject_name.clone(),
            def_path: finding.order.def_path.clone(),
            disposition: finding.disposition,
            metrics: finding.metrics.clone(),
            rendered: render(finding, &localizer),
            advice: finding.advice.clone(),
        });
    }
    drop(state);

    let mut outcome = world.borrow_mut();
    outcome.findings = views;
    outcome.final_gate = final_gate;
}
