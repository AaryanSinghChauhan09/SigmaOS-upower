# SigmaOS-upower

Power device monitoring for SigmaOS — enumerates batteries, AC
adapters, UPS, and HID power devices and reports charge state,
percentage, energy, and time estimates.

- **Category:** System
- **Language:** Rust

## Model

`PowerDeviceTrait` objects are composed into `DeviceManager`; backends
compose via `PowerBackend`. Device types: `LinePower`, `Battery`,
`Ups`, `Keyboard`, `Mouse`, `Tablet`, `Phone`. States:
`Unknown`, `Charging`, `Discharging`, `Empty`, `FullyCharged`,
`PendingCharge`, `PendingDischarge`. Devices report `energy`,
`energy_full`, `energy_empty`, `voltage`, `time_to_empty`,
`time_to_full`, `percentage`, `capacity`, `is_present`,
`is_rechargeable` — backed by `/sys/class/power_supply` where present;
invalid sysfs paths are rejected and absent devices reported absent
rather than fabricated. Operations log to
`/var/log/sigmaos/upower.log`.

## CLI

```
upower --enumerate               # list power devices
upower --device-info <path>      # detailed info for one device
upower --dump                    # dump all device info
upower --monitor                 # poll power events once
upower --version / --help
```

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

Part of the SigmaOS multi-repository component ecosystem.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector & registry
- [SigmaOS-powertop](https://github.com/AaryanSinghChauhan09/SigmaOS-powertop) — power diagnostics
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers
