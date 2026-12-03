# Project state: resume here

Snapshot of 2026-12-03, written to be read with no other context. Rules and scope are in
[CLAUDE.md](../CLAUDE.md); read it first.

## Where it stands

- **Code:** `main` at `514e9f3`. This file is committed on top of it, with documentation changes only.
  `main` is the only branch. The repository uses the SHA-256 object format.
- **UI stack:** not chosen. Two skeletons exist to be measured. No footprint has been measured yet.

| Stage | Title | Status |
|---|---|---|
| 0 | Repository bootstrap | done |
| 1 | Data layer and micro-benchmark | done |
| 1b | Second benchmark run at 1 Hz | done |
| 2 | Two UI skeletons | done, accepted 2026-12-03 |
| 3 | Measurement run | **next, not started** |
| 4 | Decision gate | not started |

Done-criteria and details: [stages.md](stages.md).

## Next step: Stage 3

Read the Stage 3 section of [stages.md](stages.md) and the
[measurement protocol](measurements/README.md). Create branch `stage-3-measurement` from `main`.
Then, in this order:

1. **Agree the run plan with the owner before running anything.** As written, the protocol asks for at
   least 5 runs per state per build with a 10-minute CPU window: 2 builds x 3 states x 5 runs x 10 min
   is 5 hours before warm-up and settling. The owner also has to leave the machine alone and to say
   which machine is used, and which second GPU vendor or Remote Desktop session is available.
2. **Write the measurement script** and keep it in the repository. The scripts used for earlier checks
   were temporary and are not in it. Counter names are localized: resolve them on the test machine.
3. **Ask before enabling accessibility** for the two extra runs: `accessibility` adds 6 crates to the
   Slint tree and `accesskit` 14 to egui's.
4. Build release at `main`, record binary sizes, run, and put the results table in `docs/measurements/`.

To know before measuring:

- States: visible, occluded, minimized. Headline numbers: private bytes, private working set, CPU-time
  delta over 10 minutes, binary size; also handles, threads, wakeups (WPR, needs administrator).
- **CPU floor** for the skeletons is processes + cores + memory, not the full tick. From the Stage 1b
  per-part p50 cycles (derived, a sum of medians): about 0.19 % of one core busy, 0.11 % quiet.
- If Slint loses or the result is close, rebuild its table by hand and re-measure before Stage 4.
- The one-off `EmptyWorkingSet` after minimize, to be measured with and without, is **not implemented**
  in either skeleton.
- Start the skeletons without `--frames` for measurement runs; the flag adds a reporting thread.

## What exists

| Path | Content |
|---|---|
| `crates/rusttask-platform` | Collector (processes, cores, memory, network, disks), window glue (edge snap, minimize events, paint count), all FFI |
| `crates/rusttask` | The app binary: still empty, links no UI toolkit |
| `crates/skeleton-slint`, `crates/skeleton-egui` | Stage 2 skeletons |
| `crates/skeleton-shared/shared.rs` | Logic both skeletons include with `#[path]` |

```
cargo build --release
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo bench -p rusttask-platform --bench process_list
cargo bench -p rusttask-platform --bench process_list -- --1hz
target\release\skeleton-egui.exe --frames
target\release\skeleton-slint.exe --frames
```

`--frames` prints counts to stdout every 10 s; redirect it, as the skeletons have no console. At this
snapshot: 11 tests pass, formatting and clippy are clean.

## Headline measurements

**Process-list refresh**, back to back, 267-268 processes, p50
([results](measurements/2026-12-02-process-list.md)):

| Own NT collector | sysinfo | ToolHelp32 |
|---|---|---|
| 1.75-1.77 ms | 8.89-8.95 ms | 7.29-7.33 ms |

**Full data tick at 1 Hz**, p50 CPU time
([results](measurements/2026-12-02-process-list-1hz.md)):

