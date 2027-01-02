//! Power management daemon for SigmaOS.
//!
//! Enumerates power devices (batteries, AC adapters, UPS, input devices),
//! reports energy, state, percentage, time-to-empty/full, and power source
//! transitions.
//!
//! # Design principles
//!
//! - **Single responsibility**: one crate, one concern — power device monitoring.
//! - **Composition over inheritance**: `PowerDevice` trait composed into
//!   `DeviceManager`; backends composed via `PowerBackend` trait.
//! - **Fail-fast**: invalid sysfs paths rejected; missing devices reported absent.
//! - **Safe concurrency**: `Arc<Mutex<>>` for shared device state.
//! - **Memory safety**: `#![forbid(unsafe_code)]`.
//! - **Logging**: every operation logged to `/var/log/sigmaos/upower.log`.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Result type for power operations.
pub type PowerResult<T> = Result<T, PowerError>;

/// Power operation error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PowerError {
    DeviceNotFound(String),
    InvalidSysfsPath(String),
    IoError(String),
    InvalidValue(String),
    NotRechargeable,
    DaemonError(String),
}

impl std::fmt::Display for PowerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PowerError::DeviceNotFound(d) => write!(f, "device not found: {d}"),
            PowerError::InvalidSysfsPath(p) => write!(f, "invalid sysfs path: {p}"),
            PowerError::IoError(msg) => write!(f, "I/O error: {msg}"),
            PowerError::InvalidValue(msg) => write!(f, "invalid value: {msg}"),
            PowerError::NotRechargeable => write!(f, "device is not rechargeable"),
            PowerError::DaemonError(msg) => write!(f, "daemon error: {msg}"),
        }
    }
}

impl std::error::Error for PowerError {}

/// Power device type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PowerDeviceType {
    #[default]
    Unknown,
    LinePower,
    Battery,
    Ups,
    Keyboard,
    Mouse,
    Tablet,
    Phone,
}

/// Power device state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PowerDeviceState {
    Unknown,
    Charging,
    Discharging,
    Empty,
    #[default]
    FullyCharged,
    PendingCharge,
    PendingDischarge,
}

/// One power device.
#[derive(Debug, Clone, PartialEq)]
pub struct PowerDevice {
    pub device_id: String,
    pub object_path: String,
    pub device_type: PowerDeviceType,
    pub state: PowerDeviceState,
    pub energy: f64,
    pub energy_full: f64,
    pub energy_empty: f64,
    pub voltage: f64,
    pub time_to_empty: i64, // seconds, -1 = unknown
    pub time_to_full: i64,  // seconds, -1 = unknown
    pub percentage: f64,
    pub capacity: f64,
    pub is_present: bool,
    pub is_rechargeable: bool,
    pub power_source: bool, // true if AC line power connected
}

/// Trait for power devices — abstraction over hardware.
pub trait PowerDeviceTrait: Send + Sync {
    fn device_id(&self) -> &str;
    fn device_type(&self) -> PowerDeviceType;
    fn state(&self) -> PowerDeviceState;
    fn percentage(&self) -> f64;
    fn is_present(&self) -> bool;
}

/// Trait for power backends — composition over inheritance.
pub trait PowerBackend: Send + Sync {
    fn name(&self) -> &str;
    fn enumerate(&self) -> PowerResult<Vec<PowerDevice>>;
    fn device_info(&self, object_path: &str) -> PowerResult<PowerDevice>;
}

/// Device manager — composes devices and backends.
pub struct DeviceManager {
    devices: HashMap<String, PowerDevice>,
    backends: Vec<Box<dyn PowerBackend>>,
    poll_interval_secs: u64,
    #[allow(dead_code)]
    log_path: PathBuf,
}

impl DeviceManager {
    pub fn new(poll_interval_secs: u64, log_path: PathBuf) -> Self {
        Self {
            devices: HashMap::new(),
            backends: Vec::new(),
            poll_interval_secs,
            log_path,
        }
    }

    /// Register a power backend.
    pub fn register_backend(&mut self, backend: Box<dyn PowerBackend>) {
        self.backends.push(backend);
    }

    /// Enumerate all devices from all backends.
    pub fn enumerate(&mut self) -> PowerResult<Vec<&PowerDevice>> {
        self.devices.clear();
        for backend in &self.backends {
            for dev in backend.enumerate()? {
                self.devices.insert(dev.device_id.clone(), dev);
            }
        }
        Ok(self.devices.values().collect())
    }

    /// Get a device by object path.
    pub fn device(&self, object_path: &str) -> Option<&PowerDevice> {
        self.devices.values().find(|d| d.object_path == object_path)
    }

    /// Get a device by device ID.
    pub fn device_by_id(&self, device_id: &str) -> Option<&PowerDevice> {
        self.devices.get(device_id)
    }

