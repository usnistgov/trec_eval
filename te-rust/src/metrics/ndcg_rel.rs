use crate::metrics::{EvalConfig, EvalState, EvaluationType, Measure, MetricValue, ValueFormat};
use crate::metrics::common::{Gains, GainsConfig, MeasureParseError};

pub struct NdcgRelMeasure {
    gains_config: GainsConfig,
    sub_metrics: Vec<String>,
}

impl NdcgRelMeasure {
    pub fn new(params_str: &str) -> Result<Self, MeasureParseError> {
        let gains_config = GainsConfig::parse(params_str)?;
        let name = if params_str.is_empty() {
            "ndcg_rel".to_string()
        } else {
            format!("ndcg_rel_{}", params_str)
        };
        Ok(Self {
            gains_config,
            sub_metrics: vec![name],
        })
    }
}

impl Measure for NdcgRelMeasure {
    fn name(&self) -> &'static str {
        "ndcg_rel"
    }

    fn short_description(&self) -> &'static str {
        "NDCG relative to rel docs"
    }

    fn explanation(&self) -> &'static str {
        "Normalized Discounted Cumulative Gain averaged over rel docs. This version averages ndcg over each relevant doc, where relevant is defined as expected gain > 0. If a rel doc is not retrieved, then ndcg for the doc is the dcg at the end of the retrieval / ideal dcg."
    }

    fn format(&self) -> ValueFormat {
        ValueFormat::Float
    }

    fn eval_type(&self) -> EvaluationType {
        EvaluationType::Standard
    }

    fn sub_metrics(&self) -> Vec<String> {
        self.sub_metrics.clone()
    }

    fn initial_values(&self) -> Vec<MetricValue> {
        vec![MetricValue::Float(0.0)]
    }

    fn calc(&self, config: &EvalConfig, state: &EvalState) -> Vec<MetricValue> {
        let q_state = match state.get_standard() {
            Some(q) => q,
            None => return self.initial_values(),
        };

        let gains_config = if !self.gains_config.custom_gains.is_empty() {
            &self.gains_config
        } else if let Some(ref gg) = config.global_gains {
            gg
        } else {
            &self.gains_config
        };
        let gains = Gains::setup(gains_config, &q_state.rel_levels);


                let mut results_dcg = 0.0;
                let mut ideal_dcg = 0.0;
                let mut cur_level = gains.rel_gains.len() as i64 - 1;
                let mut ideal_gain = if cur_level >= 0 { gains.rel_gains[cur_level as usize].gain } else { 0.0 };
                let mut num_at_level = 0;

                let mut sum = 0.0;
                let mut num_rel_ret = 0;
                let mut num_rel = 0;

                let mut i = 0;
                while i < q_state.num_ret && ideal_gain > 0.0 {
                    let results_gain = gains.get_gain(q_state.results_rel_list[i]);
                    if results_gain != 0.0 {
                        results_dcg += results_gain / ((i + 2) as f64).log2();
                    }

                    num_at_level += 1;
                    while cur_level >= 0 && num_at_level > gains.rel_gains[cur_level as usize].num_at_level {
                        num_at_level = 1;
                        cur_level -= 1;
                        ideal_gain = if cur_level >= 0 { gains.rel_gains[cur_level as usize].gain } else { 0.0 };
                    }

                    if ideal_gain > 0.0 {
                        num_rel += 1;
                        ideal_dcg += ideal_gain / ((i + 2) as f64).log2();
                    }

                    if results_gain > 0.0 {
                        if ideal_dcg > 0.0 {
                            sum += results_dcg / ideal_dcg;
                        }
                        num_rel_ret += 1;
                    }

                    i += 1;
                }

                while i < q_state.num_ret {
                    let results_gain = gains.get_gain(q_state.results_rel_list[i]);
                    if results_gain != 0.0 {
                        results_dcg += results_gain / ((i + 2) as f64).log2();
                    }

                    if results_gain > 0.0 {
                        if ideal_dcg > 0.0 {
                            sum += results_dcg / ideal_dcg;
                        }
                        num_rel_ret += 1;
                    }
                    i += 1;
                }

                while ideal_gain > 0.0 {
                    num_at_level += 1;
                    while cur_level >= 0 && num_at_level > gains.rel_gains[cur_level as usize].num_at_level {
                        num_at_level = 1;
                        cur_level -= 1;
                        ideal_gain = if cur_level >= 0 { gains.rel_gains[cur_level as usize].gain } else { 0.0 };
                    }

                    if ideal_gain > 0.0 {
                        num_rel += 1;
                        ideal_dcg += ideal_gain / ((i + 2) as f64).log2();
                    }
                    i += 1;
                }

                if ideal_dcg > 0.0 {
                    sum += ((num_rel - num_rel_ret) as f64) * results_dcg / ideal_dcg;
                }

                let score = if num_rel > 0 && sum > 0.0 {
                    sum / (num_rel as f64)
                } else {
                    0.0
                };
                vec![MetricValue::Float(score)]
    }
}


