//! Persistent contained worker pool (`--worker-daemon`).
//!
//! Keeps a small LIFO pool of warm `--worker-daemon` child processes so repeated
//! PDF preview/tile/info/office requests reuse loaded `pdfium` bindings and open
//! document handles without spawning a new OS process per request.

use super::containment::{env_allowed, platform};
#[cfg(unix)]
use super::containment::{limit_resources_with_cpu, DAEMON_CPU_SECONDS};
use super::{daemon, Job, RunError, MAX_OUTPUT_BYTES, TIMEOUT};
use std::io::{self, ErrorKind, Read};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const MAX_STDERR_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy)]
pub(super) struct PoolConfig {
    pub(super) max_workers: usize,
    pub(super) max_jobs_per_worker: u32,
    pub(super) max_busy: Duration,
    pub(super) idle_ttl: Duration,
    pub(super) job_timeout: Duration,
    pub(super) handshake_timeout: Duration,
}

impl Default for PoolConfig {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
        Self {
            max_workers: cores.clamp(2, 4),
            max_jobs_per_worker: 128,
            max_busy: Duration::from_secs(60),
            idle_ttl: Duration::from_secs(120),
            job_timeout: TIMEOUT,
            handshake_timeout: Duration::from_secs(5),
        }
    }
}

pub(super) type SpawnFn = Box<dyn Fn() -> io::Result<Child> + Send + Sync>;

enum CallOutcome {
    Ok(String),
    JobErr(String),
    Crashed(String),
    TimedOut(String),
    StalePipe,
}

struct DaemonWorker {
    child: Child,
    stdin: Option<ChildStdin>,
    responses: mpsc::Receiver<io::Result<(bool, Vec<u8>)>>,
    stderr_buf: Arc<Mutex<Vec<u8>>>,
    stderr_thread: Option<JoinHandle<()>>,
    jobs_run: u32,
    busy_elapsed: Duration,
    last_used: Instant,
    reaped: bool,
}

impl DaemonWorker {
    fn spawn_with(spawn: &SpawnFn, handshake_timeout: Duration) -> Result<Self, RunError> {
        let mut child = spawn().map_err(|err| RunError::Spawn(format!("worker: {err}")))?;
        let stdin = child.stdin.take().ok_or_else(|| RunError::Spawn("worker: stdin unavailable".into()))?;
        let mut stdout = child.stdout.take().ok_or_else(|| RunError::Spawn("worker: stdout unavailable".into()))?;
        let stderr = child.stderr.take().ok_or_else(|| RunError::Spawn("worker: stderr unavailable".into()))?;

        let stderr_buf = Arc::new(Mutex::new(Vec::new()));
        let stderr_clone = Arc::clone(&stderr_buf);
        let stderr_thread = std::thread::spawn(move || drain_stderr(stderr, stderr_clone));

        let (handshake_tx, handshake_rx) = mpsc::sync_channel::<bool>(1);
        let (resp_tx, resp_rx) = mpsc::sync_channel::<io::Result<(bool, Vec<u8>)>>(1);
        std::thread::spawn(move || {
            let mut magic = [0u8; 4];
            let valid = stdout.read_exact(&mut magic).is_ok() && &magic == daemon::HANDSHAKE_MAGIC;
            if handshake_tx.send(valid).is_err() || !valid {
                return;
            }
            loop {
                let item = daemon::read_response(&mut stdout, MAX_OUTPUT_BYTES as usize);
                let is_err = item.is_err();
                if resp_tx.send(item).is_err() || is_err {
                    break;
                }
            }
        });

        match handshake_rx.recv_timeout(handshake_timeout) {
            Ok(true) => Ok(Self {
                child,
                stdin: Some(stdin),
                responses: resp_rx,
                stderr_buf,
                stderr_thread: Some(stderr_thread),
                jobs_run: 0,
                busy_elapsed: Duration::ZERO,
                last_used: Instant::now(),
                reaped: false,
            }),
            _ => {
                drop(stdin);
                let _ = child.kill();
                let _ = child.wait();
                let _ = stderr_thread.join();
                Err(RunError::Spawn("worker: daemon failed handshake".into()))
            }
        }
    }

