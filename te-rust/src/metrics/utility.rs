use crate::metrics::common::MeasureParseError;
use crate::metrics::{EvalConfig, EvalState, EvaluationType, Measure, MetricValue, ValueFormat};

pub struct UtilityMeasure {
    params: [f64; 4],
    sub_metrics: Vec<String>,
}

impl UtilityMeasure {
    pub fn new(params: Vec<f64>, params_str: &str) -> Result<Self, MeasureParseError> {
        let params: [f64; 4] = params.try_into().map_err(|v: Vec<f64>| {
            MeasureParseError::new(format!(
                "utility requires exactly 4 coefficients (got {})",
                v.len()
            ))
        })?;
        for &v in &params {
            if !v.is_finite() {
                return Err(MeasureParseError::new(format!(
                    "non-finite utility coefficient '{}'",
                    v
                )));
            }
        }
        let name = if params_str.is_empty() {
            "utility".to_string()
        } else {
            format!("utility_{}", params_str)
        };
        Ok(Self { params, sub_metrics: vec![name] })
    }
}

impl Measure for UtilityMeasure {
    fn name(&self) -> &'static str {
        "utility"
    }

    fn short_description(&self) -> &'static str {
        "Set utility measure"
    }

    fn explanation(&self) -> &'static str {
        "Utility based on a contingency table of retrieved vs relevant docs. Computed as p1*a + p2*b + p3*c + p4*d, where a is retrieved-relevant, b is retrieved-nonrelevant, c is nonretrieved-relevant, d is nonretrieved-nonrelevant, and p1-p4 are weights (default: 1.0, -1.0, 0.0, 0.0)."
    }

    fn format(&self) -> ValueFormat {
        ValueFormat::Float
    }

    fn eval_type(&self) -> EvaluationType {
        EvaluationType::Standard
    }

    fn invariants(&self) -> &'static [crate::metrics::invariants::Invariant] {
        crate::metrics::invariants::SIGNED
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

        let num_ret = q_state.results_rel_list.len();

        // Count total relevant retrieved
        let mut num_rel_ret = 0;
        for &rel in &q_state.results_rel_list {
            if rel >= config.relevance_level {
                num_rel_ret += 1;
            }
        }

        let a = num_rel_ret as f64;
        let b = (num_ret - num_rel_ret) as f64;
        let c = (q_state.num_rel - num_rel_ret) as f64;
        
        // d = num_docs_in_coll - num_ret - (num_rel - num_rel_ret)
        // Computed in i128 to avoid overflow when num_docs_in_coll is near or above i64::MAX.
        let d = (config.num_docs_in_coll as i128
            - num_ret as i128
            - (q_state.num_rel as i128 - num_rel_ret as i128)) as f64;

        let score = self.params[0] * a +
                    self.params[1] * b +
                    self.params[2] * c +
                    self.params[3] * d;

        vec![MetricValue::Float(score)]
    }
}

impl Default for UtilityMeasure {
    fn default() -> Self {
        Self::new(vec![1.0, -1.0, 0.0, 0.0], "")
            .expect("default utility coefficients are valid")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::common::make_mock_state;

    #[test]
    fn test_utility_standard() {
        let measure = UtilityMeasure::default();
        let config = EvalConfig::default();
        // retrieved: [1, 0, 1] (2 relevant, 1 non-relevant), num_rel = 2.
        // default params: [1.0, -1.0, 0.0, 0.0]
        // score = 1.0 * 2 + (-1.0) * 1 = 1.0
        let state = make_mock_state(vec![1, 0, 1], 2);
        let actual = measure.calc(&config, &EvalState::Standard(state));
        assert_eq!(actual, vec![MetricValue::Float(1.0)]);
    }

    #[test]
    fn test_utility_zero_relevance() {
        let measure = UtilityMeasure::default();
        let config = EvalConfig::default();
        let state = make_mock_state(vec![0, 0], 0);
        // a = 0, b = 2, c = 0, d = num_docs_in_coll + 0 - 2 - 0 = num_docs_in_coll - 2.
        // score = 1.0 * 0 + (-1.0) * 2 = -2.0
        let actual = measure.calc(&config, &EvalState::Standard(state));
        assert_eq!(actual, vec![MetricValue::Float(-2.0)]);
    }

    #[test]
    fn test_utility_preserves_order_negatives_and_duplicates() {
        let measure = UtilityMeasure::new(vec![2.0, -1.0, -1.0, 0.5], "2,-1,-1,0.5").unwrap();
        assert_eq!(measure.sub_metrics(), vec!["utility_2,-1,-1,0.5"]);
        let mut config = EvalConfig::default();
        config.num_docs_in_coll = 10;
        // retrieved: [1, 0, 0] -> a=1, b=2, num_rel=3 -> c=2, d=10+1-3-3=5
        // score = 2.0*1 + (-1.0)*2 + (-1.0)*2 + 0.5*5 = 2 - 2 - 2 + 2.5 = 0.5
        let state = make_mock_state(vec![1, 0, 0], 3);
        let actual = measure.calc(&config, &EvalState::Standard(state));
        assert_eq!(actual, vec![MetricValue::Float(0.5)]);
    }

    #[test]
    fn test_utility_rejects_invalid_params() {
        assert!(UtilityMeasure::new(vec![], "").is_err());
        assert!(UtilityMeasure::new(vec![1.0, -1.0, 0.0], "1,-1,0").is_err());
        assert!(UtilityMeasure::new(vec![1.0, -1.0, 0.0, 0.0, 0.0], "1,-1,0,0,0").is_err());
        assert!(UtilityMeasure::new(vec![f64::NAN, -1.0, 0.0, 0.0], "nan,-1,0,0").is_err());
        assert!(UtilityMeasure::new(vec![1.0, f64::INFINITY, 0.0, 0.0], "1,inf,0,0").is_err());
        assert!(UtilityMeasure::new(vec![1.0, -1.0, f64::NEG_INFINITY, 0.0], "1,-1,-inf,0").is_err());
    }

    #[test]
    fn test_utility_large_num_docs_in_coll_no_overflow() {
        let measure = UtilityMeasure::new(vec![0.0, 0.0, 0.0, 1.0], "0,0,0,1").unwrap();
        let state = EvalState::Standard(make_mock_state(vec![1, 0], 1));

        // Issue #142.3: num_docs_in_coll == i64::MAX must not overflow when adding num_rel_ret.
        let mut config = EvalConfig::default();
        config.num_docs_in_coll = i64::MAX as usize;
        let actual = measure.calc(&config, &state);
        assert_eq!(actual, vec![MetricValue::Float((i64::MAX as i128 - 2) as f64)]);

        // Values above i64::MAX (since num_docs_in_coll is usize) must also stay positive.
        config.num_docs_in_coll = (i64::MAX as usize) + 1;
        let actual = measure.calc(&config, &state);
        assert_eq!(actual, vec![MetricValue::Float((i64::MAX as i128 - 1) as f64)]);
    }
}
