//! Running `lychgate-helper` as root, through pkexec.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// lychgate-helper: installed in lychgate's lib folder, or beside lychgate as cargo builds it.
fn installed() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let bin = me.parent()?;
    let found = [bin.join("../lib/lychgate/lychgate-helper"), bin.join("lychgate-helper")]
        .into_iter()
        .find(|p| p.is_file())?;
    // As polkit's policy names it: /usr/local/lib/…, not /usr/local/bin/../lib/….
    Some(found.canonicalize().unwrap_or(found))
}

/// Runs the helper as root through pkexec, which asks for an administrator's password: `verb`,
/// with `input` on its stdin, else the terminal's. What it said, or why it didn't.
pub fn as_root(verb: &str, input: Option<&[u8]>) -> Result<String, String> {
    let helper = installed().ok_or("lychgate-helper isn't installed beside lychgate: run scripts/install.sh")?;
    let mut child = Command::new("pkexec")
        .arg(&helper)
        .arg(verb)
        .stdin(input.map_or_else(Stdio::inherit, |_| Stdio::piped()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("couldn't run pkexec: {e}"))?;
    if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
        // A dismissed password dialog closes the pipe unread; the exit code says so below.
        let _ = stdin.write_all(input);
    }
    let out = child.wait_with_output().map_err(|e| format!("pkexec: {e}"))?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
    match out.status.code() {
        Some(0) => Ok(said),
        Some(126) => Err("not applied: the password dialog was closed".into()),
        // pkexec's own failures, no polkit agent or no permission: "Error executing…: Not authorized".
        Some(127) => {
            let first = e.lines().next().unwrap_or("not authorized");
            Err(format!("not applied: {}", first.rsplit(": ").next().unwrap_or(first)))
        }
        _ if e.is_empty() => Err(format!("the helper failed ({})", out.status)),
        _ => Err(e),
    }
}

/// `lychgate rollback`: undoes the settings window's last change, or redoes it if it was undone.
pub fn rollback() -> anyhow::Result<()> {
    let said = as_root("rollback", None).map_err(anyhow::Error::msg)?;
    println!("{said}");
    Ok(())
}