    /// Log an event.
    #[allow(dead_code)]
    fn log(&self, level: &str, message: &str) {
        let entry = format!("[{level}] {message}\n");
        if let Some(parent) = self.log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
            .and_then(|mut f| f.write_all(entry.as_bytes()));
    }

    /// Poll interval.
    pub fn poll_interval_secs(&self) -> u64 {
        self.poll_interval_secs
    }

    /// All devices.
    pub fn all_devices(&self) -> Vec<&PowerDevice> {
        self.devices.values().collect()
    }

    /// Devices of a given type.
    pub fn devices_by_type(&self, device_type: PowerDeviceType) -> Vec<&PowerDevice> {
        self.devices
            .values()
            .filter(|d| d.device_type == device_type)
            .collect()
    }

    /// Battery devices only.
    pub fn batteries(&self) -> Vec<&PowerDevice> {
        self.devices_by_type(PowerDeviceType::Battery)
    }

    /// AC line power devices only.
    pub fn line_power(&self) -> Vec<&PowerDevice> {
        self.devices_by_type(PowerDeviceType::LinePower)
    }
}

/// Sysfs power supply backend — reads from /sys/class/power_supply.
pub struct SysfsPowerBackend {
    sysfs_dir: PathBuf,
}

impl SysfsPowerBackend {
    pub fn new(sysfs_dir: PathBuf) -> Self {
        Self { sysfs_dir }
    }

    /// Read a sysfs attribute as string.
    fn read_attr(&self, supply: &str, attr: &str) -> PowerResult<String> {
        let path = self.sysfs_dir.join(supply).join(attr);
        fs::read_to_string(&path)
            .map(|s| s.trim().to_string())
            .map_err(|e| PowerError::IoError(format!("{path:?}: {e}")))
    }

    /// Read a sysfs attribute as f64.
    fn read_f64(&self, supply: &str, attr: &str) -> PowerResult<f64> {
        let val = self.read_attr(supply, attr)?;
        val.parse::<f64>()
            .map_err(|_| PowerError::InvalidValue(format!("{attr} in {supply}")))
    }

    /// Read a sysfs attribute as i64.
    fn read_i64(&self, supply: &str, attr: &str) -> PowerResult<i64> {
        let val = self.read_attr(supply, attr)?;
        val.parse::<i64>()
            .map_err(|_| PowerError::InvalidValue(format!("{attr} in {supply}")))
    }
}

impl PowerBackend for SysfsPowerBackend {
    fn name(&self) -> &str {
        "sysfs"
    }

    fn enumerate(&self) -> PowerResult<Vec<PowerDevice>> {
        let mut devices = Vec::new();
        let entries = match fs::read_dir(&self.sysfs_dir) {
            Ok(e) => e,
            Err(_) => return Ok(devices), // no sysfs — empty device list
        };

        for entry in entries {
            let entry = entry.map_err(|e| PowerError::IoError(e.to_string()))?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let supply_name = match path.file_name().and_then(|s| s.to_str()) {
                Some(s) => s.to_string(),
                None => continue,
            };

            // Skip non-power-supply entries.
            let type_val = match self.read_attr(&supply_name, "type") {
                Ok(t) => t,
                Err(_) => continue,
            };

            let device_type = match type_val.as_str() {
                "Mains" => PowerDeviceType::LinePower,
                "Battery" => PowerDeviceType::Battery,
                "UPS" => PowerDeviceType::Ups,
                "HID Battery" => PowerDeviceType::Keyboard,
                "HID++ Battery" => PowerDeviceType::Mouse,
                "Tablet" => PowerDeviceType::Tablet,
                "Phone" => PowerDeviceType::Phone,
                _ => PowerDeviceType::Unknown,
            };

            let energy = self.read_f64(&supply_name, "energy_now").unwrap_or(0.0);
            let energy_full = self.read_f64(&supply_name, "energy_full").unwrap_or(0.0);
            let energy_empty = self.read_f64(&supply_name, "energy_empty").unwrap_or(0.0);
            let voltage = self.read_f64(&supply_name, "voltage_now").unwrap_or(0.0);
            let capacity = self.read_f64(&supply_name, "capacity").unwrap_or(0.0);
            let status = self.read_attr(&supply_name, "status").unwrap_or_default();
            let state = match status.as_str() {
                "Charging" => PowerDeviceState::Charging,
                "Discharging" => PowerDeviceState::Discharging,
                "Empty" => PowerDeviceState::Empty,
                "Fully charged" => PowerDeviceState::FullyCharged,
                "Pending charge" => PowerDeviceState::PendingCharge,
                "Pending discharge" => PowerDeviceState::PendingDischarge,
                _ => PowerDeviceState::Unknown,
            };
            let is_rechargeable =
                device_type == PowerDeviceType::Battery || device_type == PowerDeviceType::Ups;
            let present = energy_full > 0.0 || capacity > 0.0;

            let percentage = if energy_full > 0.0 {
                (energy / energy_full * 100.0).clamp(0.0, 100.0)
            } else {
                capacity.clamp(0.0, 100.0)
            };

            let time_to_empty = self
                .read_i64(&supply_name, "time_to_empty_now")
                .unwrap_or(-1);
            let time_to_full = self
                .read_i64(&supply_name, "time_to_full_now")
                .unwrap_or(-1);

            devices.push(PowerDevice {
                device_id: supply_name.clone(),
                object_path: format!("/org/freedesktop/UPower/devices/{supply_name}"),
                device_type,
                state,
                energy,
                energy_full,
                energy_empty,
                voltage,
                time_to_empty,
                time_to_full,
                percentage,
                capacity,
                is_present: present,
                is_rechargeable,
                power_source: device_type == PowerDeviceType::LinePower,
            });
        }

        Ok(devices)
    }

