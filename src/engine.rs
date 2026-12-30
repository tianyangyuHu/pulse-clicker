use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::config::{Profile, TriggerAction, WorkMode};
use crate::win32::input::{send_key, send_mouse_button, send_scroll};
use crate::win32::timer::{precise_wait, HighResTimerGuard};

pub const KEY_PRESS_MIN: Duration = Duration::from_micros(200);

pub fn cycle_interval(rate_per_sec: f64) -> Duration {
    let clamped = if rate_per_sec.is_finite() {
        rate_per_sec.clamp(0.01, 2000.0)
    } else {
        50.0
    };
    Duration::from_secs_f64(1.0 / clamped)
}

/// Hold duration in mouse repeat mode is capped at 80% of the cycle interval
/// so high CPS settings are never throttled by a long hold duration.
pub fn effective_click_hold(hold_ms: u32, interval: Duration) -> Duration {
    let requested = Duration::from_millis(u64::from(hold_ms));
    let max_hold = interval.mul_f64(0.8);
    requested.min(max_hold)
}

/// Hold duration in keyboard repeat mode:
/// - `hold_ms == 0` uses a minimal 200µs tap (<=50% of interval) so down/up edges stay distinct.
/// - `hold_ms > 0` respects the configured hold duration up to 80% of the cycle interval.
pub fn effective_key_hold(hold_ms: u32, interval: Duration) -> Duration {
    if hold_ms == 0 {
        return interval.mul_f64(0.5).min(KEY_PRESS_MIN);
    }
    let requested = Duration::from_millis(u64::from(hold_ms));
    let max_hold = interval.mul_f64(0.8);
    requested.min(max_hold).max(KEY_PRESS_MIN)
}

/// Equivalent cycles per second for a pulse with `press_ms` down and `release_ms` up.
pub fn pulse_rate_hz(press_ms: u32, release_ms: u32) -> f64 {
    let total_ms = u64::from(press_ms.max(1)) + u64::from(release_ms.max(1));
    1000.0 / (total_ms as f64)
}

pub struct Engine {
    running: bool,
    stop: Arc<AtomicBool>,
    counter: Arc<AtomicU64>,
    worker: Option<JoinHandle<()>>,
    started_at: Option<Instant>,
    active_mode: WorkMode,
    active_action: TriggerAction,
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
            started_at: None,
            active_mode: WorkMode::Click,
            active_action: TriggerAction::Repeat,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn active_mode(&self) -> WorkMode {
        self.active_mode
    }

    pub fn active_action(&self) -> TriggerAction {
        self.active_action
    }

