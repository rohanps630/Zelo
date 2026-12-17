//! macOS accessibility-display settings probe (Phase 7/J7).
//!
//! `NSWorkspace.accessibilityDisplayShouldReduceMotion/…` has no safe-Rust
//! surface here: the objc2 generated methods are `unsafe fn`s and this
//! workspace denies `unsafe_code`. The same cfprefsd-backed values are
//! readable through the `defaults` tool, so the probe stats the
//! `com.apple.universalaccess` plist at 500 ms while active, backing off to 4 s while idle (a `stat`, not a
//! spawn) and re-reads through `defaults read` only when its mtime moves.
//! Off macOS the probe is inert and reports the all-false default.

#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

use crate::DisplaySettings;

/// How often the runner may stat the preferences file while idle.
#[cfg(target_os = "macos")]
const POLL: Duration = Duration::from_millis(500);

#[cfg(target_os = "macos")]
struct Inner {
    path: std::path::PathBuf,
    seen_mtime: Option<std::time::SystemTime>,
    last_check: Instant,
    interval: Duration,
}

pub(crate) struct SettingsProbe {
    current: DisplaySettings,
    #[cfg(target_os = "macos")]
    inner: Option<Inner>,
}

impl SettingsProbe {
    pub(crate) fn new() -> Self {
        let current = read_now();
        #[cfg(target_os = "macos")]
        let inner = preferences_path().map(|path| {
            let seen_mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            Inner {
                path,
                seen_mtime,
                last_check: Instant::now(),
                interval: POLL,
            }
        });
        Self {
            current,
            #[cfg(target_os = "macos")]
            inner,
        }
    }

    pub(crate) fn current(&self) -> DisplaySettings {
        self.current
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn observe(&mut self, event: &winit::event::WindowEvent) {
        use winit::event::WindowEvent;
        if matches!(
            event,
            WindowEvent::Focused(true)
                | WindowEvent::KeyboardInput { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::CursorMoved { .. }
                | WindowEvent::Touch(_)
                | WindowEvent::MouseWheel { .. }
        ) {
            self.input();
        }
    }

    /// Keep interactive latency low without moving an existing deadline forward.
    #[cfg(target_os = "macos")]
    pub(crate) fn input(&mut self) {
        if let Some(inner) = &mut self.inner {
            inner.interval = POLL;
        }
    }

    pub(crate) fn deadline(&self) -> Option<std::time::Instant> {
        #[cfg(target_os = "macos")]
        {
            let inner = self.inner.as_ref()?;
            inner.last_check.checked_add(inner.interval)
        }
        #[cfg(not(target_os = "macos"))]
        None
    }

    /// Polls for a change; returns the new snapshot exactly once per change.
    pub(crate) fn tick(&mut self) -> Option<DisplaySettings> {
        #[cfg(target_os = "macos")]
        {
            let inner = self.inner.as_mut()?;
            if inner.last_check.elapsed() < inner.interval {
                return None;
            }
            inner.last_check = Instant::now();
            inner.interval = (inner.interval * 2).min(Duration::from_secs(4));
            let mtime = std::fs::metadata(&inner.path)
                .and_then(|m| m.modified())
                .ok()?;
            if Some(mtime) == inner.seen_mtime {
                return None;
            }
            inner.interval = POLL;
            inner.seen_mtime = Some(mtime);
        }
        #[cfg(not(target_os = "macos"))]
        return None;
        #[cfg(target_os = "macos")]
        {
            let next = read_now();
            if next == self.current {
                return None;
            }
            self.current = next;
            Some(next)
        }
    }
}

#[cfg(target_os = "macos")]
fn preferences_path() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")?;
    let mut path = std::path::PathBuf::from(home);
    path.push("Library/Preferences/com.apple.universalaccess.plist");
    Some(path)
}

/// Reads the three display-option keys through `defaults` (macOS only;
/// all-false elsewhere or on any failure — the settings are a preference,
/// never a reason to fail startup).
fn read_now() -> DisplaySettings {
    #[cfg(target_os = "macos")]
    {
        let Ok(output) = std::process::Command::new("defaults")
            .args(["read", "com.apple.universalaccess"])
            .output()
        else {
            return DisplaySettings::default();
        };
        if !output.status.success() {
            return DisplaySettings::default();
        }
        parse_defaults_output(&String::from_utf8_lossy(&output.stdout))
    }
    #[cfg(not(target_os = "macos"))]
    DisplaySettings::default()
}

/// Parses `defaults read com.apple.universalaccess` dict output: absent
/// keys (the macOS default) stay false.
#[cfg(any(target_os = "macos", test))]
fn parse_defaults_output(text: &str) -> DisplaySettings {
    let mut settings = DisplaySettings::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_end_matches(';');
        let on = value == "1" || value.eq_ignore_ascii_case("true");
        match key.trim() {
            "reduceMotion" => settings.reduce_motion = on,
            "increaseContrast" => settings.increase_contrast = on,
            "reduceTransparency" => settings.reduce_transparency = on,
            _ => {}
        }
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defaults_dict_output() {
        let shown = parse_defaults_output(
            "{\n    reduceMotion = 1;\n    increaseContrast = 0;\n    History = {};\n}",
        );
        assert_eq!(
            shown,
            DisplaySettings {
                reduce_motion: true,
                increase_contrast: false,
                reduce_transparency: false,
            }
        );
        assert_eq!(
            parse_defaults_output("{\n}"),
            DisplaySettings::default(),
            "absent keys are the macOS default (off)"
        );
        assert!(parse_defaults_output("reduceTransparency = true;").reduce_transparency);
    }
}

#[cfg(all(test, target_os = "macos"))]
mod idle_tests;