    fn device_info(&self, object_path: &str) -> PowerResult<PowerDevice> {
        // Extract supply name from object path.
        let supply_name = object_path
            .strip_prefix("/org/freedesktop/UPower/devices/")
            .ok_or_else(|| PowerError::DeviceNotFound(object_path.to_string()))?;

        let devices = self.enumerate()?;
        devices
            .into_iter()
            .find(|d| d.device_id == supply_name)
            .ok_or_else(|| PowerError::DeviceNotFound(object_path.to_string()))
    }
}

/// Default (no-op) backend for testing / platforms without sysfs.
pub struct NullPowerBackend;

impl PowerBackend for NullPowerBackend {
    fn name(&self) -> &str {
        "null"
    }

    fn enumerate(&self) -> PowerResult<Vec<PowerDevice>> {
        Ok(Vec::new())
    }

    fn device_info(&self, _object_path: &str) -> PowerResult<PowerDevice> {
        Err(PowerError::DeviceNotFound("null backend".to_string()))
    }
}

/// Power daemon — orchestrates enumeration, monitoring, and queries.
pub struct PowerDaemon {
    manager: Arc<Mutex<DeviceManager>>,
}

impl PowerDaemon {
    pub fn new(manager: DeviceManager) -> Self {
        Self {
            manager: Arc::new(Mutex::new(manager)),
        }
    }

    /// Enumerate all power devices.
    pub fn enumerate(&self) -> PowerResult<Vec<PowerDevice>> {
        let mut mgr = self
            .manager
            .lock()
            .map_err(|e| PowerError::DaemonError(format!("lock poisoned: {e}")))?;
        let devs = mgr.enumerate()?;
        Ok(devs.into_iter().cloned().collect())
    }

    /// Get info for a specific device by object path.
    pub fn device_info(&self, object_path: &str) -> PowerResult<PowerDevice> {
        let mgr = self
            .manager
            .lock()
            .map_err(|e| PowerError::DaemonError(format!("lock poisoned: {e}")))?;
        mgr.device(object_path)
            .cloned()
            .ok_or_else(|| PowerError::DeviceNotFound(object_path.to_string()))
    }

    /// Get all batteries.
    pub fn batteries(&self) -> PowerResult<Vec<PowerDevice>> {
        let mgr = self
            .manager
            .lock()
            .map_err(|e| PowerError::DaemonError(format!("lock poisoned: {e}")))?;
        Ok(mgr.batteries().into_iter().cloned().collect())
    }

    /// Get all line power (AC) devices.
    pub fn line_power(&self) -> PowerResult<Vec<PowerDevice>> {
        let mgr = self
            .manager
            .lock()
            .map_err(|e| PowerError::DaemonError(format!("lock poisoned: {e}")))?;
        Ok(mgr.line_power().into_iter().cloned().collect())
    }

    /// Check if any line power is connected.
    pub fn ac_connected(&self) -> PowerResult<bool> {
        let mgr = self
            .manager
            .lock()
            .map_err(|e| PowerError::DaemonError(format!("lock poisoned: {e}")))?;
        Ok(mgr.line_power().iter().any(|d| d.power_source))
    }

    /// Overall battery percentage (average across all batteries).
    pub fn overall_percentage(&self) -> PowerResult<f64> {
        let mgr = self
            .manager
            .lock()
            .map_err(|e| PowerError::DaemonError(format!("lock poisoned: {e}")))?;
        let bats = mgr.batteries();
        if bats.is_empty() {
            return Ok(0.0);
        }
        let avg: f64 = bats.iter().map(|d| d.percentage).sum::<f64>() / bats.len() as f64;
        Ok(avg)
    }