    pub fn elapsed_secs(&self) -> f64 {
        self.started_at.map_or(0.0, |t| t.elapsed().as_secs_f64())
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
        self.started_at = Some(Instant::now());
        self.active_mode = profile.mode;
        self.active_action = match profile.mode {
            WorkMode::Click => profile.click.action,
            WorkMode::Keyboard => profile.keyboard.action,
            WorkMode::Scroll => TriggerAction::Repeat,
        };

        let stop = Arc::clone(&self.stop);
        let counter = Arc::clone(&self.counter);
        let snapshot = profile.clone();

        let handle = thread::Builder::new()
            .name("pulse-worker".to_owned())
            .spawn(move || {
                let _timer_guard = HighResTimerGuard::acquire();
                match snapshot.mode {
                    WorkMode::Click => match snapshot.click.action {
                        TriggerAction::Repeat => run_click_repeat(&snapshot, &stop, &counter),
                        TriggerAction::Pulse => run_click_pulse(&snapshot, &stop, &counter),
                        TriggerAction::Hold => run_click_hold(&snapshot, &stop),
                    },
                    WorkMode::Scroll => run_scroll_loop(&snapshot, &stop, &counter),
                    WorkMode::Keyboard => match snapshot.keyboard.action {
                        TriggerAction::Repeat => run_keyboard_repeat(&snapshot, &stop, &counter),
                        TriggerAction::Pulse => run_keyboard_pulse(&snapshot, &stop, &counter),
                        TriggerAction::Hold => run_keyboard_hold(&snapshot, &stop),
                    },
                }
            })
            .ok();

        if handle.is_none() {
            self.running = false;
            self.started_at = None;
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
        self.started_at = None;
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

fn wait_until_stopped(stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(15));
    }
}

fn run_click_repeat(profile: &Profile, stop: &AtomicBool, counter: &AtomicU64) {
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

fn run_click_pulse(profile: &Profile, stop: &AtomicBool, counter: &AtomicU64) {
    let press = Duration::from_millis(u64::from(profile.click.press_ms.max(5)));
    let release = Duration::from_millis(u64::from(profile.click.release_ms.max(5)));
    let button = profile.click.button;

    while !stop.load(Ordering::Relaxed) {
        send_mouse_button(button, true);
        precise_wait(press, stop);
        send_mouse_button(button, false);
        if stop.load(Ordering::Relaxed) {
            break;
        }
        counter.fetch_add(1, Ordering::Relaxed);
        precise_wait(release, stop);
    }
}

fn run_click_hold(profile: &Profile, stop: &AtomicBool) {
    let button = profile.click.button;
    send_mouse_button(button, true);
    wait_until_stopped(stop);
    send_mouse_button(button, false);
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

fn run_keyboard_repeat(profile: &Profile, stop: &AtomicBool, counter: &AtomicU64) {
    let interval = cycle_interval(profile.keyboard.kps);
    let hold = effective_key_hold(profile.keyboard.hold_ms, interval);
    let key = &profile.keyboard.key;
    let use_scancode = profile.keyboard.use_scancode;

    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        send_key(key, false, use_scancode);
        if let Some(rem) = hold.checked_sub(t0.elapsed()) {
            precise_wait(rem, stop);
        }
        send_key(key, true, use_scancode);
        counter.fetch_add(1, Ordering::Relaxed);
        sleep_remainder(t0, interval, stop);
    }
}

fn run_keyboard_pulse(profile: &Profile, stop: &AtomicBool, counter: &AtomicU64) {
    let press = Duration::from_millis(u64::from(profile.keyboard.press_ms.max(5)));
    let release = Duration::from_millis(u64::from(profile.keyboard.release_ms.max(5)));
    let key = &profile.keyboard.key;
    let use_scancode = profile.keyboard.use_scancode;

    while !stop.load(Ordering::Relaxed) {
        send_key(key, false, use_scancode);
        precise_wait(press, stop);
        send_key(key, true, use_scancode);
        if stop.load(Ordering::Relaxed) {
            break;
        }
        counter.fetch_add(1, Ordering::Relaxed);
        precise_wait(release, stop);
    }
}

fn run_keyboard_hold(profile: &Profile, stop: &AtomicBool) {
    let key = &profile.keyboard.key;
    let use_scancode = profile.keyboard.use_scancode;
    send_key(key, false, use_scancode);
    wait_until_stopped(stop);
    send_key(key, true, use_scancode);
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
    fn key_hold_respects_user_duration_and_caps_at_high_kps() {
        // 8 KPS = 125ms cycle, 60ms hold fits cleanly (< 80% = 100ms) -> ideal for MC 20 TPS.
        assert_eq!(
            effective_key_hold(60, cycle_interval(8.0)),
            Duration::from_millis(60)
        );
        // 50 KPS = 20ms cycle, 5ms hold fits cleanly.
        assert_eq!(
            effective_key_hold(5, cycle_interval(50.0)),
            Duration::from_millis(5)
        );
        // 500 KPS = 2ms cycle, 5ms hold is capped to 80% = 1.6ms.
        assert_eq!(
            effective_key_hold(5, cycle_interval(500.0)),
            Duration::from_micros(1600)
        );
        // Zero hold falls back to minimal 200µs pulse.
        assert_eq!(effective_key_hold(0, cycle_interval(50.0)), KEY_PRESS_MIN);
    }

    #[test]
    fn pulse_rate_calculation() {
        let mc_rate = pulse_rate_hz(60, 60);
        assert!((mc_rate - 8.3333).abs() < 0.01);
        let charge_rate = pulse_rate_hz(300, 60);
        assert!((charge_rate - 2.7777).abs() < 0.01);
    }
}
