use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[cfg(windows)]
use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};

/// RAII guard raising Windows system timer resolution to 1 ms while active.
pub struct HighResTimerGuard {
    #[cfg(windows)]
    active: bool,
}

impl HighResTimerGuard {
    pub fn acquire() -> Self {
        #[cfg(windows)]
        {
            // SAFETY: timeBeginPeriod(1) is a standard WinMM call; matched by timeEndPeriod(1) in Drop.
            let ok = unsafe { timeBeginPeriod(1) == 0 };
            Self { active: ok }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }
}

impl Drop for HighResTimerGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.active {
            // SAFETY: Paired with successful timeBeginPeriod(1) in `acquire`.
            unsafe {
                timeEndPeriod(1);
            }
        }
    }
}

/// Hybrid sleep + spin wait:
/// - Sleeps in <=15ms chunks for long waits so stopping responds quickly (<15ms) with low CPU.
/// - Spins for the final <=2ms for accurate high-CPS timing up to 2000/s.
pub fn precise_wait(duration: Duration, stop: &AtomicBool) {
    if duration.is_zero() || stop.load(Ordering::Relaxed) {
        return;
    }
    let deadline = Instant::now() + duration;
    let spin_threshold = Duration::from_millis(2);
    let max_sleep_slice = Duration::from_millis(15);

    while !stop.load(Ordering::Relaxed) {
        let Some(remain) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        if remain > spin_threshold {
            let sleep_for = (remain - Duration::from_millis(1)).min(max_sleep_slice);
            std::thread::sleep(sleep_for);
        } else {
            std::hint::spin_loop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precise_wait_exits_immediately_when_stopped() {
        let stop = AtomicBool::new(true);
        let t0 = Instant::now();
        precise_wait(Duration::from_secs(5), &stop);
        assert!(t0.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn precise_wait_handles_short_duration() {
        let stop = AtomicBool::new(false);
        let t0 = Instant::now();
        precise_wait(Duration::from_millis(5), &stop);
        assert!(t0.elapsed() >= Duration::from_millis(4));
    }
}
