use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::config::{MouseButton, Profile, TriggerAction, WorkMode};
use crate::win32::input::{send_key, send_mouse_button, send_scroll};
use crate::win32::keys::KeyBinding;
use crate::win32::timer::PrecisionTimer;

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

/// Advance an absolute tick deadline without cumulative drift; resync if lagged > 1 full interval.
pub fn advance_deadline(current: Instant, now: Instant, interval: Duration) -> Instant {
    let next = current + interval;
    if now > next + interval {
        now + interval
    } else {
        next
    }
}

/// RAII guard ensuring a pressed mouse button is always released even on early exit or unwind.
struct MousePressGuard {
    button: MouseButton,
    held: bool,
}

impl MousePressGuard {
    fn press(button: MouseButton) -> (Self, bool) {
        let ok = send_mouse_button(button, true);
        (Self { button, held: ok }, ok)
    }

    fn release(&mut self) -> bool {
        if self.held {
            self.held = false;
            send_mouse_button(self.button, false)
        } else {
            false
        }
    }
}

impl Drop for MousePressGuard {
    fn drop(&mut self) {
        if self.held {
            self.held = false;
            let _ = send_mouse_button(self.button, false);
        }
    }
}

/// RAII guard ensuring a pressed keyboard key is always released even on early exit or unwind.
struct KeyPressGuard<'a> {
    key: &'a KeyBinding,
    use_scancode: bool,
    held: bool,
}

impl<'a> KeyPressGuard<'a> {
    fn press(key: &'a KeyBinding, use_scancode: bool) -> (Self, bool) {
        let ok = send_key(key, false, use_scancode);
        (
            Self {
                key,
                use_scancode,
                held: ok,
            },
            ok,
        )
    }

    fn release(&mut self) -> bool {
        if self.held {
            self.held = false;
            send_key(self.key, true, self.use_scancode)
        } else {
            false
        }
    }
}

impl Drop for KeyPressGuard<'_> {
    fn drop(&mut self) {
        if self.held {
            self.held = false;
            let _ = send_key(self.key, true, self.use_scancode);
        }
    }
}

