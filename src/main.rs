//! upower CLI — power device query interface for SigmaOS.

use sigmaos_upower::{self as so, CliOptions, PowerDaemon, PowerDeviceState};
use std::process::ExitCode;

const PROG: &str = "upower";

fn usage() -> &'static str {
    "Usage: upower [<option>…]\n\
     \n\
     Options:\n\
     \x20 --enumerate          list all power devices\n\
     \x20 --device-info <path> show detailed info for a power device\n\
     \x20 --dump               dump all device info\n\
     \x20 --monitor            monitor power events (polls once)\n\
     \x20 --version            show the version\n\
     \x20 --help               show this help message\n"
}

fn usage_error(msg: &str) -> i32 {
    eprintln!("{PROG}: error: {msg}");
    eprintln!();
    eprintln!("Use --help for help about power devices.");
    2
}

fn parse_args() -> Result<CliOptions, i32> {
    let mut opts = CliOptions::default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{}", usage());
                return Err(0);
            }
            "--version" => {
                println!("upower (SigmaOS) 0.1.0");
                return Err(0);
            }
            "--enumerate" => opts.enumerate = true,
            "--device-info" => {
                i += 1;
                let p = args
                    .get(i)
                    .cloned()
                    .ok_or_else(|| usage_error("--device-info takes a device path"))?;
                opts.device_info = Some(p);
            }
            "--dump" => opts.dump = true,
            "--monitor" => opts.monitor = true,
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

fn main() -> ExitCode {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(code) => return ExitCode::from(code as u8),
    };

    let mut manager = so::DeviceManager::new(30, Default::default());
    manager.register_backend(Box::new(so::SysfsPowerBackend::new(
        std::path::PathBuf::from("/sys/class/power_supply"),
    )));
    let daemon = PowerDaemon::new(manager);

    if opts.version {
        println!("upower (SigmaOS) 0.1.0");
        return ExitCode::SUCCESS;
    }

    if opts.enumerate {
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

    if opts.dump {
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

    if let Some(path) = &opts.device_info {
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

    if opts.monitor {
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
