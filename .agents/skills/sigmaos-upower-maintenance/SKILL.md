---
name: sigmaos-upower-maintenance
description: "Maintain SigmaOS-upower (system): upower-compatible power management daemon — power_supply enumeration, device state machine, sysfs backends"
---

# SigmaOS-upower Maintenance & Parity Skill

Use this skill whenever modifying `SigmaOS-upower` code, manifests, tests, or documentation.

## 1. Current Component Status (Observed)

- **Component:** `SigmaOS-upower` · **Version:** `0.1.0` · **Category:** `system` · **Maturity:** `Implemented`
- **Primary Language:** `Rust` · **Source Files:** 2 (~748 non-empty LOC) · **Dedicated Test Files:** 0 (`tests/` absent — unit tests live in `src/`)
- **Rust Safety Guard (`#![forbid(unsafe_code)]`):** Yes
- **Provides:** `upower`, `sigmaos-upower`
- **Depends On:** None declared
- **Test Evidence:** `cargo test` per COMPONENT.toml
- **Next Milestone:** udev integration + suspend/hibernate hooks

## 2. Source of Truth

- `COMPONENT.toml`: component contract (`provides`, `depends_on`), version, and maturity.
- `AGENTS.md` & `wiki/`: current working status, connections, and dated roadmap.
- `tools-sigmaos.sh`: fleet interconnect hook.
- Key source files: `src/lib.rs` (device model, backends, manager), `src/main.rs` (CLI/monitor loop)

## 3. Domain Rules & Open-Source OS Parity (Power Management, upower conventions)

- **Competitor Parity Benchmarks (Internal Reference Only):** upower/D-Bus power daemon, TLP/power-profiles-daemon device enumeration, FreeBSD `apm`/`powerd` conventions, sysfs `power_supply` ABI.
- **SigmaOS Core Mandates:**
  - **No Demo & No Stub:** ship real, tested code; never leave `todo!()` or dummy outputs.
  - **SigmaOS Identity Only:** never leak upstream/external project names into shipped code, comments, or UI. Maintain `GPL-3.0-or-later`.
  - **SOLID, GRASP & Systems Discipline:** Single Responsibility, Interface Segregation, Separation of Mechanism & Policy, Fail-Fast, Secure Defaults, DRY/KISS/YAGNI.
  - **Git & Security Hygiene:** single `main` branch (feature branches only for isolated tests, merged after passing), zero hardcoded secrets, no stale tags/releases.
- **Domain-Specific Rules:**
  - **Trait composition is the contract:** new device sources implement `PowerBackend`; new device kinds extend `PowerDevice` — never bypass `DeviceManager`.
  - **State machine integrity:** `Unknown/Charging/Discharging/Empty/FullyCharged/PendingCharge/PendingDischarge` transitions must be explicit and tested; never fabricate states for absent devices — report `is_present = false`.
  - **sysfs is the source of truth:** read `/sys/class/power_supply/*` attributes (`energy_now`, `energy_full`, `status`, `capacity`, `time_to_empty`); reject invalid paths fail-fast.
  - **Polling discipline:** configurable interval (default 30s); no busy-loop, no unbounded threads; `Arc<Mutex<>>` shared state stays minimal and deadlock-free.
  - **CLI contract:** `--enumerate`, `--device-info <path>`, `--dump`, `--monitor`, `--version` — keep flags truthful with `AGENTS.md`.
  - Keep library logic (`src/lib.rs`) decoupled from CLI parsing (`src/main.rs`); test AAA + FIRST including malformed sysfs fixtures.

## 4. Known Gaps & Competitor Parity Checklist

- [ ] Add `tests/` integration tests with synthetic sysfs fixtures covering all device states and transitions.
- [ ] udev integration (next milestone): react to `power_supply` add/remove/change uevents instead of pure polling where appropriate.
- [ ] Suspend/hibernate hooks: integrate with logind/systemd suspend.target signals.
- [ ] Keep `README.md`, `STATUS.md`, `AGENTS.md`, and `wiki/` aligned with implemented flags only.

## 5. Mandatory Verification Gate

Run these checks before committing or marking any change done (never report a check as passing unless run on the final tree):

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

When `[contract]` (`provides` or `depends_on`) changes, also run `make verify` in `SigmaOS`.