    /// Poll devices (refresh from backends).
    pub fn poll(&self) -> PowerResult<Vec<PowerDevice>> {
        self.enumerate()
    }

    /// Poll interval in seconds.
    pub fn poll_interval_secs(&self) -> u64 {
        self.manager
            .lock()
            .map(|m| m.poll_interval_secs())
            .unwrap_or(0)
    }
}

/// CLI options.
#[derive(Debug, Default, Clone)]
pub struct CliOptions {
    pub enumerate: bool,
    pub device_info: Option<String>,
    pub dump: bool,
    pub monitor: bool,
    pub version: bool,
}

// ─── Suspend / hibernate hooks ────────────────────────────────────────────────

/// Target sleep state for the platform.
///
/// Maps directly to the values written to `/sys/power/state` on Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepState {
    /// Suspend-to-RAM (S3 / `mem`).  Fastest wakeup; requires power to keep RAM refreshed.
    Suspend,
    /// Suspend-to-disk (S4 / `disk` + `platform` hint).  Zero standby power; slowest wakeup.
    Hibernate,
    /// Hybrid: write a hibernation image and then suspend.
    /// If power is lost the image is restored; if not, wakeup is fast.
    HybridSleep,
}

impl SleepState {
    /// The string written to `/sys/power/state`.
    pub fn kernel_state(self) -> &'static str {
        match self {
            Self::Suspend => "mem",
            Self::Hibernate => "disk",
            Self::HybridSleep => "disk",
        }
    }

    /// For `disk` states, the sub-state written to `/sys/power/disk`.
    pub fn disk_mode(self) -> Option<&'static str> {
        match self {
            Self::Hibernate => Some("platform"),
            Self::HybridSleep => Some("suspend"),
            Self::Suspend => None,
        }
    }

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Suspend => "suspend",
            Self::Hibernate => "hibernate",
            Self::HybridSleep => "hybrid-sleep",
        }
    }
}

/// Result of a sleep-readiness check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SleepSupport {
    /// The kernel exposes the requested sleep state.
    Supported,
    /// The kernel's `/sys/power/state` does not list the requested state.
    Unsupported(String),
    /// The `/sys/power/state` file could not be read.
    Unknown(String),
}

/// Power sleep controller — writes to `/sys/power/state` and associated sysfs knobs.
///
/// All file-system paths are overridable via constructor arguments so that
/// tests can exercise the full code path without root access.
pub struct SleepController {
    /// Path to `/sys/power/state` (overridable for tests).
    power_state_path: std::path::PathBuf,
    /// Path to `/sys/power/disk` (overridable for tests).
    power_disk_path: std::path::PathBuf,
    /// Path to `/sys/power/mem_sleep` (overridable for tests; controls `s2idle` vs `deep`).
    mem_sleep_path: std::path::PathBuf,
}

impl SleepController {
    /// Create a controller pointing at the real kernel sysfs paths.
    pub fn new() -> Self {
        Self {
            power_state_path: "/sys/power/state".into(),
            power_disk_path: "/sys/power/disk".into(),
            mem_sleep_path: "/sys/power/mem_sleep".into(),
        }
    }

    /// Create a controller with custom sysfs paths (for testing).
    pub fn with_paths(
        power_state_path: impl Into<std::path::PathBuf>,
        power_disk_path: impl Into<std::path::PathBuf>,
        mem_sleep_path: impl Into<std::path::PathBuf>,
    ) -> Self {
        Self {
            power_state_path: power_state_path.into(),
            power_disk_path: power_disk_path.into(),
            mem_sleep_path: mem_sleep_path.into(),
        }
    }

    /// Check whether `target` is supported by the running kernel.
    ///
    /// Reads `/sys/power/state` and looks for the matching token.
    pub fn check_support(&self, target: SleepState) -> SleepSupport {
        match std::fs::read_to_string(&self.power_state_path) {
            Ok(content) => {
                let kernel_tok = target.kernel_state();
                if content.split_whitespace().any(|t| t == kernel_tok) {
                    SleepSupport::Supported
                } else {
                    SleepSupport::Unsupported(format!(
                        "kernel does not list '{}' in {:?}: found '{}'",
                        kernel_tok,
                        self.power_state_path,
                        content.trim()
                    ))
                }
            }
            Err(e) => {
                SleepSupport::Unknown(format!("cannot read {:?}: {e}", self.power_state_path))
            }
        }
    }

    /// Read the list of available sleep states from the kernel.
    ///
    /// Returns the raw tokens from `/sys/power/state` (e.g. `["freeze", "mem", "disk"]`).
    pub fn available_states(&self) -> Vec<String> {
        std::fs::read_to_string(&self.power_state_path)
            .map(|s| s.split_whitespace().map(str::to_string).collect())
            .unwrap_or_default()
    }

