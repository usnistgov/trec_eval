use std::collections::HashMap;

use crate::eval::alignment::{align_query, align_query_jg};
use crate::eval::bootstrap::{bootstrap_ci_with_aggregator, BootstrapConfig, ConfidenceInterval};
use crate::io::{QrelsData, QrelsJGData, QrelsJGQuery, QrelsQuery, RunData, RunQuery};
use crate::metrics::{Aggregation, EvalConfig, EvalState, Measure, MetricValue, ValueFormat};


/// Evaluation scores for a single topic query.
#[derive(Debug, Clone)]
pub struct QueryEvaluation {
    pub qid: String,
    pub scores: Vec<(String, MetricValue, ValueFormat)>,
}

/// Evaluation score for summary averages across queries.
#[derive(Debug, Clone)]
pub struct SummaryEvaluation {
    pub name: String,
    pub value: MetricValue,
    pub format: ValueFormat,
    pub ci: Option<ConfidenceInterval>,
}

/// Complete results of an evaluation run across all topics and summary averages.
#[derive(Debug, Clone)]
pub struct EvaluationOutput {
    pub query_results: Vec<QueryEvaluation>,
    pub summary_results: Vec<SummaryEvaluation>,
    pub num_queries_evaluated: usize,
    pub total_qrels_queries: usize,
    /// Qrels topic IDs absent from the run when `-c` (`average_complete_flag`) is false.
    pub missing_qids: Vec<String>,
}

/// Evaluates a run against relevance judgments using the supplied active measures and configuration.
pub fn evaluate_run(
    qrels: &QrelsData,
    run: &RunData,
    measures: &[Box<dyn Measure>],
    config: &EvalConfig,
    ci_config: Option<&BootstrapConfig>,
) -> EvaluationOutput {
    let mut qrels_by_qid: HashMap<String, &QrelsQuery> = HashMap::with_capacity(qrels.queries.len());
    for qrels_q in &qrels.queries {
        qrels_by_qid.insert(qrels_q.qid.clone(), qrels_q);
    }

    let mut run_by_qid: HashMap<String, &RunQuery> = HashMap::with_capacity(run.queries.len());
    for run_q in &run.queries {
        run_by_qid.insert(run_q.qid.clone(), run_q);
    }

    // Collect topic IDs in alphabetical qid order (matching qrels ordering)
    let mut eval_qids = Vec::new();
    let mut missing_qids = Vec::new();
    for qrels_q in &qrels.queries {
        if config.average_complete_flag || run_by_qid.contains_key(&qrels_q.qid) {
            eval_qids.push(qrels_q.qid.clone());
        } else {
            missing_qids.push(qrels_q.qid.clone());
        }
    }
    let num_queries_evaluated = eval_qids.len();

    let mut running_totals: Vec<Vec<MetricValue>> = measures
        .iter()
        .map(|m| m.initial_values())
        .collect();

    let enable_ci = ci_config.is_some();
    let mut query_scores_per_measure: Vec<Vec<Vec<f64>>> = if enable_ci {
        measures
            .iter()
            .map(|m| vec![Vec::with_capacity(eval_qids.len()); m.sub_metrics().len()])
            .collect()
    } else {
        Vec::new()
    };

    let mut query_results = Vec::with_capacity(if config.query_flag { eval_qids.len() } else { 0 });

    for qid in &eval_qids {
        let qrels_q = qrels_by_qid.get(qid).unwrap();
        let run_q = run_by_qid.get(qid).copied();

        let q_state = align_query(
            run_q,
            qrels_q,
            &run.run_id,
            config.relevance_level,
            config.max_num_docs_per_topic,
            config.judged_docs_only_flag,
        );

        let eval_state = EvalState::Standard(q_state);
        let mut q_eval_scores = Vec::new();

        for (m_idx, m) in measures.iter().enumerate() {
            let q_scores = m.calc(config, &eval_state);

            if config.query_flag && m.is_query_enabled() {
                let sub_names = m.sub_metrics();
                for (sub_idx, val) in q_scores.iter().enumerate() {
                    let name = sub_names[sub_idx].clone();
                    q_eval_scores.push((name, val.clone(), m.format()));
                }
            }

            if enable_ci && m.is_summary_enabled() && m.format() == ValueFormat::Float {
                for (sub_idx, val) in q_scores.iter().enumerate() {
                    if let MetricValue::Float(f) = val {
                        query_scores_per_measure[m_idx][sub_idx].push(*f);
                    }
                }
            }

            m.accumulate(&q_scores, &mut running_totals[m_idx]);
        }

        if config.query_flag {
            query_results.push(QueryEvaluation {
                qid: qid.clone(),
                scores: q_eval_scores,
            });
        }
    }

    let total_qrels_queries = qrels.queries.len();
    let summary_results = if config.summary_flag && num_queries_evaluated > 0 {
        build_summaries(
            measures,
            running_totals,
            num_queries_evaluated,
            &query_scores_per_measure,
            ci_config,
        )
    } else {
        Vec::new()
    };

    EvaluationOutput {
        query_results,
        summary_results,
        num_queries_evaluated,
        total_qrels_queries,
        missing_qids,
    }
}

