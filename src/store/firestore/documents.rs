//! Where reports and totals are kept in Firestore, and a report's fields.

use jiff::civil::Date;
use serde_json::{Value, json};

use super::values::{fields_from_json, fields_to_json};
use crate::store::StoredReport;
use crate::totals::Totals;
use crate::totals::period::Period;

pub struct Documents {
    root: String,
}

impl Documents {
    pub fn of(project: &str) -> Self {
        Self { root: format!("projects/{project}/databases/(default)/documents") }
    }

    pub fn root(&self) -> &str {
        &self.root
    }

    /// One for an install and day, so a later report that day replaces it.
    pub fn report(&self, report: &StoredReport) -> String {
        format!("{}/reports/{}-{}", self.root, report.day, report.report.install)
    }

    pub fn totals(&self, period: Period) -> String {
        format!("{}/totals/{period}", self.root)
    }

    /// The next `limit` reports from `first` to `last`, those following
    /// `after` in the order of their days and names.
    pub fn reports_query(&self, first: Date, last: Date, after: Option<&StoredReport>, limit: usize) -> Value {
        let day_is = |op: &str, day: Date| json!({ "fieldFilter": { "field": { "fieldPath": "day" }, "op": op, "value": text(day) } });
        let filters = [day_is("GREATER_THAN_OR_EQUAL", first), day_is("LESS_THAN_OR_EQUAL", last)];
        let mut query = json!({
            "from": [{ "collectionId": "reports" }],
            "where": { "compositeFilter": { "op": "AND", "filters": filters } },
            "orderBy": [{ "field": { "fieldPath": "day" } }, { "field": { "fieldPath": "__name__" } }],
            "limit": limit,
        });
        if let Some(after) = after {
            let place = [text(after.day), json!({ "referenceValue": self.report(after) })];
            query["startAt"] = json!({ "values": place, "before": false });
        }
        query
    }
}

/// Everything stored of a report: `expires` is what Firestore's expiry rule
/// deletes it by.
pub fn report_fields(stored: &StoredReport) -> Value {
    let mut report = serde_json::to_value(&stored.report).expect("a report is plain JSON");
    report["day"] = json!(stored.day);
    let mut fields = fields_from_json(report);
    fields["expires"] = json!({ "timestampValue": stored.expires() });
    fields
}

/// None when the document isn't one `report_fields` made.
pub fn read_report(mut document: Value) -> Option<StoredReport> {
    let fields = document.get_mut("fields")?;
    fields.as_object_mut()?.remove("expires")?;
    let mut report = fields_to_json(fields)?;
    let day = serde_json::from_value(report.remove("day")?).ok()?;
    Some(StoredReport { day, report: serde_json::from_value(report.into()).ok()? })
}

/// None when the document isn't one `Store::save_totals` made.
pub fn read_totals(document: &Value) -> Option<Totals> {
    serde_json::from_value(fields_to_json(document.get("fields")?)?.into()).ok()
}

fn text(day: Date) -> Value {
    json!({ "stringValue": day })
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::report::tests::{usage_id, version};
    use crate::report::{Machine, Report, System};

    #[test]
    fn a_stored_report_is_its_fields_its_day_and_its_expiry() {
        let machines = vec![
            Machine {
                id: Some(usage_id(2)),
                sessions: Some(3),
                system: Some(System::Linux),
                version: version("0.1.30"),
            },
            Machine::default(),
        ];
        let report = Report { install: usage_id(1), system: Some(System::Macos), version: version("0.1.31"), machines };
        let stored = StoredReport { day: date(2026, 1, 1), report };
        let fields = report_fields(&stored);
        assert_eq!(
            fields,
            json!({
                "install": { "stringValue": "00000000000000000000000000000001" },
                "system": { "stringValue": "macos" },
                "version": { "stringValue": "0.1.31" },
                "machines": { "arrayValue": { "values": [
                    { "mapValue": { "fields": {
                        "id": { "stringValue": "00000000000000000000000000000002" },
                        "sessions": { "integerValue": "3" },
                        "system": { "stringValue": "linux" },
                        "version": { "stringValue": "0.1.30" },
                    } } },
                    { "mapValue": { "fields": {} } },
                ] } },
                "day": { "stringValue": "2026-01-01" },
                "expires": { "timestampValue": "2026-04-02T00:00:00Z" },
            })
        );
        assert_eq!(read_report(json!({ "fields": fields })), Some(stored));
    }

    #[test]
    fn a_report_that_said_no_system_or_version_is_stored_and_read_without_them() {
        let machines = vec![Machine { sessions: Some(3), ..Machine::default() }];
        let report = Report { install: usage_id(1), system: None, version: None, machines };
        let stored = StoredReport { day: date(2026, 1, 1), report };
        let fields = json!({
            "install": { "stringValue": "00000000000000000000000000000001" },
            "machines": { "arrayValue": { "values": [
                { "mapValue": { "fields": { "sessions": { "integerValue": "3" } } } },
            ] } },
            "day": { "stringValue": "2026-01-01" },
            "expires": { "timestampValue": "2026-04-02T00:00:00Z" },
        });
        assert_eq!(report_fields(&stored), fields);
        assert_eq!(read_report(json!({ "fields": fields })), Some(stored));
    }
}
