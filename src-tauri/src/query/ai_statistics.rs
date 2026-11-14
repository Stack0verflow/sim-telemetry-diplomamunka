/** Penalty used to calculate the pace consistency score. */
const PACE_VARIATION_PENALTY: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NumericStatistics {
    pub count: usize,
    pub minimum: f64,
    pub maximum: f64,
    pub sum: f64,
    pub average: f64,
    pub median: f64,
    pub sample_standard_deviation: Option<f64>,
    pub variation_percentage: Option<f64>,
    pub consistency_score: Option<f64>,
}

pub(crate) fn numeric_statistics(values: &[f64]) -> Option<NumericStatistics> {
    if values.is_empty() {
        return None;
    }

    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let count = sorted.len();
    let sum = sorted.iter().sum::<f64>();
    let average = sum / count as f64;
    let middle = count / 2;
    let median = if count % 2 == 0 {
        (sorted[middle - 1] + sorted[middle]) / 2.0
    } else {
        sorted[middle]
    };
    let sample_standard_deviation = (count > 1).then(|| {
        (sorted
            .iter()
            .map(|value| (value - average).powi(2))
            .sum::<f64>()
            / (count - 1) as f64)
            .sqrt()
    });
    let variation_percentage = sample_standard_deviation
        .filter(|_| median != 0.0)
        .map(|value| value / median.abs() * 100.0);
    let consistency_score = variation_percentage
        .map(|value| (100.0 - value * PACE_VARIATION_PENALTY).clamp(0.0, 100.0));

    Some(NumericStatistics {
        count,
        minimum: round_three(sorted[0]),
        maximum: round_three(sorted[count - 1]),
        sum: round_three(sum),
        average: round_three(average),
        median: round_three(median),
        sample_standard_deviation: sample_standard_deviation.map(round_three),
        variation_percentage: variation_percentage.map(round_three),
        consistency_score: consistency_score.map(round_three),
    })
}

/** Rounds a floating-point value to three decimal places. */
pub(crate) fn round_three(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validated_statistics_match_the_existing_contract() {
        let statistics = numeric_statistics(&[90000.0, 91000.0]).unwrap();
        assert_eq!(statistics.count, 2);
        assert_eq!(statistics.average, 90500.0);
        assert_eq!(statistics.median, 90500.0);
        assert_eq!(statistics.sample_standard_deviation, Some(707.107));
        assert_eq!(statistics.variation_percentage, Some(0.781));
        assert_eq!(statistics.consistency_score, Some(93.749));

        let single = numeric_statistics(&[90000.0]).unwrap();
        assert_eq!(single.sample_standard_deviation, None);
        assert_eq!(single.consistency_score, None);
    }

    #[test]
    fn empty_and_unsorted_odd_collections_have_expected_statistics() {
        assert_eq!(numeric_statistics(&[]), None);

        let values = [3.0, 1.0, 2.0];
        let statistics = numeric_statistics(&values).unwrap();
        assert_eq!(values, [3.0, 1.0, 2.0]);
        assert_eq!(statistics.count, 3);
        assert_eq!(statistics.minimum, 1.0);
        assert_eq!(statistics.maximum, 3.0);
        assert_eq!(statistics.sum, 6.0);
        assert_eq!(statistics.average, 2.0);
        assert_eq!(statistics.median, 2.0);
        assert_eq!(statistics.sample_standard_deviation, Some(1.0));
    }

    #[test]
    fn zero_median_omits_relative_statistics_and_large_variation_is_clamped() {
        let zero_median = numeric_statistics(&[-1.0, 0.0, 1.0]).unwrap();
        assert_eq!(zero_median.median, 0.0);
        assert_eq!(zero_median.sample_standard_deviation, Some(1.0));
        assert_eq!(zero_median.variation_percentage, None);
        assert_eq!(zero_median.consistency_score, None);

        let inconsistent = numeric_statistics(&[1.0, 100.0]).unwrap();
        assert_eq!(inconsistent.consistency_score, Some(0.0));
        assert_eq!(round_three(-1.2346), -1.235);
    }
}
