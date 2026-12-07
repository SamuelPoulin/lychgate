//! Logging in through greetd, or a development stand-in when greetd isn't running us.

use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;

use greetd_ipc::codec::SyncCodec;
use greetd_ipc::{AuthMessageType, ErrorType, Request, Response};
use zeroize::Zeroize;

use crate::error::{Error, Result};
use crate::system::Session;

/// Accepted by the development backend.
pub const DEV_PASSWORD: &str = "lychgate";

#[derive(Clone, Debug)]
pub enum Backend {
    /// greetd's socket, from `GREETD_SOCK`.
    Greetd(PathBuf),
    Dev,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// greetd starts the session once the greeter exits.
    Started,
    /// Wrong password.
    Denied,
    Failed(String),
}

impl Backend {
    pub fn from_env() -> Backend {
        std::env::var_os("GREETD_SOCK").map_or(Backend::Dev, |sock| Backend::Greetd(sock.into()))
    }

    pub fn is_greetd(&self) -> bool {
        matches!(self, Backend::Greetd(_))
    }

    /// Blocks while PAM thinks, which takes seconds on a wrong password: call it off the UI thread.
    pub fn login(&self, user: &str, password: &str, session: &Session) -> Outcome {
        let sock = match self {
            Backend::Dev if password == DEV_PASSWORD => return Outcome::Started,
            Backend::Dev => return Outcome::Denied,
            Backend::Greetd(sock) => sock,
        };
        connect(sock)
            .and_then(|mut stream| converse(&mut stream, user, password, session))
            .unwrap_or_else(|e| Outcome::Failed(format!("greetd: {e}")))
    }

    /// Runs a power command (`systemctl poweroff` by default). The dev backend only logs it.
    pub fn power(&self, cmd: &[String]) -> Result<()> {
        let command = cmd.join(" ");
        let fail = |reason: String| Error::Command {
            command: command.clone(),
            reason,
        };
        let Some((program, args)) = cmd.split_first() else {
            return Err(fail("no command configured".into()));
        };
        if !self.is_greetd() {
            log::info!("dev backend, not running: {command}");
            return Ok(());
        }
        let out = Command::new(program)
            .args(args)
            .output()
            .map_err(|e| fail(e.to_string()))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(fail(if stderr.is_empty() {
                out.status.to_string()
            } else {
                stderr
            }));
        }
        Ok(())
    }
}

#[cfg(unix)]
fn connect(sock: &Path) -> io::Result<UnixStream> {
    UnixStream::connect(sock)
}

#[cfg(not(unix))]
fn connect(sock: &Path) -> io::Result<io::Empty> {
    Err(io::Error::other(format!("{} needs unix", sock.display())))
}

/// One login attempt in greetd's protocol: create a session, answer its password prompt, then
/// ask greetd to start the desktop session.
pub fn converse<S: Read + Write>(stream: &mut S, user: &str, password: &str, session: &Session) -> io::Result<Outcome> {
    let cmd = session.cmd().map_err(io::Error::other)?;
    let mut request = Request::CreateSession {
        username: user.to_string(),
    };
    let mut answered = false;
    loop {
        let sent = request.write_to(stream);
        if let Request::PostAuthMessageResponse { response: Some(answer) } = &mut request {
            answer.zeroize();
        }
        sent.map_err(io::Error::other)?;
        let response = Response::read_from(stream).map_err(io::Error::other)?;
        request = match (response, &request) {
            // Only a hidden prompt gets the password: a visible one asks for something else.
            (
                Response::AuthMessage {
                    auth_message_type: AuthMessageType::Secret,
                    ..
                },
                _,
            ) if !answered => {
                answered = true;
                Request::PostAuthMessageResponse {
                    response: Some(password.to_string()),
                }
            }
            (
                Response::AuthMessage {
                    auth_message_type: AuthMessageType::Info | AuthMessageType::Error,
                    ..
                },
                _,
            ) => Request::PostAuthMessageResponse { response: None },
            (Response::AuthMessage { auth_message, .. }, _) => {
                cancel(stream);
                return Ok(Outcome::Failed(format!(
                    "only password prompts are supported: {auth_message}"
                )));
            }
            (Response::Success, Request::StartSession { .. }) => return Ok(Outcome::Started),
            (Response::Success, _) => Request::StartSession {
                cmd: cmd.clone(),
                env: session.env(),
            },
            // greetd keeps a failed attempt open until it's cancelled, refusing the next one.
            (
                Response::Error {
                    error_type: ErrorType::AuthError,
                    ..
                },
                _,
            ) => {
                cancel(stream);
                return Ok(Outcome::Denied);
            }
            (Response::Error { description, .. }, _) => {
                cancel(stream);
                return Ok(Outcome::Failed(description));
            }
        };
    }
}

fn cancel<S: Read + Write>(stream: &mut S) {
    if Request::CancelSession.write_to(stream).is_ok() {
        Response::read_from(stream).ok();
    }
}
