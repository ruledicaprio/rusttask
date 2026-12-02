# rusttask

A lean task manager for Windows 11, written in Rust.

**Status: pre-measurement.** The data layer exists and its process-list refresh
has been [benchmarked](docs/measurements/2026-12-02-process-list.md). Two UI
[skeletons](docs/measurements/2026-12-03-stage-2-skeletons.md) exist for comparison.
No footprint figure has been measured, and the UI stack is not chosen.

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
| `crates/skeleton-slint` | Stage 2 UI skeleton: Slint, software renderer |
| `crates/skeleton-egui` | Stage 2 UI skeleton: egui on OpenGL |
| `CLAUDE.md` | Fixed scope, working loop and rules |
| `docs/` | [Plan](docs/plan.md), [stages](docs/stages.md), [decisions](docs/decisions.md), [unverified claims](docs/unverified.md), [measurements](docs/measurements/README.md) |

## Made with Slint

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)

`crates/skeleton-slint` uses [Slint](https://slint.dev) under the Slint Royalty-free license 2.0. The
`MIT OR Apache-2.0` licence below covers this repository's own code only: anyone who distributes a
build that includes Slint has to meet Slint's licence terms.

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