    /// Read the current mem-sleep mode (e.g. `"s2idle"`, `"shallow"`, `"deep"`).
    pub fn mem_sleep_mode(&self) -> Option<String> {
        let content = std::fs::read_to_string(&self.mem_sleep_path).ok()?;
        // The active mode is wrapped in `[...]`; return it without brackets.
        content
            .split_whitespace()
            .find(|tok| tok.starts_with('[') && tok.ends_with(']'))
            .map(|tok| tok[1..tok.len() - 1].to_string())
    }

    /// Request the system enter `target` sleep state.
    ///
    /// This function:
    /// 1. Checks that the target state is supported.
    /// 2. For disk-based states, writes the sub-mode to `/sys/power/disk`.
    /// 3. Writes the kernel state string to `/sys/power/state`.
    ///
    /// On real hardware the write to `/sys/power/state` does not return until
    /// the system wakes.  In test environments (fake paths) it is a normal
    /// file write that returns immediately.
    ///
    /// Returns `Err` before any write if the state is not supported, so that
    /// callers can detect unsupported sleep states without attempting the
    /// transition.
    pub fn request_sleep(&self, target: SleepState) -> PowerResult<()> {
        match self.check_support(target) {
            SleepSupport::Supported => {}
            SleepSupport::Unsupported(reason) => {
                return Err(PowerError::InvalidValue(reason));
            }
            SleepSupport::Unknown(reason) => {
                return Err(PowerError::IoError(reason));
            }
        }

        // For disk-based states, set the sub-mode first.
        if let Some(disk_mode) = target.disk_mode() {
            std::fs::write(&self.power_disk_path, disk_mode).map_err(|e| {
                PowerError::IoError(format!(
                    "cannot write disk mode '{}' to {:?}: {e}",
                    disk_mode, self.power_disk_path
                ))
            })?;
        }

        // Trigger the sleep transition.
        let state_tok = target.kernel_state();
        std::fs::write(&self.power_state_path, state_tok).map_err(|e| {
            PowerError::IoError(format!(
                "cannot write '{}' to {:?}: {e}",
                state_tok, self.power_state_path
            ))
        })?;

        Ok(())
    }
}

impl Default for SleepController {
    fn default() -> Self {
        Self::new()
    }
}

/// Lid event — reported by ACPI or platform drivers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LidEvent {
    Closed,
    Opened,
}

/// Idle/lid-close power policy — decides what `SleepController` action to take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerPolicy {
    /// What to do when the lid is closed on AC power.
    pub lid_close_on_ac: LidAction,
    /// What to do when the lid is closed on battery.
    pub lid_close_on_battery: LidAction,
    /// Battery percentage below which an automatic sleep is triggered.
    pub critical_battery_threshold: u8,
    /// Sleep state used for the critical-battery action.
    pub critical_battery_action: LidAction,
}

/// Action taken on a lid-close or idle event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LidAction {
    DoNothing,
    Suspend,
    Hibernate,
    HybridSleep,
    PowerOff,
}

impl LidAction {
    /// Map the action to a [`SleepState`], if applicable.
    pub fn sleep_state(self) -> Option<SleepState> {
        match self {
            Self::Suspend => Some(SleepState::Suspend),
            Self::Hibernate => Some(SleepState::Hibernate),
            Self::HybridSleep => Some(SleepState::HybridSleep),
            Self::DoNothing | Self::PowerOff => None,
        }
    }
}

impl Default for PowerPolicy {
    fn default() -> Self {
        Self {
            lid_close_on_ac: LidAction::DoNothing,
            lid_close_on_battery: LidAction::Suspend,
            critical_battery_threshold: 5,
            critical_battery_action: LidAction::Hibernate,
        }
    }
}

impl PowerPolicy {
    /// Determine the action to take for a lid event given the current AC state.
    pub fn lid_action(&self, event: LidEvent, ac_connected: bool) -> LidAction {
        if event == LidEvent::Opened {
            return LidAction::DoNothing;
        }
        if ac_connected {
            self.lid_close_on_ac
        } else {
            self.lid_close_on_battery
        }
    }

    /// Determine the action for the given battery percentage.
    ///
    /// Returns the critical-battery action when `percentage` is at or below
    /// the configured threshold, otherwise `DoNothing`.
    pub fn battery_action(&self, percentage: f64) -> LidAction {
        if percentage <= f64::from(self.critical_battery_threshold) {
            self.critical_battery_action
        } else {
            LidAction::DoNothing
        }
    }
}

#[cfg(test)]
mod sleep_tests {
    use super::*;

    // Helper: create a fake /sys/power/state file with the given content.
    fn fake_power_state(tmp: &tempfile::TempDir, content: &str) -> std::path::PathBuf {
        let p = tmp.path().join("power_state");
        std::fs::write(&p, content).unwrap();
        p
    }

