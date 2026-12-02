# rusttask

A lean task manager for Windows 11, written in Rust.

**Status: pre-measurement.** The data layer exists and its process-list refresh
has been [benchmarked](docs/measurements/2026-12-02-process-list.md). There is no
UI yet, no footprint figure has been measured, and the UI stack is not chosen.

## Scope (v1)

- Windows 11 x86_64 only. The platform layer stays swappable for a later Linux port.
- Resident from logon. Working set and private bytes matter as much as CPU.
- Autostart at user logon via the HKCU Run key, built after the UI stack is chosen.
- A basic window with always-on-top and latch-to-screen-edge.
- **Processes tab:** sortable table, search, end task.
- **Performance tab:** CPU (including per-core), RAM, disk and network graphs.

Not in scope: Services, Startup, Users, GPU, cloud features, telemetry.

## Layout

| Path | Content |
|---|---|
| `crates/rusttask-platform` | Library: platform trait and Windows collector |
| `crates/rusttask` | Binary |
| `CLAUDE.md` | Fixed scope, working loop and rules |
| `docs/` | [Plan](docs/plan.md), [stages](docs/stages.md), [decisions](docs/decisions.md), [unverified claims](docs/unverified.md), [measurements](docs/measurements/README.md) |

## Build

```
cargo build --release
```

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
