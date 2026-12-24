//! A program outside Google Cloud proves who it is with a short-lived token
//! its own host signs, which Google swaps for one of its own. Nothing secret
//! is ever kept.

use std::path::PathBuf;

use serde_json::json;
use ureq::Agent;

use super::google_access::TokenAnswer;
use super::read_json;
use crate::store::StoreError;

const EXCHANGE: &str = "https://sts.googleapis.com/v1/token";
const SCOPE: &str = "https://www.googleapis.com/auth/datastore";

pub struct Federation {
    exchange: String,
    /// Google's name for the provider that trusts the host.
    provider: String,
    /// Where the host keeps the program's token, and renews it.
    host_token: PathBuf,
}

impl Federation {
    pub fn from_environment() -> Result<Self, StoreError> {
        let variable = |name: &str| std::env::var(name).map_err(|_| StoreError::NotSetUp(format!("{name} isn't set")));
        Ok(Self {
            exchange: EXCHANGE.to_owned(),
            provider: variable("GOOGLE_IDENTITY_PROVIDER")?,
            host_token: variable("HOST_TOKEN_FILE")?.into(),
        })
    }

    pub fn token(&self, agent: &Agent) -> Result<TokenAnswer, StoreError> {
        let host_token = std::fs::read_to_string(&self.host_token)
            .map_err(|error| StoreError::NotSetUp(format!("reading the host's token: {error}")))?;
        let request = json!({
            "grantType": "urn:ietf:params:oauth:grant-type:token-exchange",
            "audience": self.provider,
            "scope": SCOPE,
            "requestedTokenType": "urn:ietf:params:oauth:token-type:access_token",
            "subjectTokenType": "urn:ietf:params:oauth:token-type:jwt",
            "subjectToken": host_token.trim(),
        });
        let answer = agent.post(&self.exchange).header("content-type", "application/json").send(request.to_string());
        read_json(answer).map_err(|error| match error {
            StoreError::Refused(status) => StoreError::HostNotTrusted(status),
            other => other,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::super::google_access::tests::answering;
    use super::super::google_access::{Access, TokenSource};
    use super::*;

    #[test]
    fn the_hosts_token_is_swapped_for_googles() {
        let (address, requests) = answering(&[r#"{"access_token":"googles","expires_in":3599,"token_type":"Bearer"}"#]);
        let host_token = std::env::temp_dir().join(format!("yori-usage-host-token-{}", std::process::id()));
        std::fs::write(&host_token, "hosts\n").unwrap();
        let federation = Federation {
            exchange: format!("http://{address}/v1/token"),
            provider: "a-provider".to_owned(),
            host_token: host_token.clone(),
        };
        let access = Access::google(TokenSource::Federation(federation));
        assert_eq!(access.authorization(&Agent::new_with_defaults()).unwrap(), "Bearer googles");
        std::fs::remove_file(host_token).unwrap();

        let requests = requests.join().unwrap();
        assert_eq!(requests[0].head[0], "POST /v1/token HTTP/1.1");
        let body: Value = serde_json::from_str(&requests[0].body).unwrap();
        assert_eq!((&body["subjectToken"], &body["audience"]), (&json!("hosts"), &json!("a-provider")));
    }

    #[test]
    fn a_missing_host_token_is_said() {
        let federation = Federation {
            exchange: EXCHANGE.to_owned(),
            provider: String::new(),
            host_token: "/nonexistent/token".into(),
        };
        let error = federation.token(&Agent::new_with_defaults()).err().unwrap();
        assert!(error.to_string().starts_with("the store isn't set up: reading the host's token"), "{error}");
    }
}
