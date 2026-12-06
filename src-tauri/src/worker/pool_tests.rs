//! Tests for the persistent worker daemon loop, binary framing, and pool lifecycle.

use super::*;
#[cfg(not(target_os = "android"))]
use std::io::Cursor;
#[cfg(not(target_os = "android"))]
use std::path::Path;

#[test]
fn daemon_invocation_only_accepts_sole_flag() {
    let app = "OmniOffice".to_string();
    assert!(daemon_invocation(&[app.clone(), "--worker-daemon".into()]));
    assert!(!daemon_invocation(&[app.clone(), "--worker-daemon".into(), "extra".into()]));
    assert!(!daemon_invocation(&[app.clone(), "a.pdf".into(), "--worker-daemon".into()]));
    assert!(!daemon_invocation(&[app]));
}

#[test]
fn new_pdf_jobs_round_trip_and_pool_policy() {
    let sensitive = Job::PdfDetectSensitive { path: PathBuf::from("secret.pdf"), page: 4 };
    assert_eq!(sensitive.name(), "pdf-detect-sensitive");
    assert!(sensitive.use_pool());
    assert_eq!(sensitive.args(), vec!["pdf-detect-sensitive", "secret.pdf", "4"]);
    assert_eq!(Job::parse(&sensitive.args()).unwrap(), sensitive);
    assert!(Job::parse(&["pdf-detect-sensitive".into(), "secret.pdf".into()]).is_err());

    let recover = Job::PdfRecoverLayout { path: PathBuf::from("report.pdf") };
    assert_eq!(recover.name(), "pdf-recover-layout");
    assert!(recover.use_pool());
    assert_eq!(recover.args(), vec!["pdf-recover-layout", "report.pdf"]);
    assert_eq!(Job::parse(&recover.args()).unwrap(), recover);
    assert!(Job::parse(&["pdf-recover-layout".into()]).is_err());

    let repair = Job::Repair { input: PathBuf::from("in.pdf"), output: PathBuf::from("out.pdf") };
    assert!(!repair.use_pool(), "mutating repair jobs stay one-shot");
}

#[cfg(not(target_os = "android"))]
#[test]
fn daemon_framing_round_trips_and_rejects_oversized_payloads() {
    let mut wire = Vec::new();
    let args = vec!["pdf-info".to_string(), "doc.pdf".to_string()];
    daemon::write_request(&mut wire, &args).unwrap();
    let mut reader = Cursor::new(wire);
    assert_eq!(daemon::read_request(&mut reader).unwrap(), Some(args));
    assert_eq!(daemon::read_request(&mut reader).unwrap(), None, "clean EOF returns None");

    let mut resp_wire = Vec::new();
    daemon::write_response(&mut resp_wire, true, b"{\"ok\":true}").unwrap();
    daemon::write_response(&mut resp_wire, false, b"invalid input: bad").unwrap();
    let mut resp_reader = Cursor::new(resp_wire.clone());
    assert_eq!(daemon::read_response(&mut resp_reader, 1024).unwrap(), (true, b"{\"ok\":true}".to_vec()));
    assert_eq!(daemon::read_response(&mut resp_reader, 1024).unwrap(), (false, b"invalid input: bad".to_vec()));

    let err = daemon::read_response(&mut Cursor::new(resp_wire), 4).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
}

#[cfg(not(target_os = "android"))]
#[test]
fn daemon_loop_handles_multiple_jobs_errors_and_stops_on_panic() {
    let mut input = Vec::new();
    daemon::write_request(&mut input, &["pdf-info".into(), "ok.pdf".into()]).unwrap();
    daemon::write_request(&mut input, &["pdf-info".into(), "fail.pdf".into()]).unwrap();
    daemon::write_request(&mut input, &["unknown-op".into()]).unwrap();
    daemon::write_request(&mut input, &["pdf-info".into(), "panic.pdf".into()]).unwrap();
    daemon::write_request(&mut input, &["pdf-info".into(), "never-reached.pdf".into()]).unwrap();

    let mut output = Vec::new();
    let code = daemon::run_daemon_with_io(&mut Cursor::new(input), &mut output, |job| match job {
        Job::PdfInfo { path } if path == Path::new("ok.pdf") => Ok("{\"pages\":1}".into()),
        Job::PdfInfo { path } if path == Path::new("fail.pdf") => Err("invalid PDF: bad".into()),
        Job::PdfInfo { path } if path == Path::new("panic.pdf") => panic!("simulated panic"),
        Job::PdfInfo { path } if path == Path::new("never-reached.pdf") => panic!("must not execute after panic"),
        _ => Ok("{}".into()),
    });
    assert_eq!(code, 1, "panic must exit daemon immediately");

    let mut out_reader = Cursor::new(output);
    let mut magic = [0u8; 4];
    std::io::Read::read_exact(&mut out_reader, &mut magic).unwrap();
    assert_eq!(&magic, daemon::HANDSHAKE_MAGIC);
    assert_eq!(daemon::read_response(&mut out_reader, 4096).unwrap(), (true, b"{\"pages\":1}".to_vec()));
    assert_eq!(daemon::read_response(&mut out_reader, 4096).unwrap(), (false, b"invalid PDF: bad".to_vec()));
    let (ok_bad_op, bad_op_msg) = daemon::read_response(&mut out_reader, 4096).unwrap();
    assert!(!ok_bad_op);
    assert!(String::from_utf8_lossy(&bad_op_msg).contains("unknown worker operation"));
    let (ok_panic, panic_msg) = daemon::read_response(&mut out_reader, 4096).unwrap();
    assert!(!ok_panic);
    assert!(String::from_utf8_lossy(&panic_msg).contains("panicked"));
    assert!(daemon::read_response(&mut out_reader, 4096).is_err(), "no 5th response after panic");

    // Empty input exits cleanly with code 0.
    let mut empty_out = Vec::new();
    assert_eq!(daemon::run_daemon_with_io(&mut Cursor::new(Vec::new()), &mut empty_out, |_| Ok("{}".into())), 0);
    assert_eq!(&empty_out, daemon::HANDSHAKE_MAGIC);
}

