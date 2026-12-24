//! Informe de uso: qué gastan y qué consiguen los modelos en unas ejecuciones.

use harness_agents::ModelChoice;
use serde::{Deserialize, Serialize};

use crate::model::{CallRecord, Phase, Role, Run};

/// Uso de los modelos en las ejecuciones de un proyecto.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageReport {
    /// Ejecuciones con alguna llamada.
    pub runs: usize,
    /// Ejecuciones que cambiaron de implementador y no se comparan.
    pub mixed_runs: usize,
    pub implementers: Vec<ImplementerUsage>,
    pub models: Vec<ModelUsage>,
}

/// Resultados de las ejecuciones de un modelo que implementa.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImplementerUsage {
    pub choice: ModelChoice,
    pub runs: usize,
    pub delivered: usize,
    pub tasks: usize,
    pub first_try: usize,
    pub escalated: usize,
    pub blocking: usize,
    pub calls: usize,
    pub tokens: u64,
    pub calls_without_tokens: usize,
    pub cost_usd: Option<f64>,
    pub calls_without_cost: usize,
}

/// Llamadas de un modelo en una función.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsage {
    pub role: Role,
    pub choice: ModelChoice,
    pub calls: usize,
    pub failed: usize,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub calls_without_tokens: usize,
    pub cost_usd: Option<f64>,
    pub calls_without_cost: usize,
    pub duration_ms: u64,
}

fn without_tokens(call: &CallRecord) -> bool {
    call.usage.input_tokens.is_none() || call.usage.output_tokens.is_none()
}

fn add_cost(total: &mut Option<f64>, missing: &mut usize, cost: Option<f64>) {
    match cost {
        Some(cost) => *total = Some(total.unwrap_or(0.0) + cost),
        None => *missing += 1,
    }
}

fn add_implementer_run(entry: &mut ImplementerUsage, run: &Run) {
    entry.runs += 1;
    entry.delivered += usize::from(run.phase == Phase::Delivered);
    let mut previous_passed = true;
    for attempt in &run.attempts {
        if attempt.passed {
            entry.tasks += 1;
            entry.first_try += usize::from(attempt.attempt == 1 && previous_passed);
            entry.escalated += usize::from(attempt.escalated);
        }
        previous_passed = attempt.passed;
    }
    entry.blocking += run
        .diff_reviews
        .iter()
        .flat_map(|review| &review.findings)
        .filter(|finding| finding.blocking)
        .count();
    entry.calls += run.calls.len();
    entry.tokens = entry.tokens.saturating_add(run.tokens_used());
    for call in &run.calls {
        entry.calls_without_tokens += usize::from(without_tokens(call));
        add_cost(
            &mut entry.cost_usd,
            &mut entry.calls_without_cost,
            call.usage.cost_usd,
        );
    }
}

fn add_call(models: &mut Vec<ModelUsage>, call: &CallRecord) {
    let index = models
        .iter()
        .position(|entry| entry.role == call.role && entry.choice == call.choice)
        .unwrap_or_else(|| {
            models.push(ModelUsage {
                role: call.role,
                choice: call.choice.clone(),
                calls: 0,
                failed: 0,
                input_tokens: 0,
                output_tokens: 0,
                calls_without_tokens: 0,
                cost_usd: None,
                calls_without_cost: 0,
                duration_ms: 0,
            });
            models.len() - 1
        });
    let entry = &mut models[index];
    entry.calls += 1;
    entry.failed += usize::from(!call.ok);
    entry.input_tokens = entry
        .input_tokens
        .saturating_add(call.usage.input_tokens.unwrap_or(0));
    entry.output_tokens = entry
        .output_tokens
        .saturating_add(call.usage.output_tokens.unwrap_or(0));
    entry.calls_without_tokens += usize::from(without_tokens(call));
    add_cost(
        &mut entry.cost_usd,
        &mut entry.calls_without_cost,
        call.usage.cost_usd,
    );
    entry.duration_ms = entry.duration_ms.saturating_add(call.duration_ms);
}

fn choice_key(choice: &ModelChoice) -> (String, &str) {
    (choice.cli.to_string(), &choice.model)
}

fn role_order(role: Role) -> u8 {
    match role {
        Role::Drafter => 0,
        Role::Reviewer => 1,
        Role::Implementer => 2,
    }
}

/// Resume las ejecuciones guardadas; las descartadas también gastaron.
/// `extra` son llamadas fuera de una ejecución, que solo cuentan por modelo.
pub fn usage_report(runs: &[Run], extra: &[CallRecord]) -> UsageReport {
    let mut report = UsageReport::default();
    for call in extra {
        add_call(&mut report.models, call);
    }
    for run in runs {
        report.runs += usize::from(!run.calls.is_empty());
        for call in &run.calls {
            add_call(&mut report.models, call);
        }

        let Some(first) = run.attempts.first().filter(|_| run.attempts_complete) else {
            continue;
        };
        if run
            .attempts
            .iter()
            .any(|attempt| attempt.implementer != first.implementer)
        {
            report.mixed_runs += 1;
            continue;
        }
        let index = report
            .implementers
            .iter()
            .position(|entry| entry.choice == first.implementer)
            .unwrap_or_else(|| {
                report.implementers.push(ImplementerUsage {
                    choice: first.implementer.clone(),
                    runs: 0,
                    delivered: 0,
                    tasks: 0,
                    first_try: 0,
                    escalated: 0,
                    blocking: 0,
                    calls: 0,
                    tokens: 0,
                    calls_without_tokens: 0,
                    cost_usd: None,
                    calls_without_cost: 0,
                });
                report.implementers.len() - 1
            });
        add_implementer_run(&mut report.implementers[index], run);
    }

    report.implementers.sort_by(|a, b| {
        b.tasks
            .cmp(&a.tasks)
            .then_with(|| choice_key(&a.choice).cmp(&choice_key(&b.choice)))
    });
    report.models.sort_by(|a, b| {
        let tokens = |entry: &ModelUsage| entry.input_tokens.saturating_add(entry.output_tokens);
        role_order(a.role)
            .cmp(&role_order(b.role))
            .then_with(|| tokens(b).cmp(&tokens(a)))
            .then_with(|| choice_key(&a.choice).cmp(&choice_key(&b.choice)))
    });
    report
}
