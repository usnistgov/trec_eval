use crate::metrics::common::MeasureParseError;
use crate::metrics::{EvalConfig, EvalState, EvaluationType, Measure, MetricValue, ValueFormat};

pub struct RelstringMeasure {
    len: usize,
    sub_metrics: Vec<String>,
}

impl RelstringMeasure {
    pub fn new(len: usize, params_str: &str) -> Result<Self, MeasureParseError> {
        let name = if params_str.is_empty() {
            "relstring".to_string()
        } else {
            format!("relstring_{}", params_str)
        };
        Ok(Self { len, sub_metrics: vec![name] })
    }

    /// Parse `relstring` parameter string. Accepts floating-point syntax (e.g.
    /// `1e300`, `10.0`) for C `trec_eval` compatibility, while converting the
    /// actual parameter value to a non-negative integer length (`usize`),
    /// truncated toward zero and saturated at `usize::MAX`.
    pub fn from_params(params: Option<&str>) -> Result<Self, MeasureParseError> {
        let Some(params_str) = params else {
            return Self::new(10, "");
        };
        let trimmed = params_str.trim();
        let v = trimmed.parse::<f64>().map_err(|_| {
            MeasureParseError::new(format!("invalid relstring length '{}'", params_str))
        })?;
        if !v.is_finite() {
            return Err(MeasureParseError::new(format!(
                "non-finite relstring length '{}'",
                params_str
            )));
        }
        if v < 0.0 {
            return Err(MeasureParseError::new(format!(
                "relstring length '{}' must be non-negative",
                params_str
            )));
        }
        let len = if v >= usize::MAX as f64 {
            usize::MAX
        } else {
            v.trunc() as usize
        };
        Self::new(len, params_str)
    }
}

impl Measure for RelstringMeasure {
    fn name(&self) -> &'static str {
        "relstring"
    }

    fn short_description(&self) -> &'static str {
        "Relevance character visualizer string"
    }

    fn explanation(&self) -> &'static str {
        "Relevance string for the first N retrieved docs (default 10; N is an integer length, though floating-point syntax such as 1e300 is accepted and truncated to an integer for C trec_eval compatibility). Displays '0'-'9' for relevance grades, '>' for grades > 9, '-' for non-pool unjudged, '.' for pool unjudged, and '<' otherwise. Only reported for individual queries."
    }

    fn format(&self) -> ValueFormat {
        ValueFormat::Str
    }

    fn is_summary_enabled(&self) -> bool {
        false
    }

    fn eval_type(&self) -> EvaluationType {
        EvaluationType::Standard
    }

    fn sub_metrics(&self) -> Vec<String> {
        self.sub_metrics.clone()
    }

    fn invariants(&self) -> &'static [crate::metrics::invariants::Invariant] {
        crate::metrics::invariants::NONE
    }

    fn initial_values(&self) -> Vec<MetricValue> {
        vec![MetricValue::Str(String::new())]
    }

    fn calc(&self, _config: &EvalConfig, state: &EvalState) -> Vec<MetricValue> {
        let q_state = match state.get_standard() {
            Some(q) => q,
            None => return self.initial_values(),
        };

        let limit = std::cmp::min(self.len, q_state.results_rel_list.len());
        let mut s = String::with_capacity(limit);

        for i in 0..limit {
            let rel = q_state.results_rel_list[i];
            let c = if rel > 9 {
                '>'
            } else if rel >= 0 {
                std::char::from_digit(rel as u32, 10).unwrap_or('<')
            } else if rel == crate::eval::alignment::RELVALUE_NONPOOL {
                '-'
            } else if rel == crate::eval::alignment::RELVALUE_UNJUDGED {
                '.'
            } else {
                '<'
            };
            s.push(c);
        }

        let quoted = format!("'{}'", s);
        vec![MetricValue::Str(quoted)]
    }
}

impl Default for RelstringMeasure {
    fn default() -> Self {
        Self::new(10, "").expect("default relstring length is valid")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::common::make_mock_state;

    #[test]
    fn test_relstring_standard() {
        let measure = RelstringMeasure::default();
        let config = EvalConfig::default();
        // retrieved: [1, 0, -1] (rel, nonrel, unjudged), len = 10
        let state = make_mock_state(vec![1, 0, -1], 1);
        let actual = measure.calc(&config, &EvalState::Standard(state));
        assert_eq!(actual, vec![MetricValue::Str("'10-'".to_string())]);
    }

    #[test]
    fn test_relstring_empty_ranking() {
        let measure = RelstringMeasure::default();
        let config = EvalConfig::default();
        let state = make_mock_state(vec![], 5);
        let actual = measure.calc(&config, &EvalState::Standard(state));
        assert_eq!(actual, vec![MetricValue::Str("''".to_string())]);
    }

    #[test]
    fn test_relstring_zero_and_boundary_lengths() {
        let config = EvalConfig::default();
        let state = EvalState::Standard(make_mock_state(vec![1, 0, -1], 1));

        let zero = RelstringMeasure::new(0, "0").unwrap();
        assert_eq!(zero.sub_metrics(), vec!["relstring_0"]);
        assert_eq!(zero.calc(&config, &state), vec![MetricValue::Str("''".to_string())]);

        let max_ok = RelstringMeasure::new(usize::MAX, "max").unwrap();
        assert_eq!(max_ok.calc(&config, &state), vec![MetricValue::Str("'10-'".to_string())]);
    }

    #[test]
    fn test_relstring_from_params_float_syntax_truncated_to_int() {
        let config = EvalConfig::default();
        let state = EvalState::Standard(make_mock_state(vec![1, 0, 2], 2));

        let huge = RelstringMeasure::from_params(Some("1e300")).unwrap();
        assert_eq!(huge.sub_metrics(), vec!["relstring_1e300"]);
        assert_eq!(huge.calc(&config, &state), vec![MetricValue::Str("'102'".to_string())]);

        let frac = RelstringMeasure::from_params(Some("2.9")).unwrap();
        assert_eq!(frac.len, 2);
        assert_eq!(frac.calc(&config, &state), vec![MetricValue::Str("'10'".to_string())]);

        assert!(RelstringMeasure::from_params(Some("-1")).is_err());
        assert!(RelstringMeasure::from_params(Some("-1e300")).is_err());
        assert!(RelstringMeasure::from_params(Some("nan")).is_err());
        assert!(RelstringMeasure::from_params(Some("inf")).is_err());
        assert!(RelstringMeasure::from_params(Some("5,10")).is_err());
        assert!(RelstringMeasure::from_params(Some("abc")).is_err());
    }
}
