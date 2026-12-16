//! Time- and size-bounded child capture for shipped-binary tests.
//! Cleanup kills and reaps the direct child; it does not promise descendant cleanup.

use std::io::{self, Read, Write};
use std::process::{Child, Output};
use std::sync::mpsc;
use std::time::{Duration, Instant};

// Allow two maximum-size default diagnostics responses and their NDJSON delimiters.
const MAX_CAPTURE_BYTES: usize = 16 * 1024 * 1024 + 2;

struct ReapedChild(Child);

impl Drop for ReapedChild {
    fn drop(&mut self) {
        // Also clean up if polling or a pipe operation fails before completion.
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

pub(crate) fn read_bounded_output(mut pipe: impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let limit = u64::try_from(limit).map_err(io::Error::other)?;
    let mut bytes = Vec::new();
    pipe.by_ref().take(limit).read_to_end(&mut bytes)?;
    match pipe.read_exact(&mut [0]) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(bytes),
        Err(error) => Err(error),
        Ok(()) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "binary child exceeded its per-stream output capture limit",
        )),
    }
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<io::Result<Vec<u8>>> {
    let (sender, receiver) = mpsc::channel();
    if let Some(pipe) = pipe {
        drop(std::thread::spawn(move || {
            drop(sender.send(read_bounded_output(pipe, MAX_CAPTURE_BYTES)));
        }));
    } else {
        drop(sender.send(Ok(Vec::new())));
    }
    receiver
}

fn pipe_error(error: mpsc::RecvTimeoutError) -> io::Error {
    let kind = match error {
        mpsc::RecvTimeoutError::Timeout => io::ErrorKind::TimedOut,
        mpsc::RecvTimeoutError::Disconnected => io::ErrorKind::BrokenPipe,
    };
    io::Error::new(kind, error)
}

pub(crate) fn wait_bounded(
    child: Child,
    input: Option<Vec<u8>>,
    timeout: Duration,
) -> io::Result<Output> {
    let mut child = ReapedChild(child);
    let started = Instant::now();
    let stdout = drain(child.0.stdout.take());
    let stderr = drain(child.0.stderr.take());
    let stdin = child.0.stdin.take();
    let written = if let Some(bytes) = input {
        let mut pipe = stdin
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "stdin is not piped"))?;
        let (sender, receiver) = mpsc::channel();
        drop(std::thread::spawn(move || {
            let result = pipe.write_all(&bytes);
            drop(pipe);
            drop(sender.send(result));
        }));
        Some(receiver)
    } else {
        // Deliver EOF without a writer thread when the caller sends no bytes.
        drop(stdin);
        None
    };

    let remaining = || timeout.saturating_sub(started.elapsed());
    let timed_out = || {
        io::Error::new(
            io::ErrorKind::TimedOut,
            "binary child exceeded its watchdog",
        )
    };
    let status = loop {
        if let Some(status) = child.0.try_wait()? {
            break status;
        }
        if remaining().is_zero() {
            return Err(timed_out());
        }
        std::thread::sleep(Duration::from_millis(5).min(remaining()));
    };
    // Pipe EOF is bounded too: an inherited writer cannot extend the watchdog.
    let stdout = stdout.recv_timeout(remaining()).map_err(pipe_error)??;
    let stderr = stderr.recv_timeout(remaining()).map_err(pipe_error)??;
    if let Some(written) = written {
        written.recv_timeout(remaining()).map_err(pipe_error)??;
    }
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}
