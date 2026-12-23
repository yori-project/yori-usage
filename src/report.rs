//! A report as the app sends it: exactly these fields, or it is refused.

use std::fmt;

use serde::de::value::MapAccessDeserializer;
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const MOST_MACHINES: usize = 256;
const MOST_SESSIONS: u32 = 100_000;

/// What one install said about one day.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub install: UsageId,
    #[serde(deserialize_with = "machines")]
    pub machines: Vec<Machine>,
}

/// One machine the install's person owns.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    /// None: its daemon never told one.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub id: Option<UsageId>,
    /// None: the machine wasn't reached.
    #[serde(default, deserialize_with = "session_count", skip_serializing_if = "Option::is_none")]
    pub sessions: Option<u32>,
}

/// A random ID made only for usage counts: 16 bytes, written as 32
/// lowercase hex digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UsageId(u128);

/// The body wasn't a report. It says nothing about why, because the reason
/// could quote the body in a log.
#[derive(Debug, PartialEq)]
pub struct NotAReport;

impl Report {
    pub fn parse(body: &[u8]) -> Result<Self, NotAReport> {
        serde_json::from_slice::<Object<Self>>(body).map(|report| report.0).map_err(|_| NotAReport)
    }
}

impl UsageId {
    fn parse(text: &str) -> Option<Self> {
        let is_id = text.len() == 32 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        is_id.then(|| u128::from_str_radix(text, 16).ok().map(Self)).flatten()
    }
}

impl fmt::Display for UsageId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:032x}", self.0)
    }
}

impl Serialize for UsageId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for UsageId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(deserializer)?).ok_or_else(|| D::Error::custom("not a usage ID"))
    }
}

fn machines<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Machine>, D::Error> {
    let machines = Vec::<Object<Machine>>::deserialize(deserializer)?;
    if machines.len() > MOST_MACHINES {
        return Err(D::Error::custom("too many machines"));
    }
    Ok(machines.into_iter().map(|machine| machine.0).collect())
}

fn session_count<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u32>, D::Error> {
    let sessions = present::<D, u32>(deserializer)?;
    if sessions > Some(MOST_SESSIONS) {
        return Err(D::Error::custom("too many sessions"));
    }
    Ok(sessions)
}

/// A field that may be left out but not be `null`, which serde would
/// otherwise take for left out.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// A struct written as a JSON object. Serde alone also takes an array of its
/// fields' values.
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor<T>(std::marker::PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for ObjectVisitor<T> {
            type Value = Object<T>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, fields: A) -> Result<Self::Value, A::Error> {
                T::deserialize(MapAccessDeserializer::new(fields)).map(Object)
            }
        }

        deserializer.deserialize_map(ObjectVisitor(std::marker::PhantomData))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn usage_id(number: u128) -> UsageId {
        UsageId(number)
    }

    const INSTALL: &str = "9f2c0000000000000000000000000001";

    fn with_machines(machines: &str) -> Result<Report, NotAReport> {
        Report::parse(format!(r#"{{"install":"{INSTALL}","machines":{machines}}}"#).as_bytes())
    }

    #[test]
    fn takes_every_kind_of_machine() {
        let report = with_machines(&format!(
            r#"[{{"id":"{INSTALL}","sessions":3}},{{"id":"{INSTALL}"}},{{"sessions":0}},{{}}]"#
        ))
        .unwrap();
        let id = UsageId::parse(INSTALL);
        assert_eq!(report.install, id.unwrap());
        assert_eq!(
            report.machines,
            [
                Machine { id, sessions: Some(3) },
                Machine { id, sessions: None },
                Machine { id: None, sessions: Some(0) },
                Machine { id: None, sessions: None },
            ]
        );
        assert_eq!(with_machines("[]").unwrap().machines, []);
    }

    #[test]
    fn takes_as_many_machines_and_sessions_as_allowed_and_no_more() {
        let machines = |count: usize| format!("[{}]", vec!["{}"; count].join(","));
        assert!(with_machines(&machines(256)).is_ok());
        assert_eq!(with_machines(&machines(257)), Err(NotAReport));
        assert!(with_machines(r#"[{"sessions":100000}]"#).is_ok());
        assert_eq!(with_machines(r#"[{"sessions":100001}]"#), Err(NotAReport));
    }

    #[test]
    fn refuses_machines_of_another_shape() {
        for machines in [
            "null",
            "{}",
            "[null]",
            "[[]]",
            r#"[["9f2c0000000000000000000000000001",3]]"#,
            r#"[{"id":null}]"#,
            r#"[{"id":7}]"#,
            r#"[{"id":"9f2c"}]"#,
            r#"[{"id":"9F2C0000000000000000000000000001"}]"#,
            r#"[{"id":"+f2c0000000000000000000000000001"}]"#,
            r#"[{"sessions":null}]"#,
            r#"[{"sessions":-1}]"#,
            r#"[{"sessions":1.5}]"#,
            r#"[{"sessions":"1"}]"#,
            r#"[{"sessions":1,"sessions":2}]"#,
            r#"[{"name":"laptop"}]"#,
        ] {
            assert_eq!(with_machines(machines), Err(NotAReport), "{machines}");
        }
    }

    #[test]
    fn refuses_bodies_of_another_shape() {
        let good = format!(r#"{{"install":"{INSTALL}","machines":[]}}"#);
        assert!(Report::parse(good.as_bytes()).is_ok());
        for body in [
            String::new(),
            "[]".into(),
            format!(r#"["{INSTALL}",[]]"#),
            format!(r#"{{"install":"{INSTALL}"}}"#),
            r#"{"machines":[]}"#.into(),
            format!(r#"{{"install":"{INSTALL}","machines":[],"version":"1"}}"#),
            format!(r#"{{"install":"{INSTALL}","install":"{INSTALL}","machines":[]}}"#),
            format!("{good}{good}"),
        ] {
            assert_eq!(Report::parse(body.as_bytes()), Err(NotAReport), "{body}");
        }
    }
}