pub struct Engine {
    running: bool,
    stop: Arc<AtomicBool>,
    counter: Arc<AtomicU64>,
    uipi_blocked: Arc<AtomicBool>,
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
            uipi_blocked: Arc::new(AtomicBool::new(false)),
            worker: None,
            started_at: None,
            active_mode: WorkMode::Click,
            active_action: TriggerAction::Repeat,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn is_uipi_blocked(&self) -> bool {
        self.uipi_blocked.load(Ordering::Relaxed)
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
        self.uipi_blocked.store(false, Ordering::Relaxed);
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
        let uipi_blocked = Arc::clone(&self.uipi_blocked);
        let snapshot = profile.clone();

        let handle = thread::Builder::new()
            .name("pulse-worker".to_owned())
            .spawn(move || {
                let timer = PrecisionTimer::acquire();
                match snapshot.mode {
                    WorkMode::Click => match snapshot.click.action {
                        TriggerAction::Repeat => {
                            run_click_repeat(&snapshot, &timer, &stop, &counter, &uipi_blocked)
                        }
                        TriggerAction::Pulse => {
                            run_click_pulse(&snapshot, &timer, &stop, &counter, &uipi_blocked)
                        }
                        TriggerAction::Hold => run_click_hold(&snapshot, &stop, &uipi_blocked),
                    },
                    WorkMode::Scroll => {
                        run_scroll_loop(&snapshot, &timer, &stop, &counter, &uipi_blocked)
                    }
                    WorkMode::Keyboard => match snapshot.keyboard.action {
                        TriggerAction::Repeat => {
                            run_keyboard_repeat(&snapshot, &timer, &stop, &counter, &uipi_blocked)
                        }
                        TriggerAction::Pulse => {
                            run_keyboard_pulse(&snapshot, &timer, &stop, &counter, &uipi_blocked)
                        }
                        TriggerAction::Hold => run_keyboard_hold(&snapshot, &stop, &uipi_blocked),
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
        self.uipi_blocked.store(false, Ordering::Relaxed);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn record_send_result(ok: bool, counter: &AtomicU64, uipi_blocked: &AtomicBool) {
    if ok {
        counter.fetch_add(1, Ordering::Relaxed);
        if uipi_blocked.load(Ordering::Relaxed) {
            uipi_blocked.store(false, Ordering::Relaxed);
        }
    } else {
        uipi_blocked.store(true, Ordering::Relaxed);
    }
}

fn wait_until_stopped(stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(15));
    }
}

fn run_click_repeat(
    profile: &Profile,
    timer: &PrecisionTimer,
    stop: &AtomicBool,
    counter: &AtomicU64,
    uipi_blocked: &AtomicBool,
) {
    let interval = cycle_interval(profile.click.cps);
    let hold = effective_click_hold(profile.click.hold_ms, interval);
    let button = profile.click.button;
    let mut next_tick = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        let press_start = Instant::now();
        let (mut guard, down_ok) = MousePressGuard::press(button);
        if down_ok && !hold.is_zero() {
            timer.wait_until(press_start + hold, stop);
        }
        let up_ok = guard.release();
        record_send_result(down_ok && up_ok, counter, uipi_blocked);

        next_tick = advance_deadline(next_tick, Instant::now(), interval);
        timer.wait_until(next_tick, stop);
    }
}

fn run_click_pulse(
    profile: &Profile,
    timer: &PrecisionTimer,
    stop: &AtomicBool,
    counter: &AtomicU64,
    uipi_blocked: &AtomicBool,
) {
    let press = Duration::from_millis(u64::from(profile.click.press_ms.max(5)));
    let release = Duration::from_millis(u64::from(profile.click.release_ms.max(5)));
    let button = profile.click.button;

    while !stop.load(Ordering::Relaxed) {
        let (mut guard, down_ok) = MousePressGuard::press(button);
        if down_ok {
            timer.wait_duration(press, stop);
        }
        let up_ok = guard.release();
        if stop.load(Ordering::Relaxed) {
            break;
        }
        record_send_result(down_ok && up_ok, counter, uipi_blocked);
        timer.wait_duration(release, stop);
    }
}

fn run_click_hold(profile: &Profile, stop: &AtomicBool, uipi_blocked: &AtomicBool) {
    let (mut guard, down_ok) = MousePressGuard::press(profile.click.button);
    if !down_ok {
        uipi_blocked.store(true, Ordering::Relaxed);
    }
    wait_until_stopped(stop);
    let _ = guard.release();
}

fn run_scroll_loop(
    profile: &Profile,
    timer: &PrecisionTimer,
    stop: &AtomicBool,
    counter: &AtomicU64,
    uipi_blocked: &AtomicBool,
) {
    let interval = cycle_interval(profile.scroll.sps);
    let direction = profile.scroll.direction;
    let lines = profile.scroll.lines_per_tick;
    let mut next_tick = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        let ok = send_scroll(direction, lines);
        record_send_result(ok, counter, uipi_blocked);

        next_tick = advance_deadline(next_tick, Instant::now(), interval);
        timer.wait_until(next_tick, stop);
    }
}

fn run_keyboard_repeat(
    profile: &Profile,
    timer: &PrecisionTimer,
    stop: &AtomicBool,
    counter: &AtomicU64,
    uipi_blocked: &AtomicBool,
) {
    let interval = cycle_interval(profile.keyboard.kps);
    let hold = effective_key_hold(profile.keyboard.hold_ms, interval);
    let key = &profile.keyboard.key;
    let use_scancode = profile.keyboard.use_scancode;
    let mut next_tick = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        let press_start = Instant::now();
        let (mut guard, down_ok) = KeyPressGuard::press(key, use_scancode);
        if down_ok {
            timer.wait_until(press_start + hold, stop);
        }
        let up_ok = guard.release();
        record_send_result(down_ok && up_ok, counter, uipi_blocked);

        next_tick = advance_deadline(next_tick, Instant::now(), interval);
        timer.wait_until(next_tick, stop);
    }
}

fn run_keyboard_pulse(
    profile: &Profile,
    timer: &PrecisionTimer,
    stop: &AtomicBool,
    counter: &AtomicU64,
    uipi_blocked: &AtomicBool,
) {
    let press = Duration::from_millis(u64::from(profile.keyboard.press_ms.max(5)));
    let release = Duration::from_millis(u64::from(profile.keyboard.release_ms.max(5)));
    let key = &profile.keyboard.key;
    let use_scancode = profile.keyboard.use_scancode;

    while !stop.load(Ordering::Relaxed) {
        let (mut guard, down_ok) = KeyPressGuard::press(key, use_scancode);
        if down_ok {
            timer.wait_duration(press, stop);
        }
        let up_ok = guard.release();
        if stop.load(Ordering::Relaxed) {
            break;
        }
        record_send_result(down_ok && up_ok, counter, uipi_blocked);
        timer.wait_duration(release, stop);
    }
}

fn run_keyboard_hold(profile: &Profile, stop: &AtomicBool, uipi_blocked: &AtomicBool) {
    let (mut guard, down_ok) =
        KeyPressGuard::press(&profile.keyboard.key, profile.keyboard.use_scancode);
    if !down_ok {
        uipi_blocked.store(true, Ordering::Relaxed);
    }
    wait_until_stopped(stop);
    let _ = guard.release();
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
        assert_eq!(
            effective_key_hold(60, cycle_interval(8.0)),
            Duration::from_millis(60)
        );
        assert_eq!(
            effective_key_hold(5, cycle_interval(50.0)),
            Duration::from_millis(5)
        );
        assert_eq!(
            effective_key_hold(5, cycle_interval(500.0)),
            Duration::from_micros(1600)
        );
        assert_eq!(effective_key_hold(0, cycle_interval(50.0)), KEY_PRESS_MIN);
    }

    #[test]
    fn pulse_rate_calculation() {
        let mc_rate = pulse_rate_hz(60, 60);
        assert!((mc_rate - 8.3333).abs() < 0.01);
        let charge_rate = pulse_rate_hz(300, 60);
        assert!((charge_rate - 2.7777).abs() < 0.01);
    }

    #[test]
    fn advance_deadline_avoids_drift_and_resyncs_after_stall() {
        let t0 = Instant::now();
        let interval = Duration::from_millis(10);
        // Normal on-time tick: advances strictly from t0 + interval.
        let t1 = advance_deadline(t0, t0 + Duration::from_millis(2), interval);
        assert_eq!(t1, t0 + interval);
        // Severe stall (> 2 intervals behind): resyncs to now + interval instead of bursting.
        let stalled_now = t0 + Duration::from_millis(50);
        let t2 = advance_deadline(t0, stalled_now, interval);
        assert_eq!(t2, stalled_now + interval);
    }

    #[test]
    fn record_send_result_tracks_uipi_blocks_without_inflating_count() {
        let counter = AtomicU64::new(0);
        let blocked = AtomicBool::new(false);

        record_send_result(false, &counter, &blocked);
        assert_eq!(counter.load(Ordering::Relaxed), 0);
        assert!(blocked.load(Ordering::Relaxed));

        record_send_result(true, &counter, &blocked);
        assert_eq!(counter.load(Ordering::Relaxed), 1);
        assert!(!blocked.load(Ordering::Relaxed));
    }
}
