# SigmaOS-upower — Development Plan

> **Last Updated:** 2027-01-02 · **Domain:** Init System & Service Supervision · **Maturity:** `Implemented`

## 1. Current State & Contract

- **Description:** Power management daemon for SigmaOS — battery, power source, device power monitoring, suspend/hibernate/hybrid-sleep hooks, lid-close and critical-battery policy
- **Language / Scope:** `Rust` (2 source files, 1298 non-empty LOC, 0 test files)
- **Provides:** `upower`, `sigmaos-upower`, `suspend`, `hibernate`, `hybrid-sleep`, `power-policy`, `sleep-controller`
- **Depends On:** None declared
- **Test Evidence:** cargo test: 23 tests pass (9 original battery/AC/daemon + 14 new sleep_tests: SleepController check_support/request_sleep/available_states/mem_sleep_mode + PowerPolicy lid_action/battery_action/defaults); fmt/clippy clean; --sleep/--check-sleep/--available-sleep-states/--policy CLI flags added

## 2. Open-Source OS Parity Benchmarks

External distributions are referenced strictly as engineering benchmarks; shipped `SigmaOS-upower` code and docs remain 100% SigmaOS-branded (`GPL-3.0-or-later`).

- **Fleet Domain Benchmarks:** Devuan init-freedom, systemd unit/socket activation, OpenRC dependency graphs, runit/s6 lightweight supervision, FreeBSD rc.d.
- **Debian / Stable Baseline:** Debian `systemd` / `sysvinit` / Devuan `openrc`/`runit` unit separation and `policy-rc.d` discipline
- **Cross-Distro Inspiration:** Linux Mint desktop session service readiness, non-blocking startup, and clear service diagnostics
- **Domain Engineering Rule:** Keep unit mechanism separate from policy; avoid PID-1 lock-in and test cyclic dependency rejection.

## 3. Phased Development Roadmap

### Phase 1 — Active Milestone
- udev KOBJECT_UEVENT integration for real-time lid/AC-change events; logind inhibitor lock before sleep transition

### Phase 2 — Open-Source OS Parity & Hardening
- Ensure unit/service lifecycle transitions are covered by isolated AAA tests.
- Verify dependency ordering and cyclic-graph rejection tests pass.
- Document swappable init integration in `STATUS.md` and `wiki/`.

### Phase 3 — Fleet Integration & Release Readiness
- Keep `COMPONENT.toml` (`provides`/`depends_on`) and `tools-sigmaos.sh` synced with `SigmaOS/COMPONENTS.toml`.
- Maintain AAA + FIRST unit and `tests/` CLI integration tests (including deterministic failure-path tests).
- Sync `STATUS.md`, `CHANGELOG.md`, and `wiki/` to `origin/main` and `<repo>.wiki.git`.

## 4. Verification Gate

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

## 5. See Also

- [Home](Home.md)
- [README](../README.md) · [STATUS](../STATUS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [Future Plan: Linux & BSD Parity](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki/Future-Plan-Linux-and-BSD-Parity)
- [Competitor Parity & Gap Matrix](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki/Competitor-Parity-And-Gap-Matrix)
