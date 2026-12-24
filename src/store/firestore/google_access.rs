//! Leave to use Firestore: as the service account the program runs as on
//! Google Cloud, told by the metadata server; elsewhere as an identity Google
//! Cloud trusts; or none for an emulator.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use ureq::Agent;

use super::federation::Federation;
use super::read_json;
use crate::store::StoreError;

/// The metadata server gives a token out again until it has five minutes
/// left, so asking earlier than that would get the same one.
const RENEWED_BEFORE_EXPIRY: Duration = Duration::from_secs(4 * 60);

pub enum Access {
    Google { source: TokenSource, token: Mutex<Option<Token>> },
    Emulator { host: String },
}

pub enum TokenSource {
    Metadata(Metadata),
    Federation(Federation),
}

pub struct Token {
    authorization: String,
    renew_at: Instant,
}

#[derive(Deserialize)]
pub struct TokenAnswer {
    access_token: String,
    expires_in: u64,
}

impl Access {
    pub fn google(source: TokenSource) -> Self {
        Self::Google { source, token: Mutex::new(None) }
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
    /// a new token is asked for once however many need it.
    pub fn authorization(&self, agent: &Agent) -> Result<String, StoreError> {
        let Self::Google { source, token } = self else {
            // The emulator's name for someone its security rules don't bind.
            return Ok("Bearer owner".to_owned());
        };
        let mut token = token.lock().expect("asking for a token never panics");
        if let Some(token) = token.as_ref().filter(|token| Instant::now() < token.renew_at) {
            return Ok(token.authorization.clone());
        }
        let asked_at = Instant::now();
        let answer = source.token(agent)?;
        let lasts = Duration::from_secs(answer.expires_in).saturating_sub(RENEWED_BEFORE_EXPIRY);
        let new = Token { authorization: format!("Bearer {}", answer.access_token), renew_at: asked_at + lasts };
        Ok(token.insert(new).authorization.clone())
    }
}

impl TokenSource {
    fn token(&self, agent: &Agent) -> Result<TokenAnswer, StoreError> {
        match self {
            Self::Metadata(metadata) => read_json(metadata.ask(agent, "instance/service-accounts/default/token")),
            Self::Federation(federation) => federation.token(agent),
        }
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
pub mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    use super::*;

    pub struct Asked {
        /// The request's line and its headers.
        pub head: Vec<String>,
        pub body: String,
    }

    /// A server that gives one answer to each request, then stops and returns
    /// the requests. With its address.
    pub fn answering(answers: &'static [&str]) -> (String, JoinHandle<Vec<Asked>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let requests = std::thread::spawn(move || {
            let answer_next = |answer: &&str| {
                let (mut connection, _) = listener.accept().unwrap();
                let asked = read_request(&mut BufReader::new(&connection));
                let length = answer.len();
                write!(connection, "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{answer}")
                    .unwrap();
                asked
            };
            answers.iter().map(answer_next).collect()
        });
        (address, requests)
    }

    fn read_request(request: &mut impl BufRead) -> Asked {
        let head: Vec<String> = request.lines().map(Result::unwrap).take_while(|line| !line.is_empty()).collect();
        let length = head.iter().find_map(|line| line.to_lowercase().strip_prefix("content-length: ")?.parse().ok());
        let mut body = String::new();
        request.take(length.unwrap_or(0)).read_to_string(&mut body).unwrap();
        Asked { head, body }
    }

    #[test]
    fn the_project_is_asked_as_google_requires() {
        let (host, requests) = answering(&["a-project"]);
        assert_eq!(Metadata { host }.project(&Agent::new_with_defaults()).unwrap(), "a-project");
        let requests = requests.join().unwrap();
        assert_eq!(requests[0].head[0], "GET /computeMetadata/v1/project/project-id HTTP/1.1");
        assert!(requests[0].head.contains(&"metadata-flavor: Google".to_owned()));
    }

    #[test]
    fn a_token_is_used_until_it_is_about_to_expire() {
        let (host, requests) = answering(&[
            r#"{"access_token":"old","expires_in":240,"token_type":"Bearer"}"#,
            r#"{"access_token":"new","expires_in":3599,"token_type":"Bearer"}"#,
        ]);
        let access = Access::google(TokenSource::Metadata(Metadata { host }));
        let tokens = [(); 3].map(|()| access.authorization(&Agent::new_with_defaults()).unwrap());
        assert_eq!(tokens, ["Bearer old", "Bearer new", "Bearer new"]);
        let asked = "GET /computeMetadata/v1/instance/service-accounts/default/token HTTP/1.1";
        let requests = requests.join().unwrap();
        assert!(requests.len() == 2 && requests.iter().all(|request| request.head[0] == asked));
    }
}
