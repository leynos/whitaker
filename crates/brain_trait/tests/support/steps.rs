//! The `Given` and `When` steps of the `brain_trait` policy feature.

use brain_trait::policy::{
    GateInputs,
    OrderKey,
    PhaseOneItem,
    SourcePosition,
    SubjectAccumulator,
    admits,
    render,
};
use rstest_bdd_macros::{given, when};
use whitaker_common::Localizer;

use super::world::{
    DefaultSpec,
    FindingView,
    ScenarioCapture,
    SubjectSpec,
    World,
    last_segment,
    split_list,
    unquote,
};

/// Install the shipped default configuration.
#[given("the default brain_trait configuration")]
fn given_default_configuration(world: &World) { world.borrow_mut().set_settings(|_| {}); }

/// Install a configuration with the advice cap at two methods.
#[given("a brain_trait configuration with max_methods_for_advice 2")]
fn given_advice_cap_two(world: &World) {
    world
        .borrow_mut()
        .set_settings(|config| config.max_methods_for_advice = 2);
}

/// Install a configuration with the advice cap at zero.
#[given("a brain_trait configuration with max_methods_for_advice 0")]
fn given_advice_cap_zero(world: &World) {
    world
        .borrow_mut()
        .set_settings(|config| config.max_methods_for_advice = 0);
}

/// Install a configuration with path and crate exclusions.
#[given("a brain_trait configuration with excluded_paths {paths} and excluded_crates {crates}")]
fn given_exclusions(world: &World, paths: String, crates: String) {
    world.borrow_mut().set_settings(|config| {
        config.excluded_paths = split_list(&paths)
            .into_iter()
            .map(|entry| unquote(&entry))
            .collect();
        config.excluded_crates = split_list(&crates)
            .into_iter()
            .map(|entry| unquote(&entry))
            .collect();
    });
}

/// Build a subject with the given required and default method counts.
fn subject_with(name: &str, required: usize, defaults: usize) -> SubjectSpec {
    let default_specs = (0..defaults)
        .map(|index| DefaultSpec {
            name: format!("d{index}"),
            complexity: 0,
            generated: false,
        })
        .collect();
    SubjectSpec {
        def_path: format!("demo::{name}"),
        crate_name: String::from("demo"),
        name: name.to_owned(),
        required,
        defaults: default_specs,
        associated_types: 0,
        associated_consts: 0,
    }
}

/// Begin a trait with the given method counts.
#[given("a trait {name} with {required} required methods and {defaults} defaults")]
fn given_trait(world: &World, name: String, required: usize, defaults: usize) {
    let subject = subject_with(&unquote(&name), required, defaults);
    world.borrow_mut().push_subject(subject);
}

/// Begin an excluded trait declared under the configured path or crate.
#[given("an excluded trait {name} at path {path} with {required} required methods")]
fn given_excluded_path_trait(world: &World, name: String, path: String, required: usize) {
    let subject_name = unquote(&name);
    let mut subject = subject_with(&subject_name, required, 0);
    subject.def_path = format!("{}::{subject_name}", unquote(&path));
    world.borrow_mut().push_subject(subject);
}

/// Begin an excluded trait declared in the configured crate.
#[given("an excluded trait {name} in crate {crate_name} with {required} required methods")]
fn given_excluded_crate_trait(world: &World, name: String, crate_name: String, required: usize) {
    let subject_name = unquote(&name);
    let mut subject = subject_with(&subject_name, required, 0);
    subject.crate_name = unquote(&crate_name);
    world.borrow_mut().push_subject(subject);
}

/// Set the named default method's complexity.
#[given("the default method {name} has complexity {cc}")]
fn given_default_complexity(world: &World, name: String, cc: usize) {
    let method_name = unquote(&name);
    let mut state = world.borrow_mut();
    for subject in &mut state.subjects {
        if let Some(method) = subject
            .defaults
            .iter_mut()
            .find(|method| method.name == method_name)
        {
            method.complexity = cc;
        }
    }
}

/// Set the named default method's complexity and mark it generated.
#[given("the default method {name} has complexity {cc} and is generated")]
fn given_generated_default_complexity(world: &World, name: String, cc: usize) {
    let method_name = unquote(&name);
    let mut state = world.borrow_mut();
    for subject in &mut state.subjects {
        if let Some(method) = subject
            .defaults
            .iter_mut()
            .find(|method| method.name == method_name)
        {
            method.complexity = cc;
            method.generated = true;
        }
    }
}