#[cfg(all(unix, not(target_os = "android")))]
mod unix_pool_tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    fn python_spawner(script: &'static str) -> pool::SpawnFn {
        Box::new(move || {
            let mut cmd = Command::new("python3");
            cmd.arg("-u").arg("-c").arg(script).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
            cmd.spawn()
        })
    }

    fn test_config() -> pool::PoolConfig {
        pool::PoolConfig {
            max_workers: 2,
            max_jobs_per_worker: 2,
            max_busy: Duration::from_secs(30),
            idle_ttl: Duration::from_secs(30),
            job_timeout: Duration::from_secs(2),
            handshake_timeout: Duration::from_secs(2),
        }
    }

    #[test]
    fn pool_reuses_warm_worker_and_recycles_after_max_jobs() {
        let script = r#"
import json, os, struct, sys
sys.stdout.buffer.write(b"OOW1")
sys.stdout.buffer.flush()
while True:
    hdr = sys.stdin.buffer.read(4)
    if len(hdr) < 4:
        break
    (n,) = struct.unpack("<I", hdr)
    payload = sys.stdin.buffer.read(n)
    args = json.loads(payload)
    out = json.dumps({"pid": os.getpid(), "args": args}).encode()
    sys.stdout.buffer.write(b"\x00" + struct.pack("<I", len(out)) + out)
    sys.stdout.buffer.flush()
"#;
        let pool = pool::WorkerPool::new(test_config(), python_spawner(script));
        let job = Job::PdfInfo { path: PathBuf::from("a.pdf") };
        let r1: serde_json::Value = serde_json::from_str(&pool.run(&job).unwrap()).unwrap();
        let r2: serde_json::Value = serde_json::from_str(&pool.run(&job).unwrap()).unwrap();
        let r3: serde_json::Value = serde_json::from_str(&pool.run(&job).unwrap()).unwrap();

        assert_eq!(r1["pid"], r2["pid"], "consecutive jobs must reuse warm daemon PID");
        assert_ne!(r1["pid"], r3["pid"], "worker must recycle after max_jobs_per_worker=2");
        pool.shutdown();
    }

    #[test]
    fn pool_reports_crash_as_job_error_never_spawn_fallback() {
        let script = r#"
import os, struct, sys
sys.stdout.buffer.write(b"OOW1")
sys.stdout.buffer.flush()
hdr = sys.stdin.buffer.read(4)
n = struct.unpack("<I", hdr)[0]
sys.stdin.buffer.read(n)
sys.stderr.write("simulated crash\n")
sys.stderr.flush()
os._exit(139)
"#;
        let pool = pool::WorkerPool::new(test_config(), python_spawner(script));
        let err = pool.run(&Job::PdfInfo { path: PathBuf::from("bad.pdf") }).unwrap_err();
        match err {
            RunError::Job(msg) => assert!(msg.contains("simulated crash") || msg.contains("crashed"), "{msg}"),
            RunError::Spawn(msg) => panic!("crashed daemon must not fall back to in-process: {msg}"),
        }
        pool.shutdown();
    }

    #[test]
    fn pool_kills_hung_worker_on_timeout() {
        let script = r#"
import struct, sys, time
sys.stdout.buffer.write(b"OOW1")
sys.stdout.buffer.flush()
hdr = sys.stdin.buffer.read(4)
n = struct.unpack("<I", hdr)[0]
sys.stdin.buffer.read(n)
time.sleep(5)
"#;
        let mut cfg = test_config();
        cfg.job_timeout = Duration::from_millis(150);
        let pool = pool::WorkerPool::new(cfg, python_spawner(script));
        let err = pool.run(&Job::PdfInfo { path: PathBuf::from("hung.pdf") }).unwrap_err();
        match err {
            RunError::Job(msg) => assert!(msg.contains("did not finish"), "{msg}"),
            RunError::Spawn(msg) => panic!("timeout must return Job error, not Spawn: {msg}"),
        }
        pool.shutdown();
    }

    #[test]
    fn pool_rejects_missing_handshake_as_spawn_error() {
        let script = "import sys; sys.stdout.buffer.write(b'NOPE'); sys.stdout.buffer.flush()";
        let pool = pool::WorkerPool::new(test_config(), python_spawner(script));
        let err = pool.run(&Job::PdfInfo { path: PathBuf::from("x.pdf") }).unwrap_err();
        assert!(matches!(err, RunError::Spawn(_)), "missing handshake must allow in-process fallback");
        pool.shutdown();
    }
}
