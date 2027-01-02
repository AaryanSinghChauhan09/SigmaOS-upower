#![forbid(unsafe_code)]

//! upower CLI — power device query interface for SigmaOS.

use sigmaos_upower::{
    self as so, CliOptions, LidAction, PowerDaemon, PowerDeviceState, PowerPolicy, SleepController,
    SleepState, SleepSupport,
};
use std::process::ExitCode;

const PROG: &str = "upower";
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() -> &'static str {
    "Usage: upower [<option>…]\n\
     \n\
     Options:\n\
     \x20 --enumerate               list all power devices\n\
     \x20 --device-info <path>      show detailed info for a power device\n\
     \x20 --dump                    dump all device info\n\
     \x20 --monitor                 monitor power events (polls once)\n\
     \x20 --sleep <state>           request system sleep (suspend|hibernate|hybrid-sleep)\n\
     \x20 --check-sleep <state>     check whether the sleep state is supported\n\
     \x20 --available-sleep-states  list available sleep states\n\
     \x20 --policy                  show the active power policy\n\
     \x20 --version                 show the version\n\
     \x20 --help                    show this help message\n"
}

/// All CLI options, including the new sleep/policy options.
#[derive(Debug, Default)]
struct Opts {
    base: CliOptions,
    sleep: Option<SleepState>,
    check_sleep: Option<SleepState>,
    available_sleep_states: bool,
    show_policy: bool,
}

fn usage_error(msg: &str) -> i32 {
    eprintln!("{PROG}: error: {msg}");
    eprintln!();
    eprintln!("Use --help for help about power devices.");
    2
}

fn parse_sleep_state(s: &str) -> Result<SleepState, i32> {
    match s {
        "suspend" => Ok(SleepState::Suspend),
        "hibernate" => Ok(SleepState::Hibernate),
        "hybrid-sleep" => Ok(SleepState::HybridSleep),
        other => Err(usage_error(&format!(
            "unknown sleep state '{}'; expected suspend, hibernate, or hybrid-sleep",
            other
        ))),
    }
}

fn parse_args() -> Result<Opts, i32> {
    let mut opts = Opts::default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{}", usage());
                return Err(0);
            }
            "--version" | "-V" => {
                println!("upower (SigmaOS) {VERSION}");
                return Err(0);
            }
            "--enumerate" => opts.base.enumerate = true,
            "--device-info" => {
                i += 1;
                let p = args
                    .get(i)
                    .cloned()
                    .ok_or_else(|| usage_error("--device-info takes a device path"))?;
                opts.base.device_info = Some(p);
            }
            "--dump" => opts.base.dump = true,
            "--monitor" => opts.base.monitor = true,
            "--sleep" => {
                i += 1;
                let state_str = args
                    .get(i)
                    .ok_or_else(|| usage_error("--sleep requires a state argument"))?;
                opts.sleep = Some(parse_sleep_state(state_str)?);
            }
            "--check-sleep" => {
                i += 1;
                let state_str = args
                    .get(i)
                    .ok_or_else(|| usage_error("--check-sleep requires a state argument"))?;
                opts.check_sleep = Some(parse_sleep_state(state_str)?);
            }
            "--available-sleep-states" => opts.available_sleep_states = true,
            "--policy" => opts.show_policy = true,
            s if s.starts_with('-') => return Err(usage_error(&format!("unknown option {s}"))),
            _ => return Err(usage_error("unexpected positional argument")),
        }
        i += 1;
    }
    Ok(opts)
}

fn device_type_str(t: so::PowerDeviceType) -> &'static str {
    match t {
        so::PowerDeviceType::LinePower => "line-power",
        so::PowerDeviceType::Battery => "battery",
        so::PowerDeviceType::Ups => "ups",
        so::PowerDeviceType::Keyboard => "keyboard",
        so::PowerDeviceType::Mouse => "mouse",
        so::PowerDeviceType::Tablet => "tablet",
        so::PowerDeviceType::Phone => "phone",
        so::PowerDeviceType::Unknown => "unknown",
    }
}

fn device_state_str(s: PowerDeviceState) -> &'static str {
    match s {
        PowerDeviceState::Charging => "charging",
        PowerDeviceState::Discharging => "discharging",
        PowerDeviceState::Empty => "empty",
        PowerDeviceState::FullyCharged => "fully-charged",
        PowerDeviceState::PendingCharge => "pending-charge",
        PowerDeviceState::PendingDischarge => "pending-discharge",
        PowerDeviceState::Unknown => "unknown",
    }
}

fn lid_action_str(a: LidAction) -> &'static str {
    match a {
        LidAction::DoNothing => "do-nothing",
        LidAction::Suspend => "suspend",
        LidAction::Hibernate => "hibernate",
        LidAction::HybridSleep => "hybrid-sleep",
        LidAction::PowerOff => "power-off",
    }
}

