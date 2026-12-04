use crate::metrics::common::{validate_float_cutoffs, MeasureParseError};
use crate::metrics::{EvalConfig, EvalState, EvaluationType, Measure, MetricValue, ValueFormat};

pub struct RprecMultMeasure {
    multipliers: Vec<f64>,
    sub_metrics: Vec<String>,
}

impl RprecMultMeasure {
    pub fn new(multipliers: Vec<f64>) -> Result<Self, MeasureParseError> {
        let (multipliers, sub_metrics) = validate_float_cutoffs(
            multipliers,
            "Rprec_mult",
            "multiplier",
            |v| v > 0.0,
            "greater than 0.0",
        )?;
        Ok(Self { multipliers, sub_metrics })
    }
}

impl Measure for RprecMultMeasure {
    fn name(&self) -> &'static str {
        "Rprec_mult"
    }

    fn short_description(&self) -> &'static str {
        "Precision measured at multiples of R (num_rel)"
    }

    fn explanation(&self) -> &'static str {
        "Precision measured at specified multiples of the relevance pool size R. Useful to determine whether methods are precision-oriented or recall-oriented."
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
        vec![MetricValue::Float(0.0); self.multipliers.len()]
    }

    fn calc(&self, config: &EvalConfig, state: &EvalState) -> Vec<MetricValue> {
        let q_state = match state.get_standard() {
            Some(q) => q,
            None => return self.initial_values(),
        };

        let num_params = self.multipliers.len();
        let mut results = vec![0.0; num_params];

        if q_state.num_rel == 0 {
            return results.into_iter().map(MetricValue::Float).collect();
        }

        // 1. Convert multipliers to rank cutoffs using C's trunc(m * num_rel + 0.9)
        // Kept as f64 to avoid saturating to i64::MAX on huge multipliers (e.g. 1e19, 1e308).
        let cutoffs: Vec<f64> = self
            .multipliers
            .iter()
            .map(|&m| (m * q_state.num_rel as f64 + 0.9).trunc())
            .collect();

        let mut current_cut = (num_params as i64) - 1;

        // 2. Pre-fill any cutoffs that exceed the retrieved length
        while current_cut >= 0 && cutoffs[current_cut as usize] > (q_state.num_ret as f64) {
            let cutoff = cutoffs[current_cut as usize];
            results[current_cut as usize] = if cutoff > 0.0 {
                (q_state.num_rel_ret as f64) / cutoff
            } else {
                0.0
            };
            current_cut -= 1;
        }

        // 3. Scan the retrieved documents backwards to compute precision at exact cutoffs
        let mut rel_so_far = q_state.num_rel_ret;
        for i in (1..=q_state.num_ret).rev() {
            let precis = (rel_so_far as f64) / (i as f64);
            while current_cut >= 0 && (i as f64) == cutoffs[current_cut as usize] {
                results[current_cut as usize] = precis;
                current_cut -= 1;
            }
            if q_state.results_rel_list[i - 1] >= config.relevance_level {
                if rel_so_far > 0 {
                    rel_so_far -= 1;
                }
            }
        }

        results.into_iter().map(MetricValue::Float).collect()
    }

}

impl Default for RprecMultMeasure {
    fn default() -> Self {
        Self::new(vec![0.2, 0.4, 0.6, 0.8, 1.0, 1.2, 1.4, 1.6, 1.8, 2.0])
            .expect("default Rprec_mult cutoffs are valid")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::common::make_mock_state;

    #[test]
    fn test_rprec_mult_standard() {
        let measure = RprecMultMeasure::new(vec![0.5, 1.0, 1.5]).unwrap();
        let config = EvalConfig::default();
        // retrieved: [1, 0, 1], num_rel = 2. num_ret = 3, num_rel_ret = 2.
        // percents: [0.5, 1.0, 1.5]
        // cutoffs:
        //   0.5 * 2 + 0.9 = 1.9 -> 1
        //   1.0 * 2 + 0.9 = 2.9 -> 2
        //   1.5 * 2 + 0.9 = 3.9 -> 3
        // All cutoffs <= num_ret (3).
        // Let's trace reverse scan:
        // i = 3: precis = 2 / 3 = 0.666667.
        //   Is 3 == cutoffs[2] (3)? Yes, results[2] = 0.666667.
        //   results_rel_list[2] is 1 (relevant) -> rel_so_far becomes 1.
        // i = 2: precis = 1 / 2 = 0.5.
        //   Is 2 == cutoffs[1] (2)? Yes, results[1] = 0.5.
        //   results_rel_list[1] is 0 (non-relevant) -> rel_so_far remains 1.
        // i = 1: precis = 1 / 1 = 1.0.
        //   Is 1 == cutoffs[0] (1)? Yes, results[0] = 1.0.
        //   results_rel_list[0] is 1 -> rel_so_far becomes 0.
        let state = make_mock_state(vec![1, 0, 1], 2);
        let actual = measure.calc(&config, &EvalState::Standard(state));
        assert_eq!(actual.len(), 3);
        assert_eq!(actual[0], MetricValue::Float(1.0));
        assert_eq!(actual[1], MetricValue::Float(0.5));
        if let MetricValue::Float(v) = actual[2] {
            assert!((v - 0.66666667).abs() < 1e-6);
        } else {
            panic!("Expected float value");
        }
    }

    #[test]
    fn test_rprec_mult_unsorted_cutoffs() {
        let measure = RprecMultMeasure::new(vec![1.5, 0.5, 1.0]).unwrap();
        assert_eq!(
            measure.sub_metrics(),
            vec!["Rprec_mult_0.50", "Rprec_mult_1.00", "Rprec_mult_1.50"]
        );
        let config = EvalConfig::default();
        let state = EvalState::Standard(make_mock_state(vec![1, 0, 1], 2));
        let actual = measure.calc(&config, &state);
        assert_eq!(actual[0], MetricValue::Float(1.0));
        assert_eq!(actual[1], MetricValue::Float(0.5));
        if let MetricValue::Float(v) = actual[2] {
            assert!((v - (2.0 / 3.0)).abs() < 1e-12);
        } else {
            panic!("Expected float value");
        }
    }

    #[test]
    fn test_rprec_mult_rejects_colliding_formatted_labels() {
        let err = RprecMultMeasure::new(vec![1.001, 0.999]).err().unwrap();
        assert!(err.message.contains("both give the name 'Rprec_mult_1.00'"));
    }

    #[test]
    fn test_rprec_mult_huge_multipliers_use_f64_trunc() {
        let config = EvalConfig::default();
        let state = EvalState::Standard(make_mock_state(vec![1, 0, 1], 2));

        // 1e19 * 2 + 0.9 = 2e19 (> i64::MAX), so precision is 2 / 2e19 = 1e-19 (not 2 / i64::MAX).
        let m_big = RprecMultMeasure::new(vec![1e19]).unwrap();
        assert_eq!(m_big.calc(&config, &state), vec![MetricValue::Float(2.0 / 2e19)]);

        // 1e308 * 2 overflows to inf; trunc(inf) = inf, 2 / inf = 0.0.
        let m_inf = RprecMultMeasure::new(vec![1e308]).unwrap();
        assert_eq!(m_inf.calc(&config, &state), vec![MetricValue::Float(0.0)]);
    }

    #[test]
    fn test_rprec_mult_rejects_invalid_cutoffs() {
        assert!(RprecMultMeasure::new(vec![]).is_err());
        assert!(RprecMultMeasure::new(vec![f64::NAN]).is_err());
        assert!(RprecMultMeasure::new(vec![f64::INFINITY]).is_err());
        assert!(RprecMultMeasure::new(vec![f64::NEG_INFINITY]).is_err());
        assert!(RprecMultMeasure::new(vec![0.0]).is_err());
        assert!(RprecMultMeasure::new(vec![-0.0]).is_err());
        assert!(RprecMultMeasure::new(vec![-0.5, 1.0]).is_err());
        assert!(RprecMultMeasure::new(vec![1.0, 1.0]).is_err());
        assert!(RprecMultMeasure::new(vec![0.2, 2.0]).is_ok());
    }
}
