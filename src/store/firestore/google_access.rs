//! Leave to use Firestore: as the service account the program runs as on
//! Google Cloud, told by the metadata server, or none for an emulator.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use ureq::Agent;

use super::read_json;
use crate::store::StoreError;

/// The metadata server gives a token out again until it has five minutes
/// left, so asking earlier than that would get the same one.
const RENEWED_BEFORE_EXPIRY: Duration = Duration::from_secs(4 * 60);

pub enum Access {
    Google { metadata: Metadata, token: Mutex<Option<Token>> },
    Emulator { host: String },
}

pub struct Token {
    authorization: String,
    renew_at: Instant,
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    expires_in: u64,
}

impl Access {
    pub fn google(metadata: Metadata) -> Self {
        Self::Google { metadata, token: Mutex::new(None) }
    }

    pub fn emulator(address: &str) -> Self {
        Self::Emulator { host: format!("http://{address}") }
    }

    pub fn host(&self) -> &str {
        match self {
            Self::Google { .. } => "https://firestore.googleapis.com",
            Self::Emulator { host } => host,
        }
    }

    /// The `Authorization` header's value. Callers wait for one another, so
    /// the metadata server is asked once however many need a new token.
    pub fn authorization(&self, agent: &Agent) -> Result<String, StoreError> {
        let Self::Google { metadata, token } = self else {
            // The emulator's name for someone its security rules don't bind.
            return Ok("Bearer owner".to_owned());
        };
        let mut token = token.lock().expect("asking for a token never panics");
        if let Some(token) = token.as_ref().filter(|token| Instant::now() < token.renew_at) {
            return Ok(token.authorization.clone());
        }
        let asked_at = Instant::now();
        let answer: TokenAnswer = read_json(metadata.ask(agent, "instance/service-accounts/default/token"))?;
        let lasts = Duration::from_secs(answer.expires_in).saturating_sub(RENEWED_BEFORE_EXPIRY);
        let new = Token { authorization: format!("Bearer {}", answer.access_token), renew_at: asked_at + lasts };
        Ok(token.insert(new).authorization.clone())
    }
}

/// The metadata server, which tells a program on Google Cloud where it runs
/// and as whom.
pub struct Metadata {
    host: String,
}

impl Metadata {
    pub fn google() -> Self {
        Self { host: "metadata.google.internal".to_owned() }
    }

    /// The ID of the project the program runs in.
    pub fn project(&self, agent: &Agent) -> Result<String, StoreError> {
        let mut answer = self
            .ask(agent, "project/project-id")
            .map_err(|error| StoreError::Unreachable(format!("asking for the project: {error}")))?;
        if !answer.status().is_success() {
            return Err(StoreError::Refused(answer.status().as_u16()));
        }
        answer.body_mut().read_to_string().map_err(|_| StoreError::Unreadable("the project's ID"))
    }

    fn ask(&self, agent: &Agent, path: &str) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
        agent.get(format!("http://{}/computeMetadata/v1/{path}", self.host)).header("metadata-flavor", "Google").call()
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    use super::*;

    /// A metadata server that gives one answer to each request, then stops
    /// and returns the requests' lines.
    fn answering(answers: &'static [&str]) -> (Metadata, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let metadata = Metadata { host: listener.local_addr().unwrap().to_string() };
        let requests = std::thread::spawn(move || {
            let mut lines = Vec::new();
            for answer in answers {
                let (mut connection, _) = listener.accept().unwrap();
                let request = BufReader::new(&connection).lines().map(Result::unwrap);
                lines.extend(request.take_while(|line| !line.is_empty()));
                let length = answer.len();
                write!(connection, "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{answer}")
                    .unwrap();
            }
            lines
        });
        (metadata, requests)
    }

    #[test]
    fn the_project_is_asked_as_google_requires() {
        let (metadata, requests) = answering(&["a-project"]);
        assert_eq!(metadata.project(&Agent::new_with_defaults()).unwrap(), "a-project");
        let requests = requests.join().unwrap();
        assert_eq!(requests[0], "GET /computeMetadata/v1/project/project-id HTTP/1.1");
        assert!(requests.contains(&"metadata-flavor: Google".to_owned()));
    }

    #[test]
    fn a_token_is_used_until_it_is_about_to_expire() {
        let (metadata, requests) = answering(&[
            r#"{"access_token":"old","expires_in":240,"token_type":"Bearer"}"#,
            r#"{"access_token":"new","expires_in":3599,"token_type":"Bearer"}"#,
        ]);
        let access = Access::google(metadata);
        let tokens = [(); 3].map(|()| access.authorization(&Agent::new_with_defaults()).unwrap());
        assert_eq!(tokens, ["Bearer old", "Bearer new", "Bearer new"]);
        let asked = "GET /computeMetadata/v1/instance/service-accounts/default/token HTTP/1.1";
        assert_eq!(requests.join().unwrap().iter().filter(|line| *line == asked).count(), 2);
    }
}
