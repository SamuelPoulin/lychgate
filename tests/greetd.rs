use std::os::unix::net::UnixStream;

use greetd_ipc::codec::SyncCodec;
use greetd_ipc::{AuthMessageType, ErrorType, Request, Response};
use lychgate::greetd::{self, Backend, Outcome};
use lychgate::system::Session;

fn gnome() -> Session {
    Session {
        id: "gnome".into(),
        name: "GNOME".into(),
        exec: "gnome-session".into(),
        desktops: "GNOME".into(),
    }
}

/// greetd, as far as a greeter can tell: one login attempt open at a time, kept open after a
/// failure until the greeter cancels it, across connections.
struct FakeGreetd {
    password: &'static str,
    /// Whether PAM asks with a visible prompt, as for a one-time code, rather than a hidden one.
    visible: bool,
    configuring: bool,
    started: Option<(Vec<String>, Vec<String>)>,
}

impl FakeGreetd {
    fn new(password: &'static str) -> FakeGreetd {
        FakeGreetd {
            password,
            visible: false,
            configuring: false,
            started: None,
        }
    }

    /// Serves one connection, with the greeter's side on the other end.
    fn serve(&mut self, password: &str) -> Outcome {
        let (mut ours, mut theirs) = UnixStream::pair().unwrap();
        let password = password.to_string();
        let greeter = std::thread::spawn(move || greetd::converse(&mut ours, "ada", &password, &gnome()).unwrap());
        let error = |kind, d: &str| Response::Error {
            error_type: kind,
            description: d.into(),
        };
        while let Ok(request) = Request::read_from(&mut theirs) {
            let reply = match request {
                Request::CreateSession { .. } if self.configuring => {
                    error(ErrorType::Error, "a session is already being configured")
                }
                Request::CreateSession { username } => {
                    assert_eq!(username, "ada");
                    self.configuring = true;
                    Response::AuthMessage {
                        auth_message_type: if self.visible {
                            AuthMessageType::Visible
                        } else {
                            AuthMessageType::Secret
                        },
                        auth_message: "Password: ".into(),
                    }
                }
                Request::PostAuthMessageResponse { response } if response.as_deref() == Some(self.password) => {
                    assert!(!self.visible, "the password went to a visible prompt");
                    Response::Success
                }
                Request::PostAuthMessageResponse { .. } => error(ErrorType::AuthError, "nope"),
                Request::StartSession { cmd, env } => {
                    self.configuring = false;
                    self.started = Some((cmd, env));
                    Response::Success
                }
                Request::CancelSession => {
                    self.configuring = false;
                    Response::Success
                }
            };
            reply.write_to(&mut theirs).unwrap();
        }
        greeter.join().unwrap()
    }
}

#[test]
fn greetd_starts_the_chosen_session() {
    let mut greetd = FakeGreetd::new("hunter2");
    assert_eq!(greetd.serve("hunter2"), Outcome::Started);
    let (cmd, env) = greetd.started.unwrap();
    assert!(cmd.join(" ").contains("exec gnome-session >"), "{cmd:?}");
    assert!(env.contains(&"XDG_CURRENT_DESKTOP=GNOME".into()) && env.contains(&"XDG_SESSION_TYPE=wayland".into()));
}

#[test]
fn the_right_password_works_after_a_wrong_one() {
    let mut greetd = FakeGreetd::new("hunter2");
    assert_eq!(greetd.serve("nope"), Outcome::Denied);
    assert_eq!(greetd.serve("nope"), Outcome::Denied);
    assert_eq!(greetd.serve("hunter2"), Outcome::Started);
}

#[test]
fn the_password_only_answers_a_hidden_prompt() {
    let mut greetd = FakeGreetd {
        visible: true,
        ..FakeGreetd::new("hunter2")
    };
    assert!(matches!(greetd.serve("hunter2"), Outcome::Failed(_)));
    assert!(!greetd.configuring, "the attempt is cancelled");
}

#[test]
fn a_session_starts_the_way_greetd_runs_it() {
    let home = tempfile::tempdir().unwrap();
    let session = Session {
        exec: "printf 'it'\\''s up'".into(),
        ..gnome()
    };
    // What greetd 0.10 does with a session's command: join it with spaces, run it with sh -c.
    let script = format!("exec {}", session.cmd().unwrap().join(" "));
    let status = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .env("HOME", home.path())
        .status()
        .unwrap();
    assert!(status.success());
    let log = std::fs::read_to_string(home.path().join(".local/state/lychgate-session.log")).unwrap();
    assert_eq!(log, "it's up");
}

#[test]
fn a_failing_power_command_says_why() {
    let greetd = Backend::Greetd("/nonexistent".into());
    let err = greetd
        .power(&["sh".into(), "-c".into(), "echo denied >&2; exit 1".into()])
        .unwrap_err();
    assert!(err.to_string().contains("denied"), "{err}");
    let quiet = greetd.power(&["sh".into(), "-c".into(), "exit 3".into()]).unwrap_err();
    assert!(quiet.to_string().contains("exit status: 3"), "{quiet}");
    assert!(greetd.power(&[]).is_err());
}
