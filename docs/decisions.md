# Decisions

Where these differ from [plan.md](plan.md), these win. The fixed v1 scope and the working rules are in
[CLAUDE.md](../CLAUDE.md).

## Owner decisions

| Topic | Decision |
|---|---|
| Name | `rusttask`. Free on crates.io on 2026-12-02; `rust-task` and `rust_task` exist and are unrelated |
| Licence | `MIT OR Apache-2.0` |
| Window | Always-on-top and manual snap to the screen edge; not an AppBar |
| Hide and restore | Minimize and the taskbar button only. No tray icon, global hotkey or single-instance logic |
| UI stack | Undecided. Slint-software and egui-glow are both measured, then the owner picks |
| Autostart | At user logon via the HKCU Run key. Built after the stack decision; not part of stages 0-4 |
| Dependency licences | Compatible with `MIT OR Apache-2.0`. No code under GPL/AGPL-only licences, read or copied. A multi-licensed dependency is used under its non-copyleft option |
| Slint | Allowed for the Stage 2 skeleton only, under its royalty-free licence, with the Slint attribution badge in the README while it is in the tree. Keep-or-drop is decided at Stage 4 |
| Data layer | The hand-written NT data layer stays ([results](measurements/2026-12-02-process-list.md)) |
| crates.io | Nothing is published before the measurements |
| GPUI, htmx | Declined |

## Dependencies

Approved 2026-12-02.

| Crate | Where | Licence | Notes |
|---|---|---|---|
| `windows-sys` `=0.101.0` | `rusttask-platform` | MIT OR Apache-2.0 | Only the features the collector uses. One transitive crate, `windows-link` |
| `windows-sys` ToolHelp and Threading features | dev-dependency | MIT OR Apache-2.0 | Tests and benchmark only |
| `sysinfo` `=0.40.5`, `system` feature only | dev-dependency of `rusttask-platform` | MIT | Benchmark comparator; 19 transitive crates, including `windows` 0.62 |

Benchmarks use a hand-written harness (`[[bench]]`, `harness = false`) instead of criterion or divan,
neither of which reports p99.

## Review corrections

Applied to [plan.md](plan.md).

1. The window is not destroyed on hide. The only non-visible state is minimized. While minimized: stop
   drawing, release the render surface if the toolkit allows, lower or stop sampling. One debounced
   `EmptyWorkingSet` after minimize is an experiment to measure, not a given.
2. sysinfo is not a Windows fallback. In stages 1-3 it appears only as a benchmark comparator
   (dev-dependency or bench-only crate) and is never linked into the app binary on Windows.
3. `windows-sys` likely exposes only the truncated documented `SYSTEM_PROCESS_INFORMATION` (unverified).
   The full layout is transcribed from phnt (MIT, credited in `NOTICE`) or taken from `ntapi` 0.4.3.
   Walk the buffer by `NextEntryOffset`; never assume the struct size.
4. An undecorated window needs its own caption and resize hit-testing. `WM_MOVING` only fires inside a
   move loop.
5. The Windows numbers quoted in the research do not support ranking one UI skeleton above the other.
   Both are equal candidates.

## Borrowed code and tooling

- Do not copy or read code from projects under GPL/AGPL-only licences (Argus, tmop).
- rtm, taskman and RustWTM are young and of unclear provenance: reference only, no copying.
- No git dependencies and no vendored forks, which keeps the crates.io path open.
- No `timeBeginPeriod`, no UPX, no nightly-only flags.

## Open

- Memory column: private working set (the Task Manager default) or private bytes?
- CPU%: time-based deltas, or match the current Windows 11 Task Manager figure?
- While minimized: stop sampling (history gap on restore) or keep a low-rate sampler?
- Is running non-elevated acceptable if protected processes lack path and user and cannot be ended?
- Which machine do measurements run on?
- For the v1 build, not stages 2-4: `GetIfTable2` costs 32-42 % of a full tick
  ([results](measurements/2026-12-02-process-list-1hz.md)).
