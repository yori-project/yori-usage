//! A published release's number.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

const MOST_DIGITS: usize = 5;

/// Three numbers of at most five digits, joined by dots. A later release is
/// greater.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let mut numbers = text.split('.').map(number);
        let version = Self([numbers.next()??, numbers.next()??, numbers.next()??]);
        numbers.next().is_none().then_some(version)
    }
}

/// Digits only: `parse` alone also takes a plus sign.
fn number(text: &str) -> Option<u32> {
    let is_number = text.len() <= MOST_DIGITS && text.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| text.parse().ok()).flatten()
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self([major, minor, patch]) = self;
        write!(formatter, "{major}.{minor}.{patch}")
    }
}

impl Serialize for Version {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(deserializer)?).ok_or_else(|| de::Error::custom("not a release's number"))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The version `text` says, as a report has it.
    pub fn version(text: &str) -> Option<Version> {
        Some(Version::parse(text).unwrap())
    }

    #[test]
    fn takes_three_numbers_of_at_most_five_digits() {
        for text in ["0.1.31", "0.0.0", "99999.99999.99999"] {
            assert_eq!(Version::parse(text).unwrap().to_string(), text);
        }
        for text in [
            "",
            "0.1",
            "0.1.31.2",
            "0.1.",
            ".1.31",
            "0..31",
            "0.1.100000",
            "v0.1.31",
            "0.1.31-dirty",
            "0.1.+31",
            "0.1.-1",
            " 0.1.31",
            "0.1.31\n",
            "0,1,31",
            "0.1.3\u{0661}",
        ] {
            assert_eq!(Version::parse(text), None, "{text}");
        }
    }

    #[test]
    fn versions_are_ordered_as_numbers() {
        assert!(version("0.1.31") > version("0.1.9"));
        assert!(version("0.10.0") > version("0.9.99"));
        assert!(version("1.0.0") > version("0.99999.0"));
    }
}
