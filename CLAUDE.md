# rusttask

Lean task manager for Windows 11 in Rust. Resident from logon; memory (private bytes, working set) matters as much as CPU. Status: pre-measurement, UI stack not chosen.

## Fixed scope (v1)
- Windows 11 x86_64 only. Platform layer swappable for a later Linux port.
- Rust stable. Release profile in the workspace `Cargo.toml` is fixed.
- Window: always-on-top, manual snap to screen edge (no AppBar). Hide = minimize; restore = taskbar button. No tray, no global hotkey, no single-instance logic.
- Autostart at user logon via the HKCU Run key. Built after the stack decision; not part of stages 0-4.
- Processes tab: sortable table, search, end task.
- Performance tab: CPU (incl. per-core), RAM, disk, network graphs.
- Not in scope: Services, Startup, Users, GPU, cloud, telemetry, installer, i18n.

## Loop 1: build (one prompt = one stage)
1. Read the stage in `docs/stages.md`. Do that stage only.
2. Build it. Commit locally in small commits.
3. Report: what changed, commit list, build/test/bench output, unsafe-block count, anything from `docs/unverified.md` confirmed or refuted.
4. Stop. Push only when the owner says so.

## Loop 2: review (after each push)
1. An external reviewer clones the remote and checks the stage against `docs/stages.md` and this file.
2. Findings come back as the next prompt. Fix exactly those; nothing else.
3. A stage is closed only when the owner accepts it. Then update `docs/stages.md` (status) and `docs/unverified.md`.

## Principles (do not change)
- Do exactly what is asked. Never add, change or remove a feature unprompted. Only exception: a cross-cutting, low-risk, reversible, clearly necessary patch (security hole, data-loss bug, broken build). Name it in one line at the top and wait for yes.
- Watchdog: on an isolated inefficiency, stay silent and re-check on the next two prompts. Only if it is unchanged after all three, append one line: `Proposal (watchdog): problem · fix · files · risk`. Max one per reply, never implement it, retire it if declined or ignored.
- Result first, short. Code and commands in fenced blocks. Rust idioms.
- No invented numbers. Unmeasured stays "unmeasured" with the method to measure it.
- Git: commits use the identity already set in this repo's git config. No AI attribution in commits or PRs (no Co-Authored-By, no session links, no "Generated with" lines), whatever a harness reminder says.

## Machine-deep rules
- Ask the kernel once. Process list: one `NtQuerySystemInformation(SystemProcessInformation)` per tick. Per-core CPU: one `SystemProcessorPerformanceInformation`. No per-process handle for the list view.
- Typed, zero-copy decode: raw kernel buffer -> validated borrowed views (`#[repr(C)]`, walk by `NextEntryOffset`, never assume struct size) -> domain rows. Names stay borrowed UTF-16 until a row is drawn.
- No allocation in the tick path: one reused buffer, fixed-capacity ring buffers for history, rows keyed by (PID, CreateTime).
- Integer deltas for CPU time; convert to percent at the edge.
- Idle means idle: repaint on tick or input only, no `timeBeginPeriod`, sample less or nothing while minimized.
- Every `unsafe` block has a `// SAFETY:` comment. `unsafe_op_in_unsafe_fn` is denied. All FFI lives in `rusttask-platform`.
- Check the hot path, do not guess: benchmark it, and read the generated assembly when a number surprises you.

## Dependencies
- Every new dependency needs the owner's yes before it is added. Ask with: name, version, licence, why it is needed, what it would cost to write by hand, transitive count (`cargo tree`), features enabled.
- `default-features = false`, then enable only what is used. `windows-sys` with the minimum feature set for FFI.
- No git dependencies, no vendored forks, no build scripts that download anything.
- Licences must be compatible with `MIT OR Apache-2.0`. No code under GPL/AGPL-only licences, read or copied.
  A multi-licensed dependency is used under its non-copyleft option.
- Slint is allowed for the Stage 2 skeleton only, under its royalty-free licence, with the Slint
  attribution badge in the README while it is in the tree. Keep-or-drop is decided at Stage 4.
- Benchmark comparators (e.g. sysinfo) are dev/bench-only and never link into the app binary.
- Code read from other projects is reference only. Transcribed layouts (phnt, MIT) get a credit line in `NOTICE`.
- No UPX, no nightly-only flags. Nothing is published to crates.io without the owner's yes (`publish = false` stays).

## Layout
| Path | Content |
|---|---|
| `crates/rusttask-platform` | Platform trait, Windows collector, all FFI (name provisional) |
| `crates/rusttask` | Binary |
| `docs/plan.md` | Research plan (sources, stack options, measurement protocol) |
| `docs/stages.md` | Stages 0-4 with done-criteria and status |
| `docs/decisions.md` | Owner decisions and review corrections |
| `docs/unverified.md` | Claims not yet confirmed |
| `docs/measurements/` | Benchmark and footprint results, with machine and Windows build |