impl Default for NdcgRelMeasure {
    fn default() -> Self {
        Self::new("").expect("default ndcg_rel gains are valid")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::alignment::align_query;
    use crate::io::{QrelsQuery, QrelsRecord, RunQuery, RunRecord};
    use crate::metrics::common::make_mock_state;

    #[test]
    fn test_ndcg_rel_standard() {
        let measure = NdcgRelMeasure::new("").unwrap();
        let config = EvalConfig::default();
        let state = make_mock_state(vec![1, 0, 1], 2);
        let actual = measure.calc(&config, &EvalState::Standard(state));
        assert_eq!(actual.len(), 1);
    }

    #[test]
    fn test_ndcg_rel_rejects_invalid_gains() {
        assert!(NdcgRelMeasure::new("1=2,2=5").is_ok());
        assert!(NdcgRelMeasure::new("5,5").is_err());
        assert!(NdcgRelMeasure::new("1=x").is_err());
        assert!(NdcgRelMeasure::new("1=nan").is_err());
        assert!(NdcgRelMeasure::new("1=2,1=5").is_err());
    }

    #[test]
    fn test_ndcg_rel_negative_total_is_zero() {
        let qrels = QrelsQuery {
            qid: "0".to_string(),
            records: vec![
                QrelsRecord { docno: "e".to_string(), rel: 1 },
                QrelsRecord { docno: "f".to_string(), rel: 0 },
            ],
        };
        let run = RunQuery {
            qid: "0".to_string(),
            records: vec![
                RunRecord { docno: "f".to_string(), sim: 2.0 },
                RunRecord { docno: "e".to_string(), sim: 1.0 },
            ],
        };
        let measure = NdcgRelMeasure::new("0=-1,1=1").unwrap();
        let state = align_query(Some(&run), &qrels, "r", 1, usize::MAX, false);
        let actual = measure.calc(&EvalConfig::default(), &EvalState::Standard(state));
        assert_eq!(actual, vec![MetricValue::Float(0.0)]);
    }

    #[test]
    fn test_ndcg_rel_negative_custom_level_always_applies_missing_term() {
        let qrels = QrelsQuery {
            qid: "0".to_string(),
            records: vec![
                QrelsRecord { docno: "a".to_string(), rel: 1 },
                QrelsRecord { docno: "b".to_string(), rel: 0 },
            ],
        };
        let run = RunQuery {
            qid: "0".to_string(),
            records: vec![
                RunRecord { docno: "x".to_string(), sim: 3.0 },
                RunRecord { docno: "a".to_string(), sim: 2.0 },
                RunRecord { docno: "y".to_string(), sim: 1.0 },
            ],
        };
        let measure = NdcgRelMeasure::new("-1=1").unwrap();
        let state = align_query(Some(&run), &qrels, "r", 1, usize::MAX, false);
        let actual = measure.calc(&EvalConfig::default(), &EvalState::Standard(state));
        if let MetricValue::Float(score) = actual[0] {
            assert!((score - 0.5).abs() < 1e-12, "expected 0.5, got {}", score);
        } else {
            panic!("Expected float value");
        }
    }
}