| | busy (257 processes) | quiet (171 processes) |
|---|---|---|
| CPU time per tick | 2857 us | 2011 us |
| Share of one core | 0.286 % (mean 0.288 %) | 0.201 % (mean 0.200 %) |

`GetIfTable2` (network) is 32-42 % of that tick.

**Skeletons** ([checks](measurements/2026-12-03-stage-2-skeletons.md)), no footprint:

| | Slint | egui |
|---|---|---|
| Paints per minute, visible and idle | 60, 60, 69 (see file) | 60, 60, 60 |
| Paints while minimized | 0 | 0 |
| Binary, at `514e9f3` | 8,141,824 bytes | 3,478,528 bytes |

The full frame count ran before Slint's restore tick was moved to the event loop (`81895ce`); minimize
and restore were rechecked after it with a short run. Mouse-drag snap and minimize/restore were tried
by hand before acceptance; no figures were recorded. Weigh the
[known asymmetries](measurements/2026-12-03-stage-2-skeletons.md#known-asymmetries-between-the-builds)
before comparing the two.

## Dependencies

Every new one needs the owner's approval first. Pinned with `=`, default features off. Features and
licences: [decisions.md](decisions.md#dependencies).

| Crate | Version | Used by |
|---|---|---|
| `windows-sys` | 0.101.0 | platform (app, plus ToolHelp and Threading for tests and benchmark) |
| `sysinfo` | 0.40.5 | benchmark comparator only, never in the app |
| `slint` | 1.19.1 | `skeleton-slint`; royalty-free licence, badge in the README |
| `eframe` / `egui` | 0.38.0 | `skeleton-egui` |
| `raw-window-handle` | 0.6.2 | both skeletons |

The `windows-sys` layout of the process structure is truncated; the full one is transcribed from phnt
and credited in `NOTICE`.

## Decisions

All in [decisions.md](decisions.md):

- [Owner decisions](decisions.md#owner-decisions): name, licence, window behaviour, scope of hide and
  restore, autostart, dependency licences, Slint, the hand-written data layer stays.
- [Dependencies](decisions.md#dependencies)
- [Stage 2 skeletons](decisions.md#stage-2-skeletons): frame, font, layout, accessibility, rows,
  minimized behaviour, memory column, CPU %.
- [Slint licence](decisions.md#slint-licence)
- [v1 wishes](decisions.md#v1-wishes): notes only, nothing scheduled. **Guiding line: as simple and
  lightweight as possible.**
- [Review corrections](decisions.md#review-corrections) and
  [borrowed code and tooling](decisions.md#borrowed-code-and-tooling)

## Open questions

- v1: while minimized, stop sampling or keep a low-rate sampler?
- Is running without elevation acceptable if protected processes lack details and cannot be ended?
- Which machine do the Stage 3 measurements run on?
- v1: what to do about the `GetIfTable2` cost.
- v1 wishes: which ones enter the scope, and what "stacking" several selected processes means.
- Unconfirmed technical claims: [unverified.md](unverified.md).

## Toolchain and test machine

- rustc and cargo 1.100.1 (stable, `x86_64-pc-windows-msvc`). Release profile: `opt-level = "s"`, fat
  LTO, 1 codegen unit, `panic = "abort"`, stripped.
- Intel Core i5-4570 (4 cores), 16 GB RAM, Windows 11 Pro 25H2 build 26200.9974, 1920 x 1080 at 100 %,
  High performance power plan, not elevated. Refresh rate not recorded.

## Traps seen

- The build machine wraps `rustc` in `sccache`. From a very deep folder, building Slint fails because
  the command line exceeds the Windows limit; at normal repository depth it builds.
- One release build failed once in `skrifa` and `harfrust` and succeeded on retry; the cause was not
  captured. If a script depends on a fresh binary, check that the build succeeded.
- Edge snap distance is 16 physical pixels, not scaled for display DPI.
- The Slint software renderer draws no `Path` without a feature that is not approved.
