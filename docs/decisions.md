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

Approved 2026-12-03 for Stage 2. Anything further needs a new approval.

| Crate | Where | Licence | Features (defaults off) |
|---|---|---|---|
| `slint` `=1.19.1` | `skeleton-slint` | Royalty-free 2.0 option | `compat-1-2`, `backend-winit`, `renderer-software`, `raw-window-handle-06` |
| `eframe` `=0.38.0` (brings `egui`) | `skeleton-egui` | MIT OR Apache-2.0 | `glow` |
| `raw-window-handle` `=0.6.2` | both skeletons | MIT OR Apache-2.0 OR Zlib | none |
| `windows-sys` `=0.101.0` | `rusttask-platform` | MIT OR Apache-2.0 | adds `Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`, `Win32_Graphics_Gdi`, `Win32_Graphics_Dwm` |

## Stage 2 skeletons

| Topic | Decision |
|---|---|
| Window frame | Normal Windows title bar |
| egui font | Segoe UI loaded from the Windows font folder at start-up; nothing embedded |
| Crates | Two unpublished crates, `skeleton-slint` and `skeleton-egui`; `rusttask` untouched |
| Slint markup | Inline `slint!` macro |
| Accessibility | Off in both. Stage 3 adds one visible-state run per toolkit with it on |
| Table rows | Exactly 300: real rows repeated if fewer; the padded index breaks sort ties |
| Minimized | Stop sampling. For the skeletons only |
| Memory column | Private working set |
| CPU % | Time-based: CPU-time delta / (elapsed time x logical cores) |

## Slint licence

Royalty-free 2.0, read in full from the 1.19.1 crate source on 2026-12-03.

- Attribution applies when an application is distributed: either the `AboutSlint` widget in an About
  or splash screen, or Slint's badge image on an easily found public page, preferably the download
  page. The README badge is the second option; binaries offered elsewhere would need it there too.
- No use in embedded systems, no distributing Slint on its own, no application that exposes Slint's
  APIs, and no removing its licence notices.
- This project's `MIT OR Apache-2.0` covers only its own code. Anyone who ships a build with Slint
  has to meet Slint's terms.

## v1 wishes

Requested 2026-12-03. Not scheduled and not in the skeletons; to be built after the stack decision.
The fixed v1 scope in [CLAUDE.md](../CLAUDE.md) is unchanged, so items that add to it need to be
taken into scope first. Each needs a check before building. None of the notes below is tested.

| Wish | Note |
|---|---|
| Two graphs side by side when the window is wide | No obstacle expected |
| Smoother, interpolated graphs instead of separate bars | Slint needs `software-renderer-path` for `Path`, not approved |
| Bars that animate between samples (if meant by the above) | Repaints many times a second, against the idle rule |
| See-through window while moving or resizing (maybe) | Could live in the shared window glue; check with OpenGL |
| Process list folds into a compact mode when the window is small or on double-click, as in Task Manager | New feature, adds to the v1 scope |
| Brighter table header, perhaps bold Segoe UI | Slint's ready-made table may not allow it |
| Colour the selected process by its share of CPU or RAM | Slint's ready-made table holds plain text only, so it needs a hand-built table |
| Select several processes; their usage stacks (adds up) | The Slint skeleton's table already highlights one selected row, and selects one only; egui's selects none. Whether "stack" means a total or stacked graphs is open |
| Gear button at the bottom that unfolds a small panel below the view, with icons for views (compact, full) and appearance (themes, colours); the window grows a little | New feature, adds to the v1 scope; remembering the choices needs a settings store |
| Snap to the edges of other windows too, at the same distance as to display edges (16 px) | Could live in the shared window glue; needs the other windows' visible bounds. No new dependency expected, not checked |
| Keep all of this as simple and lightweight as possible | Applies to every wish above |

End task is already in the v1 scope. It needs one more `windows-sys` feature in the app (approval
needed), must check the process identity (PID and start time) before ending it, and cannot end
protected processes without elevation (see "Open" below).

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

- For v1: while minimized, stop sampling (history gap on restore) or keep a low-rate sampler?
- Is running non-elevated acceptable if protected processes lack path and user and cannot be ended?
- Which machine do measurements run on?
- For the v1 build, not stages 2-4: `GetIfTable2` costs 32-42 % of a full tick
  ([results](measurements/2026-12-02-process-list-1hz.md)).
