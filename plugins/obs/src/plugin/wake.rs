use rad_plugin_sdk::FailureCode;
use rustix::event::{EventfdFlags, eventfd};
use std::{
    fs::File,
    io::{Read, Write},
    os::fd::AsRawFd,
};

pub(super) struct Wake(File);
impl Wake {
    pub fn new() -> Result<Self, FailureCode> {
        let fd = eventfd(0, EventfdFlags::NONBLOCK | EventfdFlags::CLOEXEC)
            .map_err(|_| FailureCode::Unavailable)?;
        Ok(Self(File::from(fd)))
    }
    pub fn notify_one(&self) {
        self.notify_all();
    }
    pub fn notify_all(&self) {
        // EAGAIN means a wake is already pending; no additional notification is needed.
        let _ = (&self.0).write_all(&1_u64.to_ne_bytes());
    }
    pub fn wait(&self, mut sockets: Vec<libc::pollfd>, timeout: i32) {
        sockets.push(libc::pollfd {
            fd: self.0.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        });
        // SAFETY: the contiguous initialized descriptor buffer lives throughout poll.
        // Socket retirement may race the snapshot; POLLNVAL simply causes a fresh turn.
        let ready = unsafe { libc::poll(sockets.as_mut_ptr(), sockets.len() as _, timeout) };
        if ready > 0 && sockets.last().unwrap().revents & libc::POLLIN != 0 {
            let _ = (&self.0).read(&mut [0u8; 8]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Wake;
    use std::time::{Duration, Instant};

    #[test]
    fn one_wait_consumes_all_pending_notifications() {
        let wake = Wake::new().unwrap();
        wake.notify_one();
        wake.notify_all();
        wake.notify_one();

        let notified = Instant::now();
        wake.wait(vec![], 5000);
        assert!(notified.elapsed() < Duration::from_secs(2));

        let drained = Instant::now();
        wake.wait(vec![], 50);
        assert!(drained.elapsed() >= Duration::from_millis(45));
    }
}
