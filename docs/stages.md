# Stages

One stage at a time. A stage is closed only when the owner accepts it.

| Stage | Title | Done when | Status |
|---|---|---|---|
| 0 | Repository bootstrap | `cargo build --release` passes on Windows with an empty, window-less binary | done |
| 1 | Data layer and micro-benchmark | Benchmark numbers are in `docs/measurements/` with machine, Windows build and process count | done |
| 1b | Second benchmark run at 1 Hz | Busy and quiet results are in `docs/measurements/` | done |
| 2 | Two UI skeletons | Both build in release and sit idle without continuous repaint | not started |
| 3 | Measurement run | A results table for both skeletons is in `docs/measurements/` | not started |
| 4 | Decision gate | The owner has picked the UI stack | not started |

Versions quoted below are as found on 2026-12-02.

## Stage 0: repository bootstrap

- Repository uses the SHA-256 object format.
- `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, `.gitignore`, `README.md`, `rust-toolchain.toml` (stable).
- Cargo workspace: one library crate for the platform trait and Windows collector, one binary crate `rusttask`.
  Internal crate names are provisional; no second crates.io name was checked.
- Release profile: `opt-level = "s"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`.

## Stage 1: data layer and micro-benchmark

- Platform trait, shaped after the idea of taskman's `SystemCollector` (idea only, no code).
- Windows collector:
  - one `NtQuerySystemInformation(SystemProcessInformation)` per tick into a reused buffer;
  - rows keyed by (PID, CreateTime);
  - `SystemProcessorPerformanceInformation` for per-core CPU;
  - `GlobalMemoryStatusEx` / `K32GetPerformanceInfo` for RAM;
  - `GetIfTable2` for network;
  - `IOCTL_DISK_PERFORMANCE` for disk. Required handle access rights are unverified; test non-elevated.
- Every `unsafe` block has a safety comment; `unsafe_op_in_unsafe_fn` is denied.
- Benchmark with a hand-written harness (not criterion or divan, which do not report p99): about 300
  processes, release build, non-elevated. Compare (a) the NT call, (b) sysinfo trimmed to CPU and
  memory, (c) ToolHelp32 plus per-PID calls. Report min, p50, p99, max, sample count and process count
  per run, with at least 1,000 samples per variant, warm-up discarded and variants interleaved.
- Decision rule: if (b) is within noise of (a), report it. The owner then decides whether the hand-written
  layer stays.

## Stage 1b: second benchmark run

- A 1 Hz mode in the Stage 1 harness (an argument, not a new bench target). Four slots per round, 250 ms
  apart, order rotating: `nt`, `sysinfo`, `toolhelp`, and `full-tick` (one `WindowsCollector` doing
  processes, cores, memory, network and disks, with the split reported).
- 600 measured rounds after 30 warm-up rounds, one run each in a busy and a quiet condition. No
  `timeBeginPeriod`.
- No new dependencies and no change to the collector's public API.

## Stage 2: two UI skeletons on the same data layer

- Skeleton A: Slint 1.19.1, software renderer, winit backend.
- Skeleton B: egui / eframe 0.38.0 on glow, not wgpu.
- Each shows exactly: a 300-row sortable process table, one CPU and one RAM sparkline, a 1 Hz tick,
  always-on-top, manual edge snap, and the minimize behaviour in [decisions.md](decisions.md).
  Repaint on tick or input only.
- Not in the skeletons: search, end task, tabs, per-core, disk or network graphs. Those are v1 work after
  the stack decision.
- Check idle repaint with `repaint_causes` in egui and an equivalent check in Slint.
- Slint is used under its royalty-free licence. Add the Slint attribution badge to the README in the same
  change that adds Slint, and keep it while Slint is in the tree.
- Before relying on that licence, read `LICENSES/LicenseRef-Slint-Royalty-free-2.0.md` in the Slint 1.19.1
  crate source and report anything that differs from [decisions.md](decisions.md).

## Stage 3: measurement run

- Follow [measurements/README.md](measurements/README.md) on a Windows 11 test machine.
- States: visible, occluded, minimized.
- Headline numbers: private bytes, private working set, CPU-time delta over 10 minutes, binary size.
  Also handles, threads and wakeups (WPR, separate pass).
- One extra run on a second GPU vendor or in a Remote Desktop session.
- One extra visible-state run per toolkit with accessibility on (`accessibility` in Slint, `accesskit`
  in eframe).
- CPU floor for the skeletons: processes + cores + memory from the
  [Stage 1b split](measurements/2026-12-02-process-list-1hz.md), not the full tick. The skeletons do
  not sample network or disks.
- If Slint loses, or the result is close, its table is rebuilt by hand and re-measured before Stage 4,
  since the [v1 wishes](decisions.md) rule out `StandardTableView`.

## Stage 4: decision gate

- Present the results table and the trade-offs: footprint, CPU per tick at the test display scale, Slint
  attribution and keep-or-drop, renderer fallback option.
- The owner picks the stack. Work stops there.

## Not part of stages 0-4

v1 feature build, Linux backend, crates.io publish, autostart, installer.
