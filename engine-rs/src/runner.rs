use std::io::Read;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct RunResult {
    pub ok: bool,
    pub code: i32,
    pub out: String,
    pub err: String,
}

pub type Runner<'a> = &'a dyn Fn(&str, &[&str]) -> RunResult;

const TIMEOUT: Duration = Duration::from_secs(10);

fn drain<R: Read + Send + 'static>(stream: Option<R>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut inner) = stream {
            let mut bytes = Vec::new();
            let _ = inner.read_to_end(&mut bytes);
            text = String::from_utf8_lossy(&bytes).into_owned();
        }
        text
    })
}

pub fn system_run(cmd: &str, args: &[&str]) -> RunResult {
    system_run_for(cmd, args, TIMEOUT)
}

pub fn system_run_for(cmd: &str, args: &[&str], timeout: Duration) -> RunResult {
    let spawned = Command::new(cmd).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(_) => return RunResult { ok: false, code: -1, out: String::new(), err: String::new() },
    };
    let out = drain(child.stdout.take());
    let err = drain(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => thread::sleep(Duration::from_millis(5)),
            Err(_) => break None,
        }
    };
    let out = out.join().unwrap_or_default();
    let err = err.join().unwrap_or_default();
    match status {
        Some(status) => RunResult { ok: status.success(), code: status.code().unwrap_or(-1), out, err },
        None => RunResult { ok: false, code: -1, out, err },
    }
}

pub fn is_root() -> bool {
    #[cfg(unix)]
    {
        unsafe { libc::getuid() == 0 }
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn needs_consent(err: &str) -> bool {
    let lower = err.to_lowercase();
    ["password is required", "a terminal is required", "not allowed to execute"].iter().any(|needle| lower.contains(needle))
}
