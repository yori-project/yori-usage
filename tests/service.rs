//! The built program itself: what it logs, and what it takes from the command
//! line.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};

const INSTALL: &str = "9f2c0000000000000000000000000001";
const MACHINE: &str = "41ab0000000000000000000000000001";
const SENDER: &str = "203.0.113.7";
const FORGED: &str = "198.51.100.1";
const USER_AGENT: &str = "a-user-agent";

/// A port nothing listens on, so that every report fails to be stored: the
/// path that logs.
const NO_STORE: &str = "127.0.0.1:1";

fn program() -> Command {
    Command::new(env!("CARGO_BIN_EXE_yori-usage"))
}

struct Service {
    process: Child,
    log: BufReader<std::process::ChildStderr>,
    address: SocketAddr,
}

impl Service {
    fn start() -> Self {
        let mut process = program()
            .arg("collect")
            .env("PORT", "0")
            .env("FIRESTORE_EMULATOR_HOST", NO_STORE)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut log = BufReader::new(process.stderr.take().unwrap());
        let mut first_line = String::new();
        log.read_line(&mut first_line).unwrap();
        let port: u16 = first_line.trim().strip_prefix("taking reports on port ").unwrap().parse().unwrap();
        Self { process, log, address: ([127, 0, 0, 1], port).into() }
    }

    /// The status of the answer.
    fn send(&self, path: &str, body: &str) -> String {
        let mut connection = TcpStream::connect(self.address).unwrap();
        write!(
            connection,
            "POST {path} HTTP/1.1\r\nHost: collector\r\nUser-Agent: {USER_AGENT}\r\nX-Forwarded-For: {FORGED}, {SENDER}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = String::new();
        connection.read_to_string(&mut answer).unwrap();
        answer.split(' ').nth(1).unwrap().to_owned()
    }

    /// Asks it to stop as its host does, and returns what it logged since it
    /// started.
    fn stop(mut self) -> String {
        let stopped = Command::new("kill").arg(self.process.id().to_string()).status().unwrap();
        assert!(stopped.success());
        assert!(self.process.wait().unwrap().success());
        let mut log = String::new();
        self.log.read_to_string(&mut log).unwrap();
        log
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[test]
fn the_log_holds_nothing_of_a_report_or_its_sender() {
    let service = Service::start();
    let report = format!(r#"{{"install":"{INSTALL}","machines":[{{"id":"{MACHINE}","sessions":3}}]}}"#);
    assert_eq!(service.send("/v1/report", &report), "503");
    assert_eq!(service.send("/v1/report", &report.replace("sessions", "windows")), "400");
    let machine_field = |field: &str| report.replace("\"sessions\"", &format!("{field},\"sessions\""));
    assert_eq!(service.send("/v2/report", &machine_field(r#""system":"macos","version":"99.88.77""#)), "503");
    assert_eq!(service.send("/v2/report", &machine_field(r#""system":"plan9""#)), "400");
    assert_eq!(service.send("/v2/report", &machine_field(r#""version":"0.1.31-dirty""#)), "400");
    let log = service.stop();
    assert!(log.contains("a report wasn't stored"), "{log}");
    for private in [INSTALL, MACHINE, SENDER, FORGED, USER_AGENT, "windows", "macos", "99.88.77", "plan9", "dirty"] {
        assert!(!log.contains(private), "{private} is in the log: {log}");
    }
}

#[test]
fn anything_but_one_known_command_is_refused() {
    for arguments in [&[][..], &["serve"], &["totals", "all"]] {
        assert_eq!(program().args(arguments).output().unwrap().status.code(), Some(2), "{arguments:?}");
    }
}
