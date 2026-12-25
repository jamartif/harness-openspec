//! Informe de uso: qué gastan y qué consiguen los modelos en unas ejecuciones.

use harness_agents::ModelChoice;
use serde::{Deserialize, Serialize};

use crate::model::{AttemptRecord, CallRecord, Phase, Role, Run};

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
        .filter(|finding| finding.blocking && !finding.dismissed)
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

fn choice_key(choice: &ModelChoice) -> (String, &str, Option<&str>) {
    (
        choice.cli.to_string(),
        &choice.model,
        choice.effort.as_deref(),
    )
}

fn role_order(role: Role) -> u8 {
    match role {
        Role::Drafter => 0,
        Role::Reviewer => 1,
        Role::Implementer => 2,
    }
}

fn is_mixed_run(run: &Run, first: &AttemptRecord) -> bool {
    if run
        .attempts
        .iter()
        .any(|attempt| attempt.implementer != first.implementer)
    {
        return true;
    }
    run.calls.iter().any(|call| {
        call.role == Role::Implementer
            && !call.ok
            && call.choice != first.implementer
            && !run
                .attempts
                .iter()
                .any(|attempt| attempt.escalated && attempt.choice == call.choice)
            && run.models.escalation.as_ref() != Some(&call.choice)
    })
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
        if is_mixed_run(run, first) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AttemptRecord, Models};
    use harness_agents::{ExecCli, ModelChoice, Usage};

    fn weak() -> ModelChoice {
        ModelChoice {
            cli: ExecCli::OpenCode,
            model: "opencode-go/flash".to_owned(),
            effort: None,
        }
    }

    fn strong() -> ModelChoice {
        ModelChoice {
            cli: ExecCli::Claude,
            model: "claude-fuerte".to_owned(),
            effort: None,
        }
    }

    fn call(choice: &ModelChoice, ok: bool) -> CallRecord {
        CallRecord {
            role: Role::Implementer,
            agent: None,
            choice: choice.clone(),
            usage: Usage {
                cost_usd: Some(0.01),
                input_tokens: Some(10),
                output_tokens: Some(5),
                model: None,
            },
            duration_ms: 100,
            ok,
        }
    }

    fn attempt(
        choice: &ModelChoice,
        implementer: &ModelChoice,
        attempt: u8,
        escalated: bool,
        passed: bool,
    ) -> AttemptRecord {
        AttemptRecord {
            choice: choice.clone(),
            implementer: implementer.clone(),
            attempt,
            escalated,
            passed,
        }
    }

    fn run(models: Models, attempts: Vec<AttemptRecord>, calls: Vec<CallRecord>) -> Run {
        serde_json::from_value(serde_json::json!({
            "id": "20261224-101112-a1b2",
            "createdAt": "2026-12-24T10:11:12Z",
            "request": "Petición",
            "project": {"repo": "/tmp/proyecto", "baseBranch": "main"},
            "models": models,
            "phase": {"name": "delivered"},
            "attemptsComplete": true,
            "attempts": attempts,
            "calls": calls
        }))
        .unwrap()
    }

    #[test]
    fn un_bloqueante_descartado_no_cuenta_para_quien_implementa() {
        let models = Models {
            implementer: weak(),
            ..Models::default()
        };
        let mut run = run(
            models,
            vec![attempt(&weak(), &weak(), 1, false, true)],
            vec![call(&weak(), true)],
        );
        run.diff_reviews = serde_json::from_value(serde_json::json!([{
            "kind": "diff",
            "round": 1,
            "summary": "Bien",
            "findings": [
                {"blocking": true, "quote": "a", "problem": "Uno", "suggestion": "x"},
                {"blocking": true, "quote": "b", "problem": "Dos", "suggestion": "y", "dismissed": true}
            ]
        }]))
        .unwrap();
        let report = usage_report(&[run], &[]);
        assert_eq!(report.implementers.len(), 1);
        assert_eq!(report.implementers[0].blocking, 1);
    }

    #[test]
    fn cambio_de_modelo_tras_un_error_del_agente_hace_mixta_la_ejecucion() {
        let models = Models {
            implementer: strong(),
            ..Models::default()
        };
        let run = run(
            models,
            vec![attempt(&strong(), &strong(), 1, false, true)],
            vec![call(&weak(), false), call(&strong(), true)],
        );

        let report = usage_report(&[run], &[]);

        assert_eq!(report.mixed_runs, 1);
        assert!(report.implementers.is_empty());
    }

    #[test]
    fn mismo_modelo_tras_un_error_del_agente_no_hace_mixta_la_ejecucion() {
        let models = Models {
            implementer: strong(),
            ..Models::default()
        };
        let run = run(
            models,
            vec![attempt(&strong(), &strong(), 1, false, true)],
            vec![call(&strong(), false), call(&strong(), true)],
        );

        let report = usage_report(&[run], &[]);

        assert_eq!(report.mixed_runs, 0);
        assert_eq!(report.implementers.len(), 1);
        assert_eq!(report.implementers[0].choice, strong());
    }

    #[test]
    fn refuerzo_que_falla_con_error_no_hace_mixta_la_ejecucion() {
        let models = Models {
            implementer: weak(),
            escalation: Some(strong()),
            ..Models::default()
        };
        let run = run(
            models,
            vec![
                attempt(&weak(), &weak(), 1, false, false),
                attempt(&weak(), &weak(), 2, false, false),
            ],
            vec![
                call(&weak(), true),
                call(&weak(), true),
                call(&strong(), false),
            ],
        );

        let report = usage_report(&[run], &[]);

        assert_eq!(report.mixed_runs, 0);
        assert_eq!(report.implementers.len(), 1);
        assert_eq!(report.implementers[0].choice, weak());
    }

    #[test]
    fn dos_esfuerzos_del_mismo_modelo_tienen_filas_distintas() {
        let low = ModelChoice {
            effort: Some("low".to_owned()),
            ..weak()
        };
        let high = ModelChoice {
            effort: Some("high".to_owned()),
            ..weak()
        };
        let models = Models {
            implementer: low.clone(),
            ..Models::default()
        };
        let run_low = run(
            models.clone(),
            vec![attempt(&low, &low, 1, false, true)],
            vec![call(&low, true)],
        );
        let mut models_high = models;
        models_high.implementer = high.clone();
        let run_high = run(
            models_high,
            vec![attempt(&high, &high, 1, false, true)],
            vec![call(&high, true)],
        );

        let report = usage_report(&[run_low, run_high], &[]);

        assert_eq!(report.mixed_runs, 0);
        assert_eq!(report.implementers.len(), 2);
        assert!(report.implementers.iter().any(|entry| entry.choice == low));
        assert!(report.implementers.iter().any(|entry| entry.choice == high));
        assert_eq!(
            report
                .models
                .iter()
                .filter(|entry| entry.role == Role::Implementer)
                .count(),
            2
        );
    }

    #[test]
    fn cambio_de_esfuerzo_a_medias_hace_mixta_la_ejecucion() {
        let low = ModelChoice {
            effort: Some("low".to_owned()),
            ..weak()
        };
        let high = ModelChoice {
            effort: Some("high".to_owned()),
            ..weak()
        };
        let models = Models {
            implementer: high.clone(),
            ..Models::default()
        };
        let run = run(
            models,
            vec![attempt(&high, &high, 1, false, true)],
            vec![call(&low, false), call(&high, true)],
        );

        let report = usage_report(&[run], &[]);

        assert_eq!(report.mixed_runs, 1);
        assert!(report.implementers.is_empty());
    }
}
