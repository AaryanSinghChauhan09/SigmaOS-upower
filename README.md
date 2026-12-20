# SigmaOS-upower

Power management daemon for SigmaOS — battery, power source, and device power monitoring.

## Overview

`SigmaOS-upower` is a SigmaOS component repository. It provides an
`upower`-compatible power management daemon: enumerates power devices,
reports energy, state, percentage, time-to-empty, time-to-full, and power
source transitions.

It follows the fleet-wide engineering principles: single responsibility,
fail-fast errors, secure defaults, AAA-tested code, and SigmaOS identity only.

## Build

```sh
cargo build --release
```

## Usage

```sh
# List all power devices
upower --enumerate

# Show detailed info for a device
upower --device-info /org/freedesktop/UPower/devices/battery_BAT0

# Dump all device info
upower --dump

# Monitor power events
upower --monitor
```

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
- [SigmaOS-power-manager](https://github.com/AaryanSinghChauhan09/SigmaOS-power-manager) — power management policies