/// Evaluates a run against judgment group relevance judgments using the supplied active measures.
pub fn evaluate_run_jg(
    qrels: &QrelsJGData,
    run: &RunData,
    measures: &[Box<dyn Measure>],
    config: &EvalConfig,
    ci_config: Option<&BootstrapConfig>,
) -> EvaluationOutput {
    let mut qrels_by_qid: HashMap<String, &QrelsJGQuery> =
        HashMap::with_capacity(qrels.queries.len());
    for qrels_q in &qrels.queries {
        qrels_by_qid.insert(qrels_q.qid.clone(), qrels_q);
    }

    let mut run_by_qid: HashMap<String, &RunQuery> = HashMap::with_capacity(run.queries.len());
    for run_q in &run.queries {
        run_by_qid.insert(run_q.qid.clone(), run_q);
    }

    let mut eval_qids = Vec::new();
    let mut missing_qids = Vec::new();
    for qrels_q in &qrels.queries {
        if config.average_complete_flag || run_by_qid.contains_key(&qrels_q.qid) {
            eval_qids.push(qrels_q.qid.clone());
        } else {
            missing_qids.push(qrels_q.qid.clone());
        }
    }
    let num_queries_evaluated = eval_qids.len();

    let mut running_totals: Vec<Vec<MetricValue>> = measures
        .iter()
        .map(|m| m.initial_values())
        .collect();

    let enable_ci = ci_config.is_some();
    let mut query_scores_per_measure: Vec<Vec<Vec<f64>>> = if enable_ci {
        measures
            .iter()
            .map(|m| vec![Vec::with_capacity(eval_qids.len()); m.sub_metrics().len()])
            .collect()
    } else {
        Vec::new()
    };

    let mut query_results =
        Vec::with_capacity(if config.query_flag { eval_qids.len() } else { 0 });

    for qid in &eval_qids {
        let qrels_q = qrels_by_qid.get(qid).unwrap();
        let run_q = run_by_qid.get(qid).copied();

        let q_states = align_query_jg(
            run_q,
            qrels_q,
            &run.run_id,
            config.relevance_level,
            config.max_num_docs_per_topic,
            config.judged_docs_only_flag,
        );

        let eval_state = EvalState::JudgmentGroups(q_states);
        let mut q_eval_scores = Vec::new();

        for (m_idx, m) in measures.iter().enumerate() {
            let q_scores = m.calc(config, &eval_state);

            if config.query_flag && m.is_query_enabled() {
                let sub_names = m.sub_metrics();
                for (sub_idx, val) in q_scores.iter().enumerate() {
                    let name = sub_names[sub_idx].clone();
                    q_eval_scores.push((name, val.clone(), m.format()));
                }
            }

            if enable_ci && m.is_summary_enabled() && m.format() == ValueFormat::Float {
                for (sub_idx, val) in q_scores.iter().enumerate() {
                    if let MetricValue::Float(f) = val {
                        query_scores_per_measure[m_idx][sub_idx].push(*f);
                    }
                }
            }

            m.accumulate(&q_scores, &mut running_totals[m_idx]);
        }

        if config.query_flag {
            query_results.push(QueryEvaluation {
                qid: qid.clone(),
                scores: q_eval_scores,
            });
        }
    }

    let total_qrels_queries = qrels.queries.len();
    let summary_results = if config.summary_flag && num_queries_evaluated > 0 {
        build_summaries(
            measures,
            running_totals,
            num_queries_evaluated,
            &query_scores_per_measure,
            ci_config,
        )
    } else {
        Vec::new()
    };

    EvaluationOutput {
        query_results,
        summary_results,
        num_queries_evaluated,
        total_qrels_queries,
        missing_qids,
    }
}

