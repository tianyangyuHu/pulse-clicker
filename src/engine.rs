use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::config::{ClickMode, Profile, WorkMode};
use crate::win32::input::{send_key, send_mouse_button, send_scroll};
use crate::win32::timer::{precise_wait, HighResTimerGuard};

pub const KEY_PRESS_MAX: Duration = Duration::from_millis(5);
pub const KEY_PRESS_MIN: Duration = Duration::from_micros(200);

pub fn cycle_interval(rate_per_sec: f64) -> Duration {
    let clamped = if rate_per_sec.is_finite() {
        rate_per_sec.clamp(0.01, 2000.0)
    } else {
        50.0
    };
    Duration::from_secs_f64(1.0 / clamped)
}

/// Hold duration in single-click mode must not exceed 80% of the cycle interval
/// so high CPS settings are never throttled by a long hold duration.
pub fn effective_click_hold(hold_ms: u32, interval: Duration) -> Duration {
    let requested = Duration::from_millis(u64::from(hold_ms));
    let max_hold = interval.mul_f64(0.8);
    requested.min(max_hold)
}

/// Adaptive key press duration: up to 5 ms, scaled down at high KPS so release edges remain distinct.
pub fn effective_key_press(interval: Duration) -> Duration {
    let half = interval.mul_f64(0.5);
    half.max(KEY_PRESS_MIN).min(KEY_PRESS_MAX)
}

pub struct Engine {
    running: bool,
    stop: Arc<AtomicBool>,
    counter: Arc<AtomicU64>,
    worker: Option<JoinHandle<()>>,
    active_mode: WorkMode,
    active_click_mode: ClickMode,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            running: false,
            stop: Arc::new(AtomicBool::new(false)),
            counter: Arc::new(AtomicU64::new(0)),
            worker: None,
            active_mode: WorkMode::Click,
            active_click_mode: ClickMode::Single,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn active_mode(&self) -> WorkMode {
        self.active_mode
    }

    pub fn active_click_mode(&self) -> ClickMode {
        self.active_click_mode
    }

    pub fn count(&self) -> u64 {
        self.counter.load(Ordering::Relaxed)
    }

    pub fn reset_count(&self) {
        self.counter.store(0, Ordering::Relaxed);
    }

    pub fn start(&mut self, profile: &Profile) {
        if self.running {
            return;
        }
        self.stop.store(false, Ordering::SeqCst);
        self.running = true;
        self.active_mode = profile.mode;
        self.active_click_mode = profile.click.click_mode;

        let stop = Arc::clone(&self.stop);
        let counter = Arc::clone(&self.counter);
        let snapshot = profile.clone();

        let handle = thread::Builder::new()
            .name("pulse-worker".to_owned())
            .spawn(move || {
                let _timer_guard = HighResTimerGuard::acquire();
                match snapshot.mode {
                    WorkMode::Click => match snapshot.click.click_mode {
                        ClickMode::Single => run_click_loop(&snapshot, &stop, &counter),
                        ClickMode::Hold => run_hold_loop(&snapshot, &stop, &counter),
                    },
                    WorkMode::Scroll => run_scroll_loop(&snapshot, &stop, &counter),
                    WorkMode::Keyboard => run_keyboard_loop(&snapshot, &stop, &counter),
                }
            })
            .ok();

        if handle.is_none() {
            self.running = false;
        }
        self.worker = handle;
    }

    pub fn stop(&mut self) {
        if !self.running {
            return;
        }
        self.running = false;
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn sleep_remainder(t_start: Instant, interval: Duration, stop: &AtomicBool) {
    if let Some(rem) = interval.checked_sub(t_start.elapsed()) {
        precise_wait(rem, stop);
    }
}

fn run_click_loop(profile: &Profile, stop: &AtomicBool, counter: &AtomicU64) {
    let interval = cycle_interval(profile.click.cps);
    let hold = effective_click_hold(profile.click.hold_ms, interval);
    let button = profile.click.button;

    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        send_mouse_button(button, true);
        if !hold.is_zero() {
            if let Some(rem) = hold.checked_sub(t0.elapsed()) {
                precise_wait(rem, stop);
            }
        }
        send_mouse_button(button, false);
        counter.fetch_add(1, Ordering::Relaxed);
        sleep_remainder(t0, interval, stop);
    }
}

fn run_hold_loop(profile: &Profile, stop: &AtomicBool, counter: &AtomicU64) {
    let press = Duration::from_millis(u64::from(profile.click.press_ms.max(5)));
    let release = Duration::from_millis(u64::from(profile.click.release_ms.max(2)));
    let button = profile.click.button;

    while !stop.load(Ordering::Relaxed) {
        send_mouse_button(button, true);
        precise_wait(press, stop);
        send_mouse_button(button, false);
        counter.fetch_add(1, Ordering::Relaxed);
        precise_wait(release, stop);
    }
}

fn run_scroll_loop(profile: &Profile, stop: &AtomicBool, counter: &AtomicU64) {
    let interval = cycle_interval(profile.scroll.sps);
    let direction = profile.scroll.direction;
    let lines = profile.scroll.lines_per_tick;

    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        send_scroll(direction, lines);
        counter.fetch_add(1, Ordering::Relaxed);
        sleep_remainder(t0, interval, stop);
    }
}

fn run_keyboard_loop(profile: &Profile, stop: &AtomicBool, counter: &AtomicU64) {
    let interval = cycle_interval(profile.keyboard.kps);
    let press = effective_key_press(interval);
    let key = &profile.keyboard.key;
    let use_scancode = profile.keyboard.use_scancode;

    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        send_key(key, false, use_scancode);
        if let Some(rem) = press.checked_sub(t0.elapsed()) {
            precise_wait(rem, stop);
        }
        send_key(key, true, use_scancode);
        counter.fetch_add(1, Ordering::Relaxed);
        sleep_remainder(t0, interval, stop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_interval_bounds() {
        assert_eq!(cycle_interval(50.0), Duration::from_millis(20));
        assert_eq!(cycle_interval(1000.0), Duration::from_millis(1));
        assert_eq!(cycle_interval(2000.0), Duration::from_micros(500));
        assert_eq!(cycle_interval(9999.0), Duration::from_micros(500));
        assert_eq!(cycle_interval(f64::NAN), Duration::from_millis(20));
    }

    #[test]
    fn click_hold_is_capped_at_eighty_percent_of_interval() {
        let interval_50 = cycle_interval(50.0); // 20 ms
        assert_eq!(
            effective_click_hold(20, interval_50),
            Duration::from_millis(16)
        );
        assert_eq!(
            effective_click_hold(10, interval_50),
            Duration::from_millis(10)
        );
        assert_eq!(effective_click_hold(0, interval_50), Duration::ZERO);

        let interval_1k = cycle_interval(1000.0); // 1 ms
        assert_eq!(
            effective_click_hold(20, interval_1k),
            Duration::from_micros(800)
        );
    }

    #[test]
    fn key_press_scales_down_at_high_kps() {
        assert_eq!(effective_key_press(cycle_interval(50.0)), KEY_PRESS_MAX);
        assert_eq!(
            effective_key_press(cycle_interval(500.0)),
            Duration::from_millis(1)
        );
        assert_eq!(
            effective_key_press(cycle_interval(2000.0)),
            Duration::from_micros(250)
        );
    }
}
