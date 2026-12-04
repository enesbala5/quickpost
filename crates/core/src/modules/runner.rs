//! Bounded subprocess I/O and process-group lifetime management.
use super::Uncertain;
use anyhow::{Result, anyhow, bail};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const OUTPUT_LIMIT: usize = 1024 * 1024;
const STDERR_LIMIT: usize = 64 * 1024;

#[cfg(unix)]
pub(super) fn run(
    dir: &Path,
    command: &[String],
    input: &[u8],
    timeout: Duration,
    env_file: Option<&Path>,
) -> Result<Vec<u8>> {
    use std::{
        io::ErrorKind,
        net::Shutdown,
        os::{
            fd::OwnedFd,
            unix::{net::UnixStream, process::CommandExt},
        },
        process::{Child, Command, Stdio},
        time::Instant,
    };
    // Socket pairs give us nonblocking, bounded I/O without worker threads that
    // could hang forever when a grandchild inherits stdout or ignores stdin.
    fn pair() -> Result<(UnixStream, Stdio)> {
        let (host, child) = UnixStream::pair()?;
        host.set_nonblocking(true)?;
        Ok((host, Stdio::from(OwnedFd::from(child))))
    }
    struct Guard(Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe extern "C" {
                fn kill(pid: i32, signal: i32) -> i32;
            }
            // The child starts a dedicated process group. Also terminate ordinary
            // descendants on success/error so they cannot retain inherited fds.
            unsafe {
                kill(-(self.0.id() as i32), 9);
            }
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let (mut stdin, child_in) = pair()?;
    let (mut stdout, child_out) = pair()?;
    let (mut stderr, child_err) = pair()?;
    let executable = if Path::new(&command[0]).is_absolute() || !command[0].starts_with("./") {
        PathBuf::from(&command[0])
    } else {
        dir.join(&command[0])
    };
    let mut process = Command::new(executable);
    process.args(&command[1..]).current_dir(dir);
    if let Some(path) = env_file {
        process.envs(super::env_file::read(path)?);
    }
    let child = process
        .stdin(child_in).stdout(child_out).stderr(child_err).process_group(0)
        .spawn().map_err(|_| anyhow!("failed to start module process; check the executable is installed and runnable (Zernio requires Node.js 18+)"))?;
    // Command retains its copies of the child socket ends until dropped;
    // keeping them here would prevent EOF even after the adapter exits.
    drop(process);
    let mut child = Guard(child);
    let started = Instant::now();
    let mut sent = 0;
    let mut closed = false;
    let mut out = Vec::new();
    let mut err_count = 0;
    let (mut out_eof, mut err_eof) = (false, false);
    let mut status = None;
    let outcome = (|| {
        loop {
            if started.elapsed() >= timeout {
                bail!("module runtime limit exceeded");
            }
            if !closed {
                match stdin.write(&input[sent..]) {
                    Ok(n) => sent += n,
                    Err(e)
                        if e.kind() == ErrorKind::WouldBlock
                            || e.kind() == ErrorKind::Interrupted =>
                    {
                        ()
                    }
                    Err(_) => bail!("module closed its input before request completed"),
                }
                if sent == input.len() {
                    stdin.shutdown(Shutdown::Write)?;
                    closed = true;
                }
            }
            // One chunk per stream per tick prevents infinite writers starving the
            // deadline, stdin, or the other output stream.
            for (stream, eof, is_error) in [
                (&mut stdout, &mut out_eof, false),
                (&mut stderr, &mut err_eof, true),
            ] {
                if *eof {
                    continue;
                }
                let mut buffer = [0; 16384];
                match stream.read(&mut buffer) {
                    Ok(0) => *eof = true,
                    Ok(n) if is_error => {
                        err_count += n;
                        if err_count > STDERR_LIMIT {
                            bail!("module stderr exceeds size limit");
                        }
                    }
                    Ok(n) => {
                        if out.len() + n > OUTPUT_LIMIT {
                            bail!("module stdout exceeds size limit");
                        }
                        out.extend_from_slice(&buffer[..n]);
                    }
                    Err(e)
                        if e.kind() == ErrorKind::WouldBlock
                            || e.kind() == ErrorKind::Interrupted =>
                    {
                        ()
                    }
                    Err(_) => bail!("failed to read module output"),
                }
            }
            if status.is_none() {
                status = child.0.try_wait()?;
            }
            if let Some(status) = status {
                if !status.success() {
                    bail!("module process exited unsuccessfully");
                }
                if out_eof && err_eof {
                    if !closed {
                        bail!("module did not consume request");
                    }
                    return Ok(out);
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    })();
    outcome.map_err(|error| {
        if sent > 0 {
            anyhow::Error::new(Uncertain).context(error)
        } else {
            error
        }
    })
}

#[cfg(not(unix))]
pub(super) fn run(
    _: &Path,
    _: &[String],
    _: &[u8],
    _: Duration,
    _: Option<&Path>,
) -> Result<Vec<u8>> {
    bail!("module process runner requires Unix")
}
