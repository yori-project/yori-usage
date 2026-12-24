//! A report as the app sends it: exactly these fields, or it is refused.

mod system;
mod version;

use std::fmt;

use serde::de::value::MapAccessDeserializer;
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub use self::system::System;
pub use self::version::Version;

const MOST_MACHINES: usize = 256;
const MOST_SESSIONS: u32 = 100_000;

/// What one install said about one day.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub install: UsageId,
    /// The system the app was built for. None: it didn't say.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub system: Option<System>,
    /// The app's release. None: it didn't say, or isn't a release.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub version: Option<Version>,
    #[serde(deserialize_with = "machines")]
    pub machines: Vec<Machine>,
}

/// One machine the install's person owns.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    /// None: its daemon never told one.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub id: Option<UsageId>,
    /// None: the machine wasn't reached.
    #[serde(default, deserialize_with = "session_count", skip_serializing_if = "Option::is_none")]
    pub sessions: Option<u32>,
    /// The system its daemon was built for. None: it didn't say.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub system: Option<System>,
    /// Its daemon's release. None: it didn't say, or isn't a release.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub version: Option<Version>,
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

    /// A report in the first shape, which has no system or version anywhere.
    /// A field that is there is never None, so None is one left out.
    pub fn parse_v1(body: &[u8]) -> Result<Self, NotAReport> {
        let report = Self::parse(body)?;
        let is_first_shape = report.system.is_none()
            && report.version.is_none()
            && report.machines.iter().all(|machine| machine.system.is_none() && machine.version.is_none());
        is_first_shape.then_some(report).ok_or(NotAReport)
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

    pub use super::version::tests::version;

    pub fn usage_id(number: u128) -> UsageId {
        UsageId(number)
    }

    const INSTALL: &str = "9f2c0000000000000000000000000001";

    const FULL: &str = r#"{"install":"9f2c0000000000000000000000000001","system":"macos","version":"0.1.31","machines":[{"id":"9f2c0000000000000000000000000001","sessions":3,"system":"linux","version":"0.1.30"},{"system":"windows"}]}"#;

    fn with_machines(machines: &str) -> Result<Report, NotAReport> {
        let body = format!(r#"{{"install":"{INSTALL}","machines":{machines}}}"#);
        let report = Report::parse(body.as_bytes());
        assert_eq!(Report::parse_v1(body.as_bytes()), report, "a report without the new fields is one on both routes");
        report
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
                Machine { id, sessions: Some(3), ..Machine::default() },
                Machine { id, ..Machine::default() },
                Machine { sessions: Some(0), ..Machine::default() },
                Machine::default(),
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
            format!(r#"{{"install":"{INSTALL}","machines":[],"name":"laptop"}}"#),
            format!(r#"{{"install":"{INSTALL}","install":"{INSTALL}","machines":[]}}"#),
            format!("{good}{good}"),
        ] {
            assert_eq!(Report::parse(body.as_bytes()), Err(NotAReport), "{body}");
        }
    }

    #[test]
    fn takes_the_system_and_version_of_the_install_and_of_each_machine() {
        let report = Report::parse(FULL.as_bytes()).unwrap();
        assert_eq!((report.system, report.version), (Some(System::Macos), Version::parse("0.1.31")));
        let machines: Vec<_> = report.machines.iter().map(|machine| (machine.system, machine.version)).collect();
        assert_eq!(machines, [(Some(System::Linux), Version::parse("0.1.30")), (Some(System::Windows), None)]);
    }

    #[test]
    fn the_first_shape_has_no_system_or_version_anywhere() {
        for field in [r#""system":"macos""#, r#""version":"0.1.31""#] {
            for body in [
                format!(r#"{{"install":"{INSTALL}",{field},"machines":[]}}"#),
                format!(r#"{{"install":"{INSTALL}","machines":[{{}},{{{field}}}]}}"#),
            ] {
                assert!(Report::parse(body.as_bytes()).is_ok(), "{body}");
                assert_eq!(Report::parse_v1(body.as_bytes()), Err(NotAReport), "{body}");
            }
        }
    }

    #[test]
    fn refuses_a_system_or_version_of_another_shape() {
        for field in [
            r#""system":null"#,
            r#""system":"""#,
            r#""system":"macOS""#,
            r#""system":"freebsd""#,
            r#""system":0"#,
            r#""system":{"macos":null}"#,
            r#""system":"macos","system":"linux""#,
            r#""version":null"#,
            r#""version":31"#,
            r#""version":"0.1""#,
            r#""version":"0.1.100000""#,
        ] {
            for body in [
                format!(r#"{{"install":"{INSTALL}",{field},"machines":[]}}"#),
                format!(r#"{{"install":"{INSTALL}","machines":[{{{field}}}]}}"#),
            ] {
                assert_eq!(Report::parse(body.as_bytes()), Err(NotAReport), "{body}");
            }
        }
    }
}