    fn is_expired(&mut self, cfg: &PoolConfig) -> bool {
        if self.last_used.elapsed() > cfg.idle_ttl {
            return true;
        }
        !matches!(self.child.try_wait(), Ok(None))
    }

    fn should_recycle(&self, cfg: &PoolConfig) -> bool {
        self.jobs_run >= cfg.max_jobs_per_worker || self.busy_elapsed >= cfg.max_busy
    }

    fn terminate(&mut self) {
        self.stdin.take();
        if !self.reaped {
            let deadline = Instant::now() + Duration::from_millis(120);
            loop {
                match self.child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
                    _ => {
                        let _ = self.child.kill();
                        let _ = self.child.wait();
                        break;
                    }
                }
            }
            self.reaped = true;
        }
        if let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        }
    }

    fn reap_and_stderr(&mut self) -> Option<ExitStatus> {
        self.stdin.take();
        let status = if !self.reaped {
            let deadline = Instant::now() + Duration::from_millis(150);
            let exit = loop {
                match self.child.try_wait() {
                    Ok(Some(status)) => break Some(status),
                    Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
                    _ => {
                        let _ = self.child.kill();
                        break self.child.wait().ok();
                    }
                }
            };
            self.reaped = true;
            exit
        } else {
            None
        };
        if let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        }
        status
    }

    fn execute_job(&mut self, job: &Job, timeout: Duration) -> CallOutcome {
        if let Ok(mut buf) = self.stderr_buf.lock() {
            buf.clear();
        }
        let args = job.args();
        let started = Instant::now();
        let write_result = match self.stdin.as_mut() {
            Some(stdin) => daemon::write_request(stdin, &args),
            None => Err(io::Error::new(ErrorKind::BrokenPipe, "worker stdin closed")),
        };
        if let Err(err) = write_result {
            let status = self.reap_and_stderr();
            if self.jobs_run > 0 {
                return CallOutcome::StalePipe;
            }
            let stderr = self.stderr_buf.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let detail = if stderr.is_empty() { err.to_string().into_bytes() } else { stderr };
            return CallOutcome::Crashed(format_crash(job.name(), status, &detail));
        }

        match self.responses.recv_timeout(timeout) {
            Ok(Ok((true, bytes))) => {
                self.jobs_run += 1;
                self.busy_elapsed += started.elapsed();
                self.last_used = Instant::now();
                match String::from_utf8(bytes) {
                    Ok(json) => CallOutcome::Ok(json),
                    Err(_) => CallOutcome::JobErr(format!("the {} parser returned invalid text", job.name())),
                }
            }
            Ok(Ok((false, bytes))) => {
                self.jobs_run += 1;
                self.busy_elapsed += started.elapsed();
                self.last_used = Instant::now();
                CallOutcome::JobErr(String::from_utf8_lossy(&bytes).trim().to_string())
            }
            Ok(Err(err)) if err.kind() == ErrorKind::InvalidData => {
                self.terminate();
                CallOutcome::Crashed(err.to_string())
            }
            Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => {
                let status = self.reap_and_stderr();
                let stderr = self.stderr_buf.lock().unwrap_or_else(|e| e.into_inner()).clone();
                CallOutcome::Crashed(format_crash(job.name(), status, &stderr))
            }
            Err(RecvTimeoutError::Timeout) => {
                self.stdin.take();
                let _ = self.child.kill();
                let _ = self.child.wait();
                self.reaped = true;
                if let Some(handle) = self.stderr_thread.take() {
                    let _ = handle.join();
                }
                CallOutcome::TimedOut(format!(
                    "the {} parser did not finish within {} seconds; the document was not loaded",
                    job.name(),
                    timeout.as_secs()
                ))
            }
        }
    }
}

impl Drop for DaemonWorker {
    fn drop(&mut self) {
        if !self.reaped {
            self.stdin.take();
            if matches!(self.child.try_wait(), Ok(None)) {
                let _ = self.child.kill();
                let _ = self.child.wait();
            }
            self.reaped = true;
        }
    }
}

pub(super) struct WorkerPool {
    config: PoolConfig,
    spawn: SpawnFn,
    idle: Mutex<Vec<DaemonWorker>>,
}

impl WorkerPool {
    pub(super) fn new(config: PoolConfig, spawn: SpawnFn) -> Self {
        Self { config, spawn, idle: Mutex::new(Vec::new()) }
    }

