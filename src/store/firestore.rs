//! The store on Google's Firestore, through its REST API.
//!
//! Requests name documents in their bodies only, never in the URL, so an
//! error about a URL can't hold an install's ID.

mod documents;
mod federation;
mod google_access;
mod values;

use std::collections::BTreeSet;
use std::time::Duration;

use jiff::civil::Date;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use ureq::Agent;

use self::documents::{Documents, read_report, read_totals, report_fields};
use self::federation::Federation;
use self::google_access::{Access, Metadata, TokenSource};
use super::{Store, StoreError, StoredReport};
use crate::totals::Totals;
use crate::totals::period::Period;

const CALL_TIMEOUT: Duration = Duration::from_secs(20);
/// Reports read at once. A report of 256 machines is about 150 KB as Firestore
/// writes it, so even a page of those fits in an answer.
const REPORTS_A_PAGE: usize = 300;
const MOST_ANSWER_BYTES: u64 = 64 * 1024 * 1024;

pub struct Firestore {
    agent: Agent,
    access: Access,
    documents: Documents,
}

impl Firestore {
    /// The emulator `FIRESTORE_EMULATOR_HOST` names; else the project
    /// `GOOGLE_CLOUD_PROJECT` names, for a program outside Google Cloud; else
    /// the project the program runs in.
    pub fn from_environment() -> Result<Self, StoreError> {
        let agent = Agent::config_builder()
            .timeout_global(Some(CALL_TIMEOUT))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .new_agent();
        let (access, project) = if let Ok(host) = std::env::var("FIRESTORE_EMULATOR_HOST") {
            (Access::emulator(&host), "demo-yori-usage".to_owned())
        } else if let Ok(project) = std::env::var("GOOGLE_CLOUD_PROJECT") {
            (Access::google(TokenSource::Federation(Federation::from_environment()?)), project)
        } else {
            let metadata = Metadata::google();
            let project = metadata.project(&agent)?;
            (Access::google(TokenSource::Metadata(metadata)), project)
        };
        Ok(Self { agent, access, documents: Documents::of(&project) })
    }

    fn call<T: DeserializeOwned>(&self, method: &str, body: &Value) -> Result<T, StoreError> {
        let url = format!("{}/v1/{}:{method}", self.access.host(), self.documents.root());
        let answer = self
            .agent
            .post(url)
            .header("authorization", self.access.authorization(&self.agent)?)
            .header("content-type", "application/json")
            .send(body.to_string());
        read_json(answer)
    }

    /// Creates the document or replaces all of it.
    fn write(&self, name: String, fields: Value) -> Result<(), StoreError> {
        let write = json!({ "writes": [{ "update": { "name": name, "fields": fields } }] });
        self.call::<Value>("commit", &write).map(drop)
    }

    fn page_of_reports(&self, first: Date, last: Date, after: Option<&StoredReport>) -> Result<Vec<Value>, StoreError> {
        let query = json!({ "structuredQuery": self.documents.reports_query(first, last, after, REPORTS_A_PAGE) });
        let mut answers: Vec<Value> = self.call("runQuery", &query)?;
        Ok(answers.iter_mut().filter_map(|answer| answer.get_mut("document").map(Value::take)).collect())
    }
}

impl Store for Firestore {
    fn save_report(&self, report: &StoredReport) -> Result<(), StoreError> {
        self.write(self.documents.report(report), report_fields(report))
    }

    fn reports(&self, first: Date, last: Date) -> Result<Vec<StoredReport>, StoreError> {
        let mut reports: Vec<StoredReport> = Vec::new();
        loop {
            let page = self.page_of_reports(first, last, reports.last())?;
            let is_last = page.len() < REPORTS_A_PAGE;
            for document in page {
                reports.push(read_report(document).ok_or(StoreError::Unreadable("a stored report"))?);
            }
            if is_last {
                return Ok(reports);
            }
        }
    }

    fn with_totals(&self, periods: &BTreeSet<Period>) -> Result<BTreeSet<Period>, StoreError> {
        let names: Vec<String> = periods.iter().map(|period| self.documents.totals(*period)).collect();
        let request = json!({ "documents": names, "mask": { "fieldPaths": ["period"] } });
        let answers: Vec<Value> = self.call("batchGet", &request)?;
        let found: BTreeSet<&str> = answers.iter().filter_map(|answer| answer["found"]["name"].as_str()).collect();
        Ok(periods.iter().filter(|period| found.contains(self.documents.totals(**period).as_str())).copied().collect())
    }

    fn totals(&self, periods: &BTreeSet<Period>) -> Result<Vec<Totals>, StoreError> {
        let names: Vec<String> = periods.iter().map(|period| self.documents.totals(*period)).collect();
        let mut answers: Vec<Value> = self.call("batchGet", &json!({ "documents": names }))?;
        let documents = answers.iter_mut().filter_map(|answer| answer.get_mut("found").map(Value::take));
        documents.map(|document| read_totals(&document).ok_or(StoreError::Unreadable("stored totals"))).collect()
    }

    fn save_totals(&self, totals: &Totals) -> Result<(), StoreError> {
        let fields = serde_json::to_value(totals).expect("totals are plain JSON");
        self.write(self.documents.totals(totals.period), values::fields_from_json(fields))
    }
}

/// The JSON of a successful answer. Errors leave out what the answer said,
/// which may quote what was stored.
fn read_json<T: DeserializeOwned>(
    answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<T, StoreError> {
    let unreachable = |error: ureq::Error| StoreError::Unreachable(error.to_string());
    let mut answer = answer.map_err(unreachable)?;
    if !answer.status().is_success() {
        return Err(StoreError::Refused(answer.status().as_u16()));
    }
    let body = answer.body_mut().with_config().limit(MOST_ANSWER_BYTES).read_to_vec().map_err(unreachable)?;
    serde_json::from_slice(&body).map_err(|_| StoreError::Unreadable("not the JSON expected"))
}

#[cfg(test)]
mod tests;
