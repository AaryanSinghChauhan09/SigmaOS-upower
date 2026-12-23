# SigmaOS-upower — Status, Connections & AI Agent Rules

> **Last Inspected:** 2026-12-20 · **License:** `GPL-3.0-or-later` · **Maturity:** `Implemented`

## 1. Current Working Status

- **Description:** Power management daemon for SigmaOS — battery, power source, and device power monitoring
- **Category / Domain:** `system` (OS services & device integration)
- **Primary Language:** `Rust` · **Source Files:** 2 (~748 non-empty LOC) · **Dedicated Test Files:** 0
- **Rust Safety Guard (`#![forbid(unsafe_code)]`):** Yes

## 2. Connections

- **Provides:** upower, sigmaos-upower
- **Depends On:** None declared

## 3. AI Agent Rules & Competitor Parity

- Read `.agents/skills/sigmaos-upower-maintenance/SKILL.md` before making changes.
- **Comparable Open-Source OS Benchmarks:** see domain rules in the repository skill (distro daemon/service conventions).
- Follow SigmaOS engineering standards: no stubs, SigmaOS identity only, single `main` branch, zero hardcoded secrets, AAA + FIRST tests.

## 4. Debian-Edition Readiness

- [ ] Power-device telemetry feeds the Debian-edition `sigmaos-doctor`
      health checks (laptop lid/suspend resume).
- [ ] Runs inside live-build chroot and `sbuild` schroot without
      hardcoded host sysfs paths.

<!-- sigmaos-whats-next:begin -->

## What's next

- **Declared maturity:** `Implemented`
- **Next milestone:** udev integration + suspend/hibernate hooks
- **Test evidence:** cargo test
- Declared next milestone: udev integration + suspend/hibernate hooks
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

<!-- sigmaos-whats-next:end -->