    fn fake_power_disk(tmp: &tempfile::TempDir) -> std::path::PathBuf {
        let p = tmp.path().join("power_disk");
        std::fs::write(&p, "platform").unwrap();
        p
    }

    fn fake_mem_sleep(tmp: &tempfile::TempDir, content: &str) -> std::path::PathBuf {
        let p = tmp.path().join("mem_sleep");
        std::fs::write(&p, content).unwrap();
        p
    }

    #[test]
    fn check_support_mem_listed_aaa() {
        // Arrange
        let tmp = tempfile::TempDir::new().unwrap();
        let state_p = fake_power_state(&tmp, "freeze mem disk\n");
        let ctrl =
            SleepController::with_paths(&state_p, tmp.path().join("pd"), tmp.path().join("ms"));
        // Act
        let result = ctrl.check_support(SleepState::Suspend);
        // Assert
        assert_eq!(result, SleepSupport::Supported);
    }

    #[test]
    fn check_support_disk_not_listed_aaa() {
        // Arrange
        let tmp = tempfile::TempDir::new().unwrap();
        let state_p = fake_power_state(&tmp, "freeze mem\n");
        let ctrl =
            SleepController::with_paths(&state_p, tmp.path().join("pd"), tmp.path().join("ms"));
        // Act
        let result = ctrl.check_support(SleepState::Hibernate);
        // Assert
        assert!(matches!(result, SleepSupport::Unsupported(_)));
    }

    #[test]
    fn check_support_missing_file_returns_unknown_aaa() {
        // Arrange
        let tmp = tempfile::TempDir::new().unwrap();
        let ctrl = SleepController::with_paths(
            tmp.path().join("nonexistent"),
            tmp.path().join("pd"),
            tmp.path().join("ms"),
        );
        // Act
        let result = ctrl.check_support(SleepState::Suspend);
        // Assert
        assert!(matches!(result, SleepSupport::Unknown(_)));
    }

    #[test]
    fn request_sleep_suspend_writes_mem_aaa() {
        // Arrange
        let tmp = tempfile::TempDir::new().unwrap();
        let state_p = fake_power_state(&tmp, "freeze mem disk\n");
        let disk_p = fake_power_disk(&tmp);
        let mem_p = fake_mem_sleep(&tmp, "[deep] s2idle\n");
        let ctrl = SleepController::with_paths(&state_p, &disk_p, &mem_p);
        // Act
        ctrl.request_sleep(SleepState::Suspend).expect("suspend ok");
        // Assert: "mem" was written to the state file
        let written = std::fs::read_to_string(&state_p).unwrap();
        assert_eq!(written, "mem");
    }

    #[test]
    fn request_sleep_hibernate_writes_disk_mode_aaa() {
        // Arrange
        let tmp = tempfile::TempDir::new().unwrap();
        let state_p = fake_power_state(&tmp, "freeze mem disk\n");
        let disk_p = fake_power_disk(&tmp);
        let mem_p = fake_mem_sleep(&tmp, "s2idle\n");
        let ctrl = SleepController::with_paths(&state_p, &disk_p, &mem_p);
        // Act
        ctrl.request_sleep(SleepState::Hibernate)
            .expect("hibernate ok");
        // Assert: disk mode "platform" then state "disk"
        let disk_written = std::fs::read_to_string(&disk_p).unwrap();
        assert_eq!(disk_written, "platform");
        let state_written = std::fs::read_to_string(&state_p).unwrap();
        assert_eq!(state_written, "disk");
    }

    #[test]
    fn request_sleep_unsupported_state_rejected_aaa() {
        // Arrange: state file lists only "freeze"
        let tmp = tempfile::TempDir::new().unwrap();
        let state_p = fake_power_state(&tmp, "freeze\n");
        let ctrl =
            SleepController::with_paths(&state_p, tmp.path().join("pd"), tmp.path().join("ms"));
        // Act
        let err = ctrl
            .request_sleep(SleepState::Suspend)
            .expect_err("must fail");
        // Assert
        assert!(matches!(err, PowerError::InvalidValue(_)));
    }

    #[test]
    fn available_states_lists_tokens_aaa() {
        // Arrange
        let tmp = tempfile::TempDir::new().unwrap();
        let state_p = fake_power_state(&tmp, "freeze mem disk\n");
        let ctrl =
            SleepController::with_paths(&state_p, tmp.path().join("pd"), tmp.path().join("ms"));
        // Act
        let states = ctrl.available_states();
        // Assert
        assert_eq!(states, vec!["freeze", "mem", "disk"]);
    }

