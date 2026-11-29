use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::{Errno, ioctl_fionbio},
};
use std::{
    fs::File,
    io::{self, Write},
    os::{fd::BorrowedFd, unix::fs::FileTypeExt},
    time::{Duration, Instant},
};
pub(crate) struct HostOutput(File);
impl HostOutput {
    pub(crate) fn open(fd: BorrowedFd<'_>) -> io::Result<Self> {
        let file = File::from(fd.try_clone_to_owned()?);
        let kind = file.metadata()?.file_type();
        if !kind.is_fifo() && !kind.is_socket() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        ioctl_fionbio(&file, true)?;
        Ok(Self(file))
    }
    fn frame(&mut self, bytes: &[u8]) -> io::Result<()> {
        let deadline = Instant::now() + Duration::from_millis(50);
        let mut written = 0;
        while written < bytes.len() {
            if Instant::now() >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            match self.0.write(&bytes[written..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => {
                    written += n;
                    continue;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let timeout = Timespec {
                tv_sec: 0,
                tv_nsec: left.as_millis().max(1) as i64 * 1_000_000,
            };
            let mut fds = [PollFd::new(&self.0, PollFlags::OUT)];
            match poll(&mut fds, Some(&timeout)) {
                Ok(_) | Err(Errno::INTR) => continue,
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}
impl Write for HostOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.frame(bytes).is_err() {
            std::process::exit(74);
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use rustix::io::{FdFlags, fcntl_getfd};
    use std::{
        io::Read,
        os::{fd::AsFd, unix::net::UnixStream},
    };
    #[test]
    fn open_rejects_regular_files() {
        let file = File::open(std::env::current_exe().unwrap()).unwrap();
        assert!(matches!(
            HostOutput::open(file.as_fd()),
            Err(error) if error.kind() == io::ErrorKind::InvalidInput
        ));
    }
    #[test]
    fn pipe_output_duplicate_is_close_on_exec() {
        let (_reader, writer) = io::pipe().unwrap();
        let output = HostOutput::open(writer.as_fd()).unwrap();
        assert!(fcntl_getfd(&output.0).unwrap().contains(FdFlags::CLOEXEC));
    }
    #[test]
    fn full_frame_survives_partial_writes_when_reader_drains() {
        let (a, mut b) = UnixStream::pair().unwrap();
        let mut out = HostOutput::open(a.as_fd()).unwrap();
        rustix::net::sockopt::set_socket_send_buffer_size(&a, 4096).unwrap();
        let payload = vec![37; 65540];
        let expected = payload.clone();
        let reader = std::thread::spawn(move || {
            let mut all = vec![0; expected.len()];
            b.read_exact(&mut all).unwrap();
            assert_eq!(all, expected);
        });
        out.frame(&payload).unwrap();
        reader.join().unwrap();
    }
    #[test]
    fn nonreading_host_terminates_process_instead_of_following_partial_frame() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "output::tests::stalled_output_child",
                "--ignored",
                "--nocapture",
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert_eq!(status.code(), Some(74));
                break;
            }
            if Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("output failure did not terminate");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    #[ignore = "child-only fail-closed probe, run by nonreading_host test"]
    fn stalled_output_child() {
        let mut output = HostOutput::open(io::stdout().as_fd()).unwrap();
        output.write_all(&vec![1; 1024 * 1024]).unwrap();
        panic!("terminal write unexpectedly returned");
    }
}
