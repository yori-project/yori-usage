//! How a count is spread: how many had none, one, two and so on.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Spread {
    pub none: u32,
    pub one: u32,
    pub two: u32,
    pub three_to_five: u32,
    pub six_to_ten: u32,
    pub eleven_to_twenty: u32,
    pub more: u32,
    /// None when nothing was counted.
    pub median: Option<f64>,
}

impl Spread {
    pub fn of(mut counts: Vec<u32>) -> Self {
        counts.sort_unstable();
        let mut spread = Self { median: median_of_sorted(&counts), ..Self::default() };
        for count in counts {
            *spread.range_of(count) += 1;
        }
        spread
    }

    fn range_of(&mut self, count: u32) -> &mut u32 {
        match count {
            0 => &mut self.none,
            1 => &mut self.one,
            2 => &mut self.two,
            3..=5 => &mut self.three_to_five,
            6..=10 => &mut self.six_to_ten,
            11..=20 => &mut self.eleven_to_twenty,
            _ => &mut self.more,
        }
    }
}

fn median_of_sorted(counts: &[u32]) -> Option<f64> {
    let upper = *counts.get(counts.len() / 2)?;
    let lower = counts[(counts.len() - 1) / 2];
    Some((f64::from(lower) + f64::from(upper)) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_count_falls_in_its_range() {
        let spread = Spread::of(vec![0, 1, 2, 3, 5, 6, 10, 11, 20, 21, 100_000]);
        let expected = Spread {
            none: 1,
            one: 1,
            two: 1,
            three_to_five: 2,
            six_to_ten: 2,
            eleven_to_twenty: 2,
            more: 2,
            median: Some(6.0),
        };
        assert_eq!(spread, expected);
    }

    #[test]
    fn the_median_is_the_middle_or_halfway_between_the_two() {
        assert_eq!(Spread::of(vec![]).median, None);
        assert_eq!(Spread::of(vec![9, 1, 2]).median, Some(2.0));
        assert_eq!(Spread::of(vec![4, 1, 2, 9]).median, Some(3.0));
        assert_eq!(Spread::of(vec![2, 1]).median, Some(1.5));
    }
}
