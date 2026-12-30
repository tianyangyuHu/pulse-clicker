use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::ptr;
#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(windows)]
use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
};

#[cfg(windows)]
const TIMER_ALL_ACCESS: u32 = 0x001F_0003;

/// High-resolution wait timer using Win10 1803+ `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`,
/// falling back to `timeBeginPeriod(1)` + `thread::sleep` on older systems.
pub struct PrecisionTimer {
    #[cfg(windows)]
    timer_handle: HANDLE,
    #[cfg(windows)]
    mm_period_active: bool,
}

impl PrecisionTimer {
    pub fn acquire() -> Self {
        #[cfg(windows)]
        {
            // SAFETY: Standard Win32 waitable timer creation; null handle triggers fallback.
            let timer_handle = unsafe {
                CreateWaitableTimerExW(
                    ptr::null(),
                    ptr::null(),
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS,
                )
            };
            let mm_period_active = if timer_handle.is_null() {
                // SAFETY: Paired with timeEndPeriod(1) in Drop.
                unsafe { timeBeginPeriod(1) == 0 }
            } else {
                false
            };
            Self {
                timer_handle,
                mm_period_active,
            }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }

    /// Wait accurately until `deadline`, waking within <=15ms if `stop` is triggered.
    pub fn wait_until(&self, deadline: Instant, stop: &AtomicBool) {
        let spin_threshold = Duration::from_micros(500);
        let max_sleep_slice = Duration::from_millis(15);

        while !stop.load(Ordering::Relaxed) {
            let Some(remain) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            if remain > spin_threshold {
                let target = (remain - spin_threshold).min(max_sleep_slice);
                self.sleep_high_res(target);
            } else {
                std::hint::spin_loop();
            }
        }
    }

    pub fn wait_duration(&self, duration: Duration, stop: &AtomicBool) {
        if duration.is_zero() || stop.load(Ordering::Relaxed) {
            return;
        }
        self.wait_until(Instant::now() + duration, stop);
    }

    fn sleep_high_res(&self, duration: Duration) {
        #[cfg(windows)]
        if !self.timer_handle.is_null() {
            // Negative relative time in 100-nanosecond units.
            let ticks_100ns = (duration.as_nanos() / 100).max(1) as i64;
            let due_time = -ticks_100ns;
            // SAFETY: Valid high-res waitable timer handle owned by `self`.
            unsafe {
                if SetWaitableTimer(self.timer_handle, &due_time, 0, None, ptr::null(), 0) != 0 {
                    WaitForSingleObject(self.timer_handle, 50);
                    return;
                }
            }
        }
        std::thread::sleep(duration);
    }
}

impl Drop for PrecisionTimer {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            if !self.timer_handle.is_null() {
                // SAFETY: Valid handle created by CreateWaitableTimerExW.
                unsafe {
                    CloseHandle(self.timer_handle);
                }
                self.timer_handle = ptr::null_mut();
            }
            if self.mm_period_active {
                // SAFETY: Paired with successful timeBeginPeriod(1) in `acquire`.
                unsafe {
                    timeEndPeriod(1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precision_timer_exits_immediately_when_stopped() {
        let timer = PrecisionTimer::acquire();
        let stop = AtomicBool::new(true);
        let t0 = Instant::now();
        timer.wait_duration(Duration::from_secs(5), &stop);
        assert!(t0.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn precision_timer_waits_short_duration() {
        let timer = PrecisionTimer::acquire();
        let stop = AtomicBool::new(false);
        let t0 = Instant::now();
        timer.wait_duration(Duration::from_millis(5), &stop);
        assert!(t0.elapsed() >= Duration::from_millis(4));
    }
}