fn main() -> ExitCode {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(code) => return ExitCode::from(code as u8),
    };

    let ctrl = SleepController::new();

    // ── Sleep-related options (no device daemon needed) ───────────────────

    if opts.available_sleep_states {
        let states = ctrl.available_states();
        if states.is_empty() {
            println!("(none)");
        } else {
            println!("{}", states.join(" "));
        }
        return ExitCode::SUCCESS;
    }

    if let Some(target) = opts.check_sleep {
        match ctrl.check_support(target) {
            SleepSupport::Supported => {
                println!("supported: {}", target.label());
                return ExitCode::SUCCESS;
            }
            SleepSupport::Unsupported(reason) => {
                println!("not-supported: {reason}");
                return ExitCode::from(1);
            }
            SleepSupport::Unknown(reason) => {
                eprintln!("{PROG}: error: {reason}");
                return ExitCode::from(1);
            }
        }
    }

    if let Some(target) = opts.sleep {
        match ctrl.request_sleep(target) {
            Ok(()) => {
                // The write to /sys/power/state returned — system woke (or dry-run).
                println!("sleep transition complete: {}", target.label());
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("{PROG}: error: {e}");
                return ExitCode::from(1);
            }
        }
    }

    // ── Policy display ────────────────────────────────────────────────────

    if opts.show_policy {
        let policy = PowerPolicy::default();
        println!(
            "lid-close-on-ac:       {}",
            lid_action_str(policy.lid_close_on_ac)
        );
        println!(
            "lid-close-on-battery:  {}",
            lid_action_str(policy.lid_close_on_battery)
        );
        println!(
            "critical-battery-pct:  {}%",
            policy.critical_battery_threshold
        );
        println!(
            "critical-battery-action: {}",
            lid_action_str(policy.critical_battery_action)
        );
        return ExitCode::SUCCESS;
    }

    // ── Device-manager options ────────────────────────────────────────────

    let mut manager = so::DeviceManager::new(30, Default::default());
    manager.register_backend(Box::new(so::SysfsPowerBackend::new(
        std::path::PathBuf::from("/sys/class/power_supply"),
    )));
    let daemon = PowerDaemon::new(manager);

    if opts.base.enumerate {
        match daemon.enumerate() {
            Ok(devs) => {
                for d in &devs {
                    println!(
                        "{} {} {} {}%",
                        d.object_path,
                        device_type_str(d.device_type),
                        device_state_str(d.state),
                        d.percentage as u32
                    );
                }
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("{PROG}: error: {e}");
                return ExitCode::from(2);
            }
        }
    }

    if opts.base.dump {
        match daemon.enumerate() {
            Ok(devs) => {
                for d in &devs {
                    println!("Device: {}", d.object_path);
                    println!("  type: {}", device_type_str(d.device_type));
                    println!("  state: {}", device_state_str(d.state));
                    println!("  energy: {:.2} Wh", d.energy / 1_000_000.0);
                    println!("  energy-full: {:.2} Wh", d.energy_full / 1_000_000.0);
                    println!("  voltage: {:.2} V", d.voltage / 1_000_000.0);
                    println!("  percentage: {:.1}%", d.percentage);
                    println!("  capacity: {:.1}%", d.capacity);
                    println!("  present: {}", d.is_present);
                    println!("  rechargeable: {}", d.is_rechargeable);
                    println!("  power-source: {}", d.power_source);
                    if d.time_to_empty >= 0 {
                        println!("  time-to-empty: {}s", d.time_to_empty);
                    }
                    if d.time_to_full >= 0 {
                        println!("  time-to-full: {}s", d.time_to_full);
                    }
                    println!();
                }
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("{PROG}: error: {e}");
                return ExitCode::from(2);
            }
        }
    }

    if let Some(path) = &opts.base.device_info {
        match daemon.device_info(path) {
            Ok(d) => {
                println!("Device: {}", d.object_path);
                println!("  type: {}", device_type_str(d.device_type));
                println!("  state: {}", device_state_str(d.state));
                println!("  percentage: {:.1}%", d.percentage);
                println!("  capacity: {:.1}%", d.capacity);
                println!("  present: {}", d.is_present);
                println!("  rechargeable: {}", d.is_rechargeable);
                println!("  power-source: {}", d.power_source);
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("{PROG}: error: {e}");
                return ExitCode::from(2);
            }
        }
    }

    if opts.base.monitor {
        match daemon.poll() {
            Ok(devs) => {
                println!("Power devices poll complete: {} devices", devs.len());
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("{PROG}: error: {e}");
                return ExitCode::from(2);
            }
        }
    }

    eprintln!("{PROG}: error: no option specified");
    eprintln!();
    eprintln!("{}", usage());
    ExitCode::from(2)
}