fn build_summaries(
    measures: &[Box<dyn Measure>],
    running_totals: Vec<Vec<MetricValue>>,
    num_queries: usize,
    query_scores: &[Vec<Vec<f64>>],
    ci_config: Option<&BootstrapConfig>,
) -> Vec<SummaryEvaluation> {
    let mut summaries = Vec::new();
    for (m_idx, (measure, mut totals)) in measures.iter().zip(running_totals).enumerate() {
        if !measure.is_summary_enabled() {
            continue;
        }

        let aggregation = measure.aggregation();
        aggregation.finalize(&mut totals, num_queries);
        let format = measure.format();
        let bootstrap = ci_config.filter(|_| {
            format == ValueFormat::Float && aggregation != Aggregation::Passthrough
        });

        for (sub_idx, (name, value)) in measure.sub_metrics().into_iter().zip(totals).enumerate() {
            let ci = bootstrap.and_then(|config| {
                let scores = &query_scores[m_idx][sub_idx];
                bootstrap_ci_with_aggregator(scores, config, |sample| {
                    aggregation.finish_float(sample.iter().sum(), sample.len())
                })
            });
            summaries.push(SummaryEvaluation {
                name,
                value,
                format,
                ci,
            });
        }
    }
    summaries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{QrelsJGGroup, QrelsRecord, RunRecord};
    use crate::metrics::gm_bpref::GMBprefMeasure;
    use crate::metrics::gm_map::GMMapMeasure;
    use crate::metrics::map::MapMeasure;
    use crate::metrics::map_avgjg::MapAvgjgMeasure;
    use crate::metrics::num_q::NumQMeasure;

    // A name unknown to the engine must work with any declared aggregation.
    struct Probe(Aggregation);

    impl Measure for Probe {
        fn name(&self) -> &'static str {
            "probe"
        }

        fn short_description(&self) -> &'static str {
            "Aggregation probe"
        }

        fn explanation(&self) -> &'static str {
            self.short_description()
        }

        fn format(&self) -> ValueFormat {
            ValueFormat::Float
        }

        fn eval_type(&self) -> crate::metrics::EvaluationType {
            crate::metrics::EvaluationType::Standard
        }

        fn sub_metrics(&self) -> Vec<String> {
            vec![self.name().into()]
        }

        fn initial_values(&self) -> Vec<MetricValue> {
            vec![MetricValue::Float(0.0)]
        }

        fn calc(&self, _: &EvalConfig, state: &EvalState) -> Vec<MetricValue> {
            let topic = state.get_standard().unwrap();
            vec![MetricValue::Float(topic.num_rel as f64)]
        }

        fn aggregation(&self) -> Aggregation {
            self.0
        }
    }

    #[test]
    fn declared_aggregation_controls_summary_and_resampling() {
        let qrels = three_topic_qrels();
        let run = RunData {
            run_id: "r".into(),
            queries: vec![],
            comments: vec![],
        };
        let config = EvalConfig {
            average_complete_flag: true,
            ..Default::default()
        };
        let boot = BootstrapConfig {
            seed: Some(42),
            ..Default::default()
        };

        // The three topics have 1, 2 and 1 relevant documents respectively.
        // For the geometric strategy these contributions represent log scores.
        let scores = [1.0, 2.0, 1.0];
        for strategy in [
            Aggregation::Mean,
            Aggregation::GeometricMeanFromLogs,
            Aggregation::Sum,
            Aggregation::Passthrough,
        ] {
            let measures: Vec<Box<dyn Measure>> = vec![Box::new(Probe(strategy))];
            let out = evaluate_run(&qrels, &run, &measures, &config, Some(&boot));
            let summary = &out.summary_results[0];
            let expected = match strategy {
                Aggregation::Mean => 4.0 / 3.0,
                Aggregation::GeometricMeanFromLogs => (4.0_f64 / 3.0).exp(),
                Aggregation::Sum | Aggregation::Passthrough => 4.0,
            };
            assert_eq!(summary.value, MetricValue::Float(expected));
            let expected_ci = match strategy {
                Aggregation::Mean => crate::eval::bootstrap::bootstrap_mean_ci(&scores, &boot),
                Aggregation::GeometricMeanFromLogs => {
                    bootstrap_ci_with_aggregator(&scores, &boot, |s| {
                        (s.iter().sum::<f64>() / s.len() as f64).exp()
                    })
                }
                Aggregation::Sum => bootstrap_ci_with_aggregator(&scores, &boot, |s| s.iter().sum()),
                Aggregation::Passthrough => None,
            };
            assert_eq!(summary.ci, expected_ci);
        }
    }

    fn three_topic_qrels() -> QrelsData {
        QrelsData {
            queries: vec![
                QrelsQuery {
                    qid: "1".to_string(),
                    records: vec![QrelsRecord { docno: "a".to_string(), rel: 1 }],
                },
                QrelsQuery {
                    qid: "2".to_string(),
                    records: vec![
                        QrelsRecord { docno: "c".to_string(), rel: 1 },
                        QrelsRecord { docno: "f".to_string(), rel: 1 },
                        QrelsRecord { docno: "d".to_string(), rel: 0 },
                    ],
                },
                QrelsQuery {
                    qid: "3".to_string(),
                    records: vec![QrelsRecord { docno: "e".to_string(), rel: 1 }],
                },
            ],
            comments: Vec::new(),
        }
    }

    fn summary_value<'a>(out: &'a EvaluationOutput, name: &str) -> &'a MetricValue {
        &out.summary_results
            .iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("missing summary metric '{}'", name))
            .value
    }

    #[test]
    fn test_evaluate_run_average_complete_does_not_double_count_gm_measures() {
        let qrels = three_topic_qrels();
        let run = RunData {
            run_id: "r".to_string(),
            queries: vec![
                RunQuery {
                    qid: "1".to_string(),
                    records: vec![RunRecord { docno: "a".to_string(), sim: 1.0 }],
                },
                RunQuery {
                    qid: "2".to_string(),
                    records: vec![
                        RunRecord { docno: "c".to_string(), sim: 2.0 },
                        RunRecord { docno: "d".to_string(), sim: 1.0 },
                    ],
                },
            ],
            comments: Vec::new(),
        };
        let measures: Vec<Box<dyn Measure>> = vec![
            Box::new(NumQMeasure::new()),
            Box::new(MapMeasure::new()),
            Box::new(GMMapMeasure::new()),
            Box::new(GMBprefMeasure::new()),
        ];

        let mut config = EvalConfig::default();
        config.average_complete_flag = true;
        let boot = BootstrapConfig {
            seed: Some(42),
            ..Default::default()
        };
        let out = evaluate_run(&qrels, &run, &measures, &config, Some(&boot));

        assert_eq!(out.num_queries_evaluated, 3);
        assert_eq!(out.total_qrels_queries, 3);
        assert_eq!(summary_value(&out, "num_q"), &MetricValue::Integer(3));

        let expected_gm = ((1.0_f64.ln() + 0.5_f64.ln() + 1e-5_f64.ln()) / 3.0).exp();
        let logs = [1.0_f64.ln(), 0.5_f64.ln(), 1e-5_f64.ln()];
        let expected_ci = bootstrap_ci_with_aggregator(&logs, &boot, |sample| {
            (sample.iter().sum::<f64>() / sample.len() as f64).exp()
        });
        for name in ["gm_map", "gm_bpref"] {
            let summary = out.summary_results.iter().find(|s| s.name == name).unwrap();
            assert_eq!(summary.ci, expected_ci);
            if let MetricValue::Float(v) = &summary.value {
                assert!(
                    (v - expected_gm).abs() < 1e-9,
                    "{} expected {}, got {}",
                    name,
                    expected_gm,
                    v
                );
            } else {
                panic!("expected float for {}", name);
            }
        }
        if let MetricValue::Float(v) = summary_value(&out, "map") {
            assert!((v - 0.5).abs() < 1e-9);
        } else {
            panic!("expected float for map");
        }
    }

    #[test]
    fn test_evaluate_run_average_complete_zero_overlap() {
        let qrels = three_topic_qrels();
        let run = RunData {
            run_id: "r".to_string(),
            queries: vec![RunQuery {
                qid: "99".to_string(),
                records: vec![RunRecord { docno: "z".to_string(), sim: 1.0 }],
            }],
            comments: Vec::new(),
        };
        let measures: Vec<Box<dyn Measure>> = vec![
            Box::new(NumQMeasure::new()),
            Box::new(MapMeasure::new()),
            Box::new(GMMapMeasure::new()),
            Box::new(GMBprefMeasure::new()),
        ];

        let mut config = EvalConfig::default();
        let out_no_c = evaluate_run(&qrels, &run, &measures, &config, None);
        assert_eq!(out_no_c.num_queries_evaluated, 0);
        assert_eq!(out_no_c.missing_qids, vec!["1", "2", "3"]);
        assert!(out_no_c.summary_results.is_empty());

        config.average_complete_flag = true;
        let out_c = evaluate_run(&qrels, &run, &measures, &config, None);
        assert_eq!(out_c.num_queries_evaluated, 3);
        assert!(out_c.missing_qids.is_empty());
        assert_eq!(summary_value(&out_c, "num_q"), &MetricValue::Integer(3));
        assert_eq!(summary_value(&out_c, "map"), &MetricValue::Float(0.0));
        for name in ["gm_map", "gm_bpref"] {
            if let MetricValue::Float(v) = summary_value(&out_c, name) {
                assert!((v - 1e-5).abs() < 1e-12, "{} expected 1e-5, got {}", name, v);
            } else {
                panic!("expected float for {}", name);
            }
        }
    }

    #[test]
    fn test_evaluate_run_jg_average_complete() {
        let qrels = QrelsJGData {
            queries: vec![
                QrelsJGQuery {
                    qid: "1".to_string(),
                    groups: vec![QrelsJGGroup {
                        jg: "jg1".to_string(),
                        records: vec![QrelsRecord { docno: "a".to_string(), rel: 1 }],
                    }],
                },
                QrelsJGQuery {
                    qid: "2".to_string(),
                    groups: vec![QrelsJGGroup {
                        jg: "jg1".to_string(),
                        records: vec![QrelsRecord { docno: "b".to_string(), rel: 1 }],
                    }],
                },
            ],
            comments: Vec::new(),
        };
        let run = RunData {
            run_id: "r".to_string(),
            queries: vec![RunQuery {
                qid: "1".to_string(),
                records: vec![RunRecord { docno: "a".to_string(), sim: 1.0 }],
            }],
            comments: Vec::new(),
        };
        let measures: Vec<Box<dyn Measure>> = vec![
            Box::new(NumQMeasure::new()),
            Box::new(MapAvgjgMeasure::new()),
        ];

        let mut config = EvalConfig::default();
        config.average_complete_flag = true;
        let boot = BootstrapConfig {
            seed: Some(42),
            ..Default::default()
        };
        let out = evaluate_run_jg(&qrels, &run, &measures, &config, Some(&boot));
        assert!(out.summary_results[0].ci.is_none());
        assert_eq!(
            out.summary_results[1].ci,
            crate::eval::bootstrap::bootstrap_mean_ci(&[1.0, 0.0], &boot)
        );
        assert_eq!(out.num_queries_evaluated, 2);
        assert_eq!(summary_value(&out, "num_q"), &MetricValue::Integer(2));
        if let MetricValue::Float(v) = summary_value(&out, "map_avgjg") {
            assert!((v - 0.5).abs() < 1e-9);
        } else {
            panic!("expected float for map_avgjg");
        }
    }
}

