//! Persistent worker daemon loop and length-prefixed binary framing.
//!
//! Runs when the executable is invoked with `--worker-daemon` as its sole
//! argument. All isolation guarantees from `containment.rs` remain active
//! before the first instruction; this process executes jobs sequentially over
//! stdin/stdout so `pdfium` and open document handles stay warm across calls.

use super::Job;
use std::io::{self, BufReader, BufWriter, Read, Write};

pub(super) const HANDSHAKE_MAGIC: &[u8; 4] = b"OOW1";
pub(super) const MAX_REQUEST_BYTES: usize = 1024 * 1024;
const STATUS_OK: u8 = 0;
const STATUS_ERR: u8 = 1;

pub(super) fn write_request(writer: &mut impl Write, args: &[String]) -> io::Result<()> {
    let payload = serde_json::to_vec(args).map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
    if payload.is_empty() || payload.len() > MAX_REQUEST_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "worker request exceeds size limit"));
    }
    let len = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "worker request exceeds 4 GiB"))?;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(&payload)?;
    writer.flush()
}

pub(super) fn read_request(reader: &mut impl Read) -> io::Result<Option<Vec<String>>> {
    let mut first = [0u8; 1];
    loop {
        match reader.read(&mut first) {
            Ok(0) => return Ok(None),
            Ok(_) => break,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    let mut rest = [0u8; 3];
    reader.read_exact(&mut rest)?;
    let len = u32::from_le_bytes([first[0], rest[0], rest[1], rest[2]]) as usize;
    if len == 0 || len > MAX_REQUEST_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid worker request size"));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    serde_json::from_slice(&buf).map(Some).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

pub(super) fn write_response(writer: &mut impl Write, ok: bool, payload: &[u8]) -> io::Result<()> {
    let status = if ok { STATUS_OK } else { STATUS_ERR };
    let len = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "worker response exceeds 4 GiB"))?;
    writer.write_all(&[status])?;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()
}

pub(super) fn read_response(reader: &mut impl Read, max_bytes: usize) -> io::Result<(bool, Vec<u8>)> {
    let mut header = [0u8; 5];
    reader.read_exact(&mut header)?;
    let ok = match header[0] {
        STATUS_OK => true,
        STATUS_ERR => false,
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid worker response status")),
    };
    let len = u32::from_le_bytes([header[1], header[2], header[3], header[4]]) as usize;
    if len > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the parser returned more data than the safety limit allows",
        ));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    Ok((ok, buf))
}

pub(super) fn run_daemon_with_io<F>(reader: &mut impl Read, writer: &mut impl Write, executor: F) -> i32
where
    F: Fn(&Job) -> Result<String, String>,
{
    if writer.write_all(HANDSHAKE_MAGIC).is_err() || writer.flush().is_err() {
        return 1;
    }
    loop {
        let args = match read_request(reader) {
            Ok(Some(args)) => args,
            Ok(None) => return 0,
            Err(_) => return 2,
        };
        let job = match Job::parse(&args) {
            Ok(job) => job,
            Err(err) => {
                if write_response(writer, false, err.as_bytes()).is_err() {
                    return 1;
                }
                continue;
            }
        };
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| executor(&job))) {
            Ok(Ok(json)) => {
                if write_response(writer, true, json.as_bytes()).is_err() {
                    return 1;
                }
            }
            Ok(Err(err)) => {
                if write_response(writer, false, err.as_bytes()).is_err() {
                    return 1;
                }
            }
            Err(_) => {
                // Never reuse a daemon after a panic; reply best-effort and exit.
                let _ = write_response(writer, false, b"the parser panicked; the document may be malformed");
                return 1;
            }
        }
    }
}

pub(super) fn run_daemon_loop() -> i32 {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    run_daemon_with_io(&mut reader, &mut writer, super::execute)
}
