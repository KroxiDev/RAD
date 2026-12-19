//! Native application launcher. Acceptance is not application readiness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherError {
    Clock,
    Io,
    Unavailable,
    Capacity,
    InvalidRequest,
    Protocol,
}
/// Linux CLOCK_MONOTONIC epoch shared with the Engine and helper.
pub fn monotonic_ms() -> Result<u64, LauncherError> {
    use rustix::time::{ClockId, DynamicClockId, clock_gettime_dynamic};
    let ts = clock_gettime_dynamic(DynamicClockId::Known(ClockId::Monotonic))
        .map_err(|_| LauncherError::Clock)?;
    let seconds = u64::try_from(ts.tv_sec).map_err(|_| LauncherError::Clock)?;
    let nanos = u64::try_from(ts.tv_nsec).map_err(|_| LauncherError::Clock)?;
    if nanos >= 1_000_000_000 {
        return Err(LauncherError::Clock);
    }
    seconds
        .checked_mul(1000)
        .and_then(|ms| ms.checked_add(nanos / 1_000_000))
        .ok_or(LauncherError::Clock)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchOutcome {
    Accepted,
    Failed,
    Expired,
    HelperLost,
}
fn resolve_before_deadline<T>(
    deadline: u64,
    clock: impl Fn() -> Result<u64, LauncherError>,
    resolve: impl FnOnce() -> Option<T>,
) -> Result<T, LaunchOutcome> {
    if clock().map_err(|_| LaunchOutcome::Failed)? >= deadline {
        return Err(LaunchOutcome::Expired);
    }
    let candidate = resolve().ok_or(LaunchOutcome::Failed)?;
    if clock().map_err(|_| LaunchOutcome::Failed)? >= deadline {
        return Err(LaunchOutcome::Expired);
    }
    Ok(candidate)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntry {
    pub id: rad_core::configuration::DesktopEntry,
    pub name: String,
}
mod adapter;
mod scope;
pub use adapter::Launcher;
#[doc(hidden)]
pub mod helper;
