# AGENTS.md — SigmaOS-upower

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Single `main` branch; feature branches only for work needing tests.
- Tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.

## Component notes

- `upower`-compatible power management daemon: enumerates power devices
  (batteries, AC adapters, UPS, keyboards, mice), reports energy, state
  (charging/discharging/empty/fully-charged), percentage, time-to-empty,
  time-to-full, and power source transitions.
- Power device abstraction: `PowerDevice` trait with `device_id`, `type`,
  `state`, `energy`, `energy_full`, `energy_empty`, `voltage`, `time_to_empty`,
  `time_to_full`, `percentage`, `capacity`, `is_present`, `is_rechargeable`.
- Device types: `LinePower`, `Battery`, `Ups`, `Keyboard`, `Mouse`, `Tablet`, `Phone`.
- Device states: `Unknown`, `Charging`, `Discharging`, `Empty`, `FullyCharged`, `PendingCharge`, `PendingDischarge`.
- Polling-based device monitoring with configurable interval (default 30s).
- Fail-fast: invalid sysfs/class/power_supply paths rejected; missing devices
  reported as absent rather than fabricated.
- CLI: `--enumerate`, `--device-info <path>`, `--dump`, `--monitor`, `--version`.
- Logging: all operations logged to `/var/log/sigmaos/upower.log`.
- Safe concurrency: device enumeration wrapped in `Arc<Mutex<>>` for shared
  access across monitor and CLI threads.

## Repository Skill

- Read `.agents/skills/sigmaos-upower-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.
