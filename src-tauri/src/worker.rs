//! Untrusted parsers run in a contained child process (`--worker` / `--worker-daemon`).
//!
//! Read-only parse/render/inspect jobs reuse a persistent contained daemon pool so
//! `pdfium` and open document handles stay warm across calls; mutating repair jobs
//! run in a single-use child. On Android (where `current_exe()` is `app_process`),
//! jobs run in-process behind `catch_unwind`.

#[cfg(not(target_os = "android"))]
use std::io::Read;
#[cfg(test)]
use std::path::PathBuf;
#[cfg(not(target_os = "android"))]
use std::process::{Command, Stdio};
#[cfg(not(target_os = "android"))]
use std::time::{Duration, Instant};

#[cfg(not(target_os = "android"))]
mod containment;
#[cfg(not(target_os = "android"))]
mod daemon;
mod jobs;
#[cfg(not(target_os = "android"))]
mod pool;
mod spec;

pub use jobs::{decode_pdf_error, execute};
pub use spec::Job;

#[cfg(all(unix, not(target_os = "android")))]
use containment::limit_resources;
#[cfg(not(target_os = "android"))]
use containment::{env_allowed, platform};

#[cfg(not(target_os = "android"))]
pub(super) const TIMEOUT: Duration = Duration::from_secs(180);
#[cfg(not(target_os = "android"))]
pub(super) const MAX_OUTPUT_BYTES: u64 = 512 * 1024 * 1024;

/// `--worker` only counts as the first argument (E2.2).
pub fn worker_invocation(args: &[String]) -> Option<&[String]> {
    (args.get(1)? == "--worker").then(|| &args[2..])
}

/// `--worker-daemon` only counts as the sole argument.
pub fn daemon_invocation(args: &[String]) -> bool {
    args.len() == 2 && args[1] == "--worker-daemon"
}

/// Dispatches `--worker-daemon` or `--worker <op> ...` and returns the exit code.
pub fn run_if_worker(args: &[String]) -> Option<i32> {
    if daemon_invocation(args) {
        #[cfg(not(target_os = "android"))]
        return Some(daemon::run_daemon_loop());
        #[cfg(target_os = "android")]
        return Some(2);
    }
    worker_invocation(args).map(run_one_shot)
}

fn run_one_shot(rest: &[String]) -> i32 {
    use std::io::Write as _;
    let job = match Job::parse(rest) {
        Ok(job) => job,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "error: {error}");
            return 2;
        }
    };
    match execute(&job) {
        Ok(json) => {
            let _ = std::io::stdout().write_all(json.as_bytes());
            0
        }
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "error: {error}");
            1
        }
    }
}

/// Shuts down any idle worker daemons on application exit.
pub fn shutdown_pool() {
    #[cfg(not(target_os = "android"))]
    pool::shutdown_global();
}

#[cfg(not(target_os = "android"))]
#[derive(Debug)]
pub(super) enum RunError {
    Spawn(String),
    Job(String),
}

#[cfg(not(target_os = "android"))]
fn run(job: &Job) -> Result<String, RunError> {
    let exe = std::env::current_exe().map_err(|error| RunError::Spawn(format!("worker: {error}")))?;
    let mut command = Command::new(&exe);
    command.arg("--worker").args(job.args()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.env_clear();
    for (name, value) in std::env::vars_os() {
        if env_allowed(&name.to_string_lossy()) {
            command.env(name, value);
        }
    }
    #[cfg(unix)]
    limit_resources(&mut command);
    let mut child = platform::spawn(&mut command).map_err(|error| RunError::Spawn(format!("worker: {error}")))?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");
    let out_reader = std::thread::spawn(move || read_capped(stdout, MAX_OUTPUT_BYTES));
    let err_reader = std::thread::spawn(move || read_capped(stderr, 64 * 1024));

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() > TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(RunError::Job(format!(
                        "the {} parser did not finish within {} seconds; the document was not loaded",
                        job.name(),
                        TIMEOUT.as_secs()
                    )));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(RunError::Spawn(format!("worker: {error}"))),
        }
    };

    let output = out_reader
        .join()
        .map_err(|_| RunError::Spawn("worker: the output reader failed".to_string()))?
        .map_err(RunError::Job)?;
    let errors = err_reader.join().unwrap_or_else(|_| Ok(Vec::new())).unwrap_or_default();
    if !status.success() {
        let detail = String::from_utf8_lossy(&errors);
        let detail = detail.trim();
        let message = if status.code().is_none() || status.code().is_some_and(|code| code as u32 > 0x8000_0000) {
            format!(
                "the {} parser process crashed; the document may be malformed{}",
                job.name(),
                if detail.is_empty() { String::new() } else { format!(" ({detail})") }
            )
        } else if detail.is_empty() {
            format!("the {} parser failed", job.name())
        } else {
            detail.to_string()
        };
        return Err(RunError::Job(message));
    }
    String::from_utf8(output).map_err(|_| RunError::Job(format!("the {} parser returned invalid text", job.name())))
}

/// Runs `job` via the persistent daemon pool (or one-shot for repair). Only
/// a worker that fails to spawn/handshake falls back to in-process execution.
pub fn run_json_or_local(job: &Job) -> Result<String, String> {
    #[cfg(target_os = "android")]
    return run_in_process(job, None);
    #[cfg(not(target_os = "android"))]
    {
        let result = if job.use_pool() { pool::run_global(job) } else { run(job) };
        match result {
            Ok(json) => Ok(json),
            Err(RunError::Job(message)) => Err(message),
            Err(RunError::Spawn(spawn_error)) => run_in_process(job, Some(&spawn_error)),
        }
    }
}

pub fn run_json_decoded<T: serde::de::DeserializeOwned>(job: &Job) -> Result<T, pdfcore::error::PdfError> {
    let json = run_json_or_local(job).map_err(decode_pdf_error)?;
    serde_json::from_str(&json).map_err(|error| pdfcore::error::PdfError::Internal(error.to_string()))
}

fn run_in_process(job: &Job, spawn_error: Option<&str>) -> Result<String, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| execute(job))) {
        Ok(result) => result,
        Err(_) => match spawn_error {
            Some(error) => Err(format!("the {} parser panicked; the document may be malformed ({error})", job.name())),
            None => Err(format!("the {} parser panicked; the document may be malformed", job.name())),
        },
    }
}

#[cfg(not(target_os = "android"))]
fn read_capped(mut stream: impl Read, limit: u64) -> Result<Vec<u8>, String> {
    let mut collected = Vec::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = stream.read(&mut buffer).map_err(|error| format!("worker: {error}"))?;
        if read == 0 {
            return Ok(collected);
        }
        if collected.len() as u64 + read as u64 > limit {
            return Err("the parser returned more data than the safety limit allows".to_string());
        }
        collected.extend_from_slice(&buffer[..read]);
    }
}

#[cfg(test)]
#[path = "worker/pool_tests.rs"]
mod pool_tests;
#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