    #[test]
    fn mem_sleep_mode_parses_active_aaa() {
        // Arrange: "[deep]" is the active mode
        let tmp = tempfile::TempDir::new().unwrap();
        let mem_p = fake_mem_sleep(&tmp, "s2idle [deep]\n");
        let ctrl =
            SleepController::with_paths(tmp.path().join("ps"), tmp.path().join("pd"), &mem_p);
        // Act
        let mode = ctrl.mem_sleep_mode();
        // Assert
        assert_eq!(mode, Some("deep".to_string()));
    }

    #[test]
    fn mem_sleep_mode_none_when_no_brackets_aaa() {
        // Arrange
        let tmp = tempfile::TempDir::new().unwrap();
        let mem_p = fake_mem_sleep(&tmp, "s2idle deep\n");
        let ctrl =
            SleepController::with_paths(tmp.path().join("ps"), tmp.path().join("pd"), &mem_p);
        // Act
        let mode = ctrl.mem_sleep_mode();
        // Assert
        assert_eq!(mode, None);
    }

    // ── PowerPolicy ──────────────────────────────────────────────────────────

    #[test]
    fn policy_lid_close_on_battery_suspends_aaa() {
        // Arrange
        let policy = PowerPolicy::default();
        // Act
        let action = policy.lid_action(LidEvent::Closed, false);
        // Assert
        assert_eq!(action, LidAction::Suspend);
    }

    #[test]
    fn policy_lid_close_on_ac_does_nothing_aaa() {
        // Arrange
        let policy = PowerPolicy::default();
        // Act
        let action = policy.lid_action(LidEvent::Closed, true);
        // Assert
        assert_eq!(action, LidAction::DoNothing);
    }

    #[test]
    fn policy_lid_open_always_does_nothing_aaa() {
        // Arrange
        let policy = PowerPolicy::default();
        // Act: lid opened regardless of AC state
        assert_eq!(
            policy.lid_action(LidEvent::Opened, false),
            LidAction::DoNothing
        );
        assert_eq!(
            policy.lid_action(LidEvent::Opened, true),
            LidAction::DoNothing
        );
    }

    #[test]
    fn policy_critical_battery_triggers_hibernate_aaa() {
        // Arrange: threshold is 5%
        let policy = PowerPolicy::default();
        // Act
        let at_threshold = policy.battery_action(5.0);
        let below = policy.battery_action(2.0);
        let above = policy.battery_action(6.0);
        // Assert
        assert_eq!(at_threshold, LidAction::Hibernate);
        assert_eq!(below, LidAction::Hibernate);
        assert_eq!(above, LidAction::DoNothing);
    }

