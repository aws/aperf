pub mod version;

use serde::{Deserialize, Serialize, Serializer};
use strum_macros::Display;

/// Different statistics of the values contained in a Series
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct Statistics {
    #[serde(serialize_with = "serialize_f64_fixed2")]
    pub avg: f64,
    #[serde(serialize_with = "serialize_f64_fixed2")]
    pub std: f64,
    #[serde(serialize_with = "serialize_f64_fixed2")]
    pub min: f64,
    #[serde(serialize_with = "serialize_f64_fixed2")]
    pub max: f64,
    #[serde(serialize_with = "serialize_f64_fixed2")]
    pub p50: f64,
    #[serde(serialize_with = "serialize_f64_fixed2")]
    pub p90: f64,
    #[serde(serialize_with = "serialize_f64_fixed2")]
    pub p99: f64,
    #[serde(serialize_with = "serialize_f64_fixed2")]
    pub p99_9: f64,
}

impl Statistics {
    /// Computes the statistics of the values, skipping NaN (no value).
    pub fn from_values(values: &[f64]) -> Self {
        let values: Vec<f64> = values.iter().copied().filter(|v| !v.is_nan()).collect();
        let n = values.len();
        if n == 0 {
            return Self::default();
        }

        let mut sum = 0.0;
        let mut min = values[0];
        let mut max = values[0];
        for &value in &values {
            sum += value;
            min = min.min(value);
            max = max.max(value);
        }
        let avg = sum / n as f64;

        let mut sum_sq_diff = 0.0;
        for &value in &values {
            let diff = value - avg;
            sum_sq_diff += diff * diff;
        }
        let std = (sum_sq_diff / n as f64).sqrt();

        let mut sorted_values = values;
        sorted_values.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p50 = sorted_values[(0.5 * n as f64).floor() as usize];
        let p90 = sorted_values[(0.9 * n as f64).floor() as usize];
        let p99 = sorted_values[(0.99 * n as f64).floor() as usize];
        let p99_9 = sorted_values[(0.999 * n as f64).floor() as usize];

        Self {
            avg,
            std,
            min,
            max,
            p50,
            p90,
            p99,
            p99_9,
        }
    }
}

/// Use this function instead of Statistics::from_values when only requiring
/// the average, so that other heavy computations can be skipped. NaN (no value) is skipped.
pub fn get_average(values: &Vec<f64>) -> Option<f64> {
    let values: Vec<f64> = values.iter().copied().filter(|v| !v.is_nan()).collect();
    if values.is_empty() {
        return None;
    }
    Some(values.iter().sum::<f64>() / values.len() as f64)
}

#[derive(Display, Debug, Clone, Copy)]
#[strum(serialize_all = "lowercase")]
pub enum Stat {
    Average,
    Std,
    Min,
    Max,
    P50,
    P90,
    P99,
    P99_9,
}

impl Stat {
    pub fn get_stat(&self, statistics: &Statistics) -> f64 {
        match self {
            Stat::Average => statistics.avg,
            Stat::Std => statistics.std,
            Stat::Min => statistics.min,
            Stat::Max => statistics.max,
            Stat::P50 => statistics.p50,
            Stat::P90 => statistics.p90,
            Stat::P99 => statistics.p99,
            Stat::P99_9 => statistics.p99_9,
        }
    }
}

#[derive(Display, Clone, Copy)]
pub enum Comparator {
    #[strum(serialize = "equal to")]
    Equal,
    #[strum(serialize = "not equal to")]
    NotEqual,
    #[strum(serialize = "greater than")]
    Greater,
    #[strum(serialize = "greater than or equal to")]
    GreaterEqual,
    #[strum(serialize = "less than")]
    Less,
    #[strum(serialize = "less than or euqal to")]
    LessEqual,
}

impl Comparator {
    pub fn compare<T: PartialOrd>(&self, left: T, right: T) -> bool {
        match self {
            Comparator::Equal => left == right,
            Comparator::NotEqual => left != right,
            Comparator::Greater => left > right,
            Comparator::GreaterEqual => left >= right,
            Comparator::Less => left < right,
            Comparator::LessEqual => left <= right,
        }
    }
}

/// Custom Serde serializations
/// Rounds a value to a number of decimal places, e.g. 1.23456 to 4 decimal places is 1.2346
pub fn round_to_decimals(value: f64, decimals: i32) -> f64 {
    let scale = 10_f64.powi(decimals);
    (value * scale).round() / scale
}

/// Custom serializing function for f64 to round all elements to 2 decimal places
pub fn serialize_f64_fixed2<S>(value: &f64, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_f64(round_to_decimals(*value, 2))
}

/// Format a ratio number into percentage delta (e.g. 0.5 is "50% greater than")
pub fn delta_ratio_to_percentage_string(delta_ratio: f64) -> String {
    let abs_delta_ratio = round_to_decimals(delta_ratio.abs() * 100.0, 2);
    if delta_ratio == 0.0 {
        return String::from("equal to");
    }
    let relation_string = if delta_ratio > 0.0 {
        "greater than"
    } else {
        "less than"
    };
    format!("{}% {}", abs_delta_ratio, relation_string)
}

/// Format a difference in a metric's own unit into a delta string (e.g. 10.0 is "10 greater than")
pub fn delta_to_difference_string(delta: f64) -> String {
    if delta == 0.0 {
        return String::from("equal to");
    }
    let relation_string = if delta > 0.0 {
        "greater than"
    } else {
        "less than"
    };
    format!(
        "{} {}",
        formatted_number_string(delta.abs()),
        relation_string
    )
}

/// Format a number into a short string
pub fn formatted_number_string(value: f64) -> String {
    if value.is_nan() {
        String::from("NaN")
    } else if value >= 1e12 {
        format!("{}T", round_to_decimals(value / 1e12, 2))
    } else if value >= 1e9 {
        format!("{}G", round_to_decimals(value / 1e9, 2))
    } else if value >= 1e6 {
        format!("{}M", round_to_decimals(value / 1e6, 2))
    } else if value >= 1e3 {
        format!("{}K", round_to_decimals(value / 1e3, 2))
    } else {
        format!("{}", round_to_decimals(value, 2))
    }
}