    fn checkout(&self) -> Result<DaemonWorker, RunError> {
        loop {
            let popped = {
                let mut guard = self.idle.lock().unwrap_or_else(|e| e.into_inner());
                guard.pop()
            };
            let Some(mut worker) = popped else {
                return DaemonWorker::spawn_with(&self.spawn, self.config.handshake_timeout);
            };
            if worker.is_expired(&self.config) {
                worker.terminate();
                continue;
            }
            return Ok(worker);
        }
    }

    fn checkin(&self, mut worker: DaemonWorker) {
        if worker.reaped || worker.should_recycle(&self.config) || !matches!(worker.child.try_wait(), Ok(None)) {
            worker.terminate();
            return;
        }
        let mut guard = self.idle.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() < self.config.max_workers {
            guard.push(worker);
        } else {
            drop(guard);
            worker.terminate();
        }
    }

    pub(super) fn run(&self, job: &Job) -> Result<String, RunError> {
        let mut worker = self.checkout()?;
        let outcome = worker.execute_job(job, self.config.job_timeout);
        let (worker, outcome) = match outcome {
            CallOutcome::StalePipe => {
                worker.terminate();
                let mut fresh = DaemonWorker::spawn_with(&self.spawn, self.config.handshake_timeout)?;
                let retry = fresh.execute_job(job, self.config.job_timeout);
                (fresh, retry)
            }
            other => (worker, other),
        };
        match outcome {
            CallOutcome::Ok(json) => {
                self.checkin(worker);
                Ok(json)
            }
            CallOutcome::JobErr(msg) => {
                self.checkin(worker);
                Err(RunError::Job(msg))
            }
            CallOutcome::Crashed(msg) | CallOutcome::TimedOut(msg) => Err(RunError::Job(msg)),
            CallOutcome::StalePipe => Err(RunError::Job(format!("the {} parser failed", job.name()))),
        }
    }

    pub(super) fn shutdown(&self) {
        let workers = {
            let mut guard = self.idle.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *guard)
        };
        for mut worker in workers {
            worker.terminate();
        }
    }
}

fn drain_stderr(mut stderr: impl Read, buf: Arc<Mutex<Vec<u8>>>) {
    let mut chunk = [0u8; 4096];
    loop {
        match stderr.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let mut guard = buf.lock().unwrap_or_else(|e| e.into_inner());
                let remaining = MAX_STDERR_BYTES.saturating_sub(guard.len());
                if remaining > 0 {
                    guard.extend_from_slice(&chunk[..n.min(remaining)]);
                }
            }
        }
    }
}

fn format_crash(job_name: &str, status: Option<ExitStatus>, stderr: &[u8]) -> String {
    let detail = String::from_utf8_lossy(stderr);
    let detail = detail.trim();
    let crashed = status.is_none_or(|s| s.code().is_none_or(|code| (code as u32) > 0x8000_0000));
    if crashed {
        format!(
            "the {job_name} parser process crashed; the document may be malformed{}",
            if detail.is_empty() { String::new() } else { format!(" ({detail})") }
        )
    } else if detail.is_empty() {
        format!("the {job_name} parser failed")
    } else {
        detail.to_string()
    }
}

fn spawn_daemon_child() -> io::Result<Child> {
    let exe = std::env::current_exe()?;
    let mut command = Command::new(&exe);
    command.arg("--worker-daemon").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.env_clear();
    for (name, value) in std::env::vars_os() {
        if env_allowed(&name.to_string_lossy()) {
            command.env(name, value);
        }
    }
    #[cfg(unix)]
    limit_resources_with_cpu(&mut command, DAEMON_CPU_SECONDS);
    platform::spawn(&mut command)
}

static GLOBAL_POOL: OnceLock<WorkerPool> = OnceLock::new();

fn global_pool() -> &'static WorkerPool {
    GLOBAL_POOL.get_or_init(|| WorkerPool::new(PoolConfig::default(), Box::new(spawn_daemon_child)))
}

pub(super) fn run_global(job: &Job) -> Result<String, RunError> {
    global_pool().run(job)
}

pub(super) fn shutdown_global() {
    if let Some(pool) = GLOBAL_POOL.get() {
        pool.shutdown();
    }
}