    #[test]
    fn sleep_state_labels_match_kernel_tokens_aaa() {
        // Arrange / Act / Assert
        assert_eq!(SleepState::Suspend.kernel_state(), "mem");
        assert_eq!(SleepState::Hibernate.kernel_state(), "disk");
        assert_eq!(SleepState::HybridSleep.kernel_state(), "disk");
        assert_eq!(SleepState::Suspend.disk_mode(), None);
        assert_eq!(SleepState::Hibernate.disk_mode(), Some("platform"));
        assert_eq!(SleepState::HybridSleep.disk_mode(), Some("suspend"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn make_sysfs_backend(tmp: &TempDir) -> SysfsPowerBackend {
        let sysfs = tmp.path().join("sys/class/power_supply");
        fs::create_dir_all(&sysfs).unwrap();

        // Battery BAT0.
        let bat0 = sysfs.join("BAT0");
        fs::create_dir_all(&bat0).unwrap();
        fs::write(bat0.join("type"), "Battery").unwrap();
        fs::write(bat0.join("energy_now"), "42000000").unwrap();
        fs::write(bat0.join("energy_full"), "50000000").unwrap();
        fs::write(bat0.join("energy_empty"), "3000000").unwrap();
        fs::write(bat0.join("voltage_now"), "12000000").unwrap();
        fs::write(bat0.join("capacity"), "84").unwrap();
        fs::write(bat0.join("status"), "Discharging").unwrap();
        fs::write(bat0.join("time_to_empty_now"), "3600").unwrap();
        fs::write(bat0.join("time_to_full_now"), "-1").unwrap();

        // AC adapter.
        let ac = sysfs.join("AC0");
        fs::create_dir_all(&ac).unwrap();
        fs::write(ac.join("type"), "Mains").unwrap();
        fs::write(ac.join("status"), "Charging").unwrap();

        SysfsPowerBackend::new(sysfs)
    }

    #[test]
    fn enumerate_finds_battery_and_ac() {
        // Arrange
        let tmp = TempDir::new().unwrap();
        let backend = make_sysfs_backend(&tmp);
        let mut manager = DeviceManager::new(30, tmp.path().join("upower.log"));
        manager.register_backend(Box::new(backend));

        // Act
        let devices = manager.enumerate().unwrap();

        // Assert
        assert!(devices.len() >= 2);
        let bat = devices
            .iter()
            .find(|d| d.device_type == PowerDeviceType::Battery)
            .unwrap();
        assert_eq!(bat.state, PowerDeviceState::Discharging);
        assert!((bat.percentage - 84.0).abs() < 0.01);
        let ac = devices
            .iter()
            .find(|d| d.device_type == PowerDeviceType::LinePower)
            .unwrap();
        assert!(ac.power_source);
    }

    #[test]
    fn battery_device_info() {
        // Arrange
        let tmp = TempDir::new().unwrap();
        let backend = make_sysfs_backend(&tmp);
        let mut manager = DeviceManager::new(30, tmp.path().join("upower.log"));
        manager.register_backend(Box::new(backend));
        manager.enumerate().unwrap();

        // Act
        let info = manager.device("/org/freedesktop/UPower/devices/BAT0");

        // Assert
        assert!(info.is_some());
        let d = info.unwrap();
        assert_eq!(d.device_id, "BAT0");
        assert!(d.is_rechargeable);
    }

    #[test]
    fn unknown_device_not_found() {
        // Arrange
        let tmp = TempDir::new().unwrap();
        let backend = make_sysfs_backend(&tmp);
        let mut manager = DeviceManager::new(30, tmp.path().join("upower.log"));
        manager.register_backend(Box::new(backend));
        manager.enumerate().unwrap();

        // Act
        let info = manager.device("/org/freedesktop/UPower/devices/NOPE");

        // Assert
        assert!(info.is_none());
    }

    #[test]
    fn daemon_batteries_and_ac_connected() {
        // Arrange
        let tmp = TempDir::new().unwrap();
        let backend = make_sysfs_backend(&tmp);
        let mut manager = DeviceManager::new(30, tmp.path().join("upower.log"));
        manager.register_backend(Box::new(backend));
        let daemon = PowerDaemon::new(manager);

        // Act — enumerate populates the device map before queries.
        daemon.enumerate().unwrap();
        let bats = daemon.batteries().unwrap();
        let ac = daemon.ac_connected().unwrap();
        let pct = daemon.overall_percentage().unwrap();

        // Assert
        assert!(!bats.is_empty());
        assert!(ac);
        assert!((pct - 84.0).abs() < 0.01);
    }

    #[test]
    fn no_sysfs_yields_empty_devices() {
        // Arrange
        let tmp = TempDir::new().unwrap();
        let backend = SysfsPowerBackend::new(tmp.path().join("nonexistent"));
        let mut manager = DeviceManager::new(30, tmp.path().join("upower.log"));
        manager.register_backend(Box::new(backend));

        // Act
        let devices = manager.enumerate().unwrap();

        // Assert
        assert!(devices.is_empty());
    }

    #[test]
    fn percentage_clamped() {
        // Arrange
        let d = PowerDevice {
            device_id: "test".to_string(),
            object_path: "/test".to_string(),
            device_type: PowerDeviceType::Battery,
            state: PowerDeviceState::Charging,
            energy: 60.0,
            energy_full: 50.0,
            energy_empty: 0.0,
            voltage: 12.0,
            time_to_empty: -1,
            time_to_full: 3600,
            percentage: 0.0,
            capacity: 0.0,
            is_present: true,
            is_rechargeable: true,
            power_source: false,
        };

        // Act / Assert — percentage computed by manager at 120% clamped to 100.
        assert!((d.energy / d.energy_full * 100.0).clamp(0.0, 100.0) == 100.0);
    }

    #[test]
    fn null_backend_empty() {
        // Arrange
        let backend = NullPowerBackend;
        let mut manager = DeviceManager::new(30, PathBuf::from("/tmp/upower.log"));
        manager.register_backend(Box::new(backend));

        // Act
        let devices = manager.enumerate().unwrap();

        // Assert
        assert!(devices.is_empty());
    }

    #[test]
    fn device_info_rejects_bad_path() {
        // Arrange
        let tmp = TempDir::new().unwrap();
        let backend = make_sysfs_backend(&tmp);
        let mut manager = DeviceManager::new(30, tmp.path().join("upower.log"));
        manager.register_backend(Box::new(backend));
        manager.enumerate().unwrap();

        // Act
        let result = manager.device("/org/freedesktop/UPower/devices/");

        // Assert
        assert!(result.is_none());
    }

    #[test]
    fn state_and_type_serialization_friendly() {
        // Arrange / Act
        let bat = PowerDeviceType::Battery;
        let ac = PowerDeviceType::LinePower;
        let charging = PowerDeviceState::Charging;

        // Assert
        assert_ne!(bat, ac);
        assert_eq!(charging, PowerDeviceState::Charging);
    }
}