/// Append a generated default method with the given complexity to each trait.
#[given("a generated default method {name} has complexity {cc}")]
fn given_generated_default(world: &World, name: String, cc: usize) {
    let method_name = unquote(&name);
    let mut state = world.borrow_mut();
    for subject in &mut state.subjects {
        subject.defaults.push(DefaultSpec {
            name: method_name.clone(),
            complexity: cc,
            generated: true,
        });
    }
}

/// Give every default method zero complexity.
#[given("every default method has complexity 0")]
fn given_zero_complexity(world: &World) {
    let mut state = world.borrow_mut();
    for subject in &mut state.subjects {
        for method in &mut subject.defaults {
            method.complexity = 0;
        }
    }
}

/// Add one associated type and one associated const to the named trait.
#[given("the trait {name} has an associated type {type_name} and an associated const {const_name}")]
fn given_associated_items(world: &World, name: String, _type_name: String, _const_name: String) {
    let subject_name = unquote(&name);
    let mut state = world.borrow_mut();
    let subject = state.subject_mut(&subject_name);
    subject.associated_types += 1;
    subject.associated_consts += 1;
}

/// Begin two warned traits in the given order.
#[given("warned traits at paths {first} and {second} captured in reverse order")]
fn given_two_warned_traits(world: &World, first: String, second: String) {
    let build = |def_path: String| {
        let name = last_segment(&def_path);
        SubjectSpec {
            def_path,
            crate_name: String::from("demo"),
            name,
            required: 18,
            defaults: vec![
                DefaultSpec {
                    name: String::from("d0"),
                    complexity: 20,
                    generated: false,
                },
                DefaultSpec {
                    name: String::from("d1"),
                    complexity: 20,
                    generated: false,
                },
            ],
            associated_types: 0,
            associated_consts: 0,
        }
    };
    let mut state = world.borrow_mut();
    state.subjects = vec![build(unquote(&second)), build(unquote(&first))];
}

/// Record phase-one items for one subject, applying the exclusion filters.
fn build_items(subject: &SubjectSpec) -> Vec<PhaseOneItem> {
    let mut items = Vec::new();
    let mut index: u32 = 0;
    for item in 0..subject.required {
        items.push(PhaseOneItem::required_method(index, format!("r{item}")));
        index = index.saturating_add(1);
    }
    for method in &subject.defaults {
        let record =
            PhaseOneItem::default_method(index, method.name.clone(), method.complexity.max(1));
        items.push(if method.generated {
            record.generated()
        } else {
            record
        });
        index = index.saturating_add(1);
    }
    for item in 0..subject.associated_types {
        items.push(PhaseOneItem::associated_type(index, format!("Type{item}")));
        index = index.saturating_add(1);
    }
    for item in 0..subject.associated_consts {
        items.push(PhaseOneItem::associated_const(
            index,
            format!("CONST{item}"),
        ));
        index = index.saturating_add(1);
    }
    items
}

/// Run phase one, the gate, capture, and finalization, then render findings.
#[when("the traits are finalized")]
fn when_finalized(world: &World) {
    let state = world.borrow();
    let settings = state.settings();
    let gate = GateInputs::from_thresholds(&settings.thresholds);

    let mut accumulator: SubjectAccumulator<u32> = SubjectAccumulator::new();
    let mut complexities: Vec<(String, usize)> = Vec::new();
    let mut gate_results: Vec<(String, bool)> = Vec::new();
    let mut next_def_index: u32 = 0;

    for subject in &state.subjects {
        let excluded = settings.is_excluded_crate(&subject.crate_name)
            || settings.is_excluded_path(&whitaker_common::SimplePath::parse(&subject.def_path));
        let items = build_items(subject);
        let admitted = admits(gate, subject.eligible_method_count());
        gate_results.push((subject.name.clone(), admitted));
        if excluded {
            continue;
        }
        accumulator.record(next_def_index).declare(
            next_def_index,
            OrderKey::new(
                subject.def_path.clone(),
                subject.name.clone(),
                SourcePosition::new(1, 1),
                next_def_index,
            ),
        );
        for item in &items {
            if item.kind.is_method() && !item.is_generated {
                let cc = subject
                    .defaults
                    .iter()
                    .find(|method| method.name == item.name)
                    .map_or(0, |method| method.complexity);
                complexities.push((item.name.clone(), cc));
            }
            accumulator.record(next_def_index).add_item(item.clone());
        }
        next_def_index = next_def_index.saturating_add(1);
    }

    let mut capture = ScenarioCapture {
        complexities,
        calls: 0,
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
    let calls = capture.calls;
    drop(state);

    let mut outcome = world.borrow_mut();
    outcome.findings = views;
    outcome.gate_results = gate_results;
    outcome.capture_calls = calls;
}
