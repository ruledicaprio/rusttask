# rusttask: research plan

Status: pre-measurement. Nothing in this document was measured. Owner decisions and review corrections are listed in [decisions.md](decisions.md) and are already applied here.

**Verdict: build from scratch. No existing repo is good enough as-is, and none is worth forking wholesale.** No candidate found has a measured idle footprint, so every CPU/RAM figure below is sourced from others or unmeasured; nothing was run during the research. The best-evidenced low-overhead design is a hand-written data layer (one `NtQuerySystemInformation(SystemProcessInformation)` call per tick, one `SystemProcessorPerformanceInformation` call for per-core CPU) behind a platform trait, with a software-rendered or GL (not wgpu) UI on winit. The closest existing app, dofastted/rtm (egui, MIT, direct NT calls), is 3 days old, and its own README says idle CPU/memory is "not yet confirmed on real hardware" ([rtm](https://github.com/dofastted/rtm)). The most architecturally relevant one, aufkrawall/taskman, is about 375K LOC with a vendored egui fork ([taskman](https://github.com/aufkrawall/taskman)). Use both as references, not bases. Window behavior: topmost plus manual edge snap, not an AppBar. Residency: HKCU Run autostart (built after the stack decision), no UPX; a debounced one-shot `EmptyWorkingSet` after minimize is an experiment to measure. Slint-software and egui-glow are equal candidates until the [measurement protocol](measurements/README.md) has been run.

Current versions (crates.io API, 2026-12-02 unless noted):

| Item | Version | Note |
|---|---|---|
| Rust stable | 1.100.1 | Manifest says 2026-11-25 ([manifest](https://static.rust-lang.org/dist/channel-rust-stable.toml)); blog says announced 2026-11-27 ([blog](https://blog.rust-lang.org/releases)). Minor date conflict |
| sysinfo | 0.40.5 (MSRV 1.95, edition 2024) | Pins `windows >=0.62,<0.63` ([crates.io](https://crates.io/api/v1/crates/sysinfo/0.40.5)) |
| windows / windows-sys | 0.101.0 (MSRV 1.85) | Released 2026-11-30; jump from 0.62.2, release notes not read ([windows](https://crates.io/api/v1/crates/windows)) |
| egui / eframe | 0.38.0 (2026-12-01, MSRV 1.95) | rtm/taskman use 0.36-0.37; window-API docs fetched were 0.37 |
| slint | 1.19.1 (2026-11-24, MSRV 1.95) | Reaches winit 0.30 via `winit_030` accessor |
| iced | 0.14.0 (2025-12-07, MSRV 1.88) | No release in a year |
| winit | 0.30.13 stable; 0.31.0-beta.4 | master is split into `winit-core`/`winit-win32`; APIs differ |
| wgpu / glow / tiny-skia / softbuffer | 30.0.2 / 0.18.0 / 0.12.0 / 0.4.8 | |

Version consequence: sysinfo needs `windows` 0.62, so mixing it with `windows` 0.101 compiles two generations. Hand-written FFI should use `windows-sys` (separate crate, no duplication) ([Cargo.toml](https://raw.githubusercontent.com/GuillaumeGomez/sysinfo/master/Cargo.toml)).

## 1. Data layer: one syscall per tick beats ~3N+1

sysinfo's Windows backend enumerates processes with ToolHelp32, then per process calls `GetProcessTimes`, `GetSystemTimes` (repeated every call), and `GetProcessMemoryInfo` on a cached `OpenProcess` handle; per-core CPU comes from PDH `\Processor(N)\% Idle Time`; network from `GetIfTable2`; disk from `IOCTL_DISK_PERFORMANCE` ([process.rs](https://raw.githubusercontent.com/GuillaumeGomez/sysinfo/master/src/windows/process.rs), [system.rs](https://raw.githubusercontent.com/GuillaumeGomez/sysinfo/master/src/windows/system.rs), [cpu.rs](https://raw.githubusercontent.com/GuillaumeGomez/sysinfo/master/src/windows/cpu.rs)). That is roughly 3N+1 syscalls per tick, about 900 at 300 processes (count derived from code; wall time **unmeasured**). A single `SystemProcessInformation` buffer already holds PID, name, create time, kernel/user time, working set, `PrivatePageCount`, `WorkingSetPrivateSize`, handle and thread counts ([phnt ntexapi.h](https://raw.githubusercontent.com/winsiderss/systeminformer/master/phnt/include/ntexapi.h)), which is what System Informer uses ([native.c](https://raw.githubusercontent.com/winsiderss/systeminformer/master/phlib/native.c)).

| Option | Syscalls/tick (300 procs) | Handles held | Fields | Maintenance | Verdict |
|---|---|---|---|---|---|
| sysinfo 0.40, trimmed `ProcessRefreshKind` | ~1 snapshot + 3N | ~N (Arc handles) | CPU, mem, plus optional | Active, cross-platform | Linux backend candidate. On Windows a benchmark comparator only (dev or bench-only); never linked into the app binary |
| Direct NtQSI + `windows-sys` | 1 (+1 per-core, +cheap RAM/net/disk) | 0 for list view | All v1 columns except exe path/user | Own code; API "may be altered" per Microsoft ([Learn](https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntquerysysteminformation)) | Build (recommended) |
| ToolHelp32 only | 1 + 3N for times/memory | per-PID | Name, PID, parent, threads only | Stable | No |
| PDH per-process | Unknown | 0 | Many | Registry/provider machinery | Not for process list; unmeasured |
| WMI | Not researched | 0 | Many | Slow by reputation (unverified) | Excluded by scope |

Design rules (inferred from System Informer and sysinfo behavior, not benchmarked):
- Reuse one pre-sized buffer, grown on `STATUS_INFO_LENGTH_MISMATCH` ([native.c](https://raw.githubusercontent.com/winsiderss/systeminformer/master/phlib/native.c)).
- `windows-sys` likely exposes only the truncated documented `SYSTEM_PROCESS_INFORMATION` (unverified; check docs.rs for 0.101). Transcribe the full layout from phnt (`winsiderss/systeminformer`, `phnt/include/ntexapi.h`, MIT) with a credit line in `NOTICE`, or take it from `ntapi` 0.4.3. Walk the buffer by `NextEntryOffset`; never assume the struct size.
- Key rows by (PID, CreateTime) to detect PID reuse without holding handles. System Informer compares CreateTime or `ProcessSequenceNumber` ([procprv.c](https://raw.githubusercontent.com/winsiderss/systeminformer/master/SystemInformer/procprv.c)).
- Open `PROCESS_QUERY_LIMITED_INFORMATION` handles only for newly visible rows needing exe path or user, then close them.
- Per-core CPU: `SystemProcessorPerformanceInformation` (one call, kernel includes idle) as pstop does; its comment says it "replaces sysinfo PDH, saves ~155ms init" ([pstop winapi.rs](https://github.com/psmux/pstop/blob/master/src/system/winapi.rs)). RAM: `GlobalMemoryStatusEx`/`K32GetPerformanceInfo`. Network: `GetIfTable2` once per tick is acceptable at 1 Hz; `GetIfEntry2` per adapter is unverified. Disk: `IOCTL_DISK_PERFORMANCE` on a kept-open `\\.\PhysicalDriveN`; handle access rights **unverified**.
- "Memory" semantics: Task Manager's default Memory column is private working set (`WorkingSetPrivateSize`); private bytes is `PrivatePageCount`/`PrivateUsage` ([MS Learn](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex)). The UI column choice is an owner decision.

The only benchmark-adjacent datum is a dotnet issue where a full `NtQuerySystemInformation` capture averaged ~3,100 us versus ~102 us for a single-process Pss snapshot; hardware and process count not stated, so it is an upper-ish marker, not a 300-process figure ([dotnet/runtime #99906](https://github.com/dotnet/runtime/issues/99906)). Per-tick cost for every option is **unmeasured**.

Reference code to read, not copy: htop-win `src/system/native.rs` (NtQSI, reused buffer), pstop `system/winapi.rs` (per-core), rtm `src/sys/*.rs` (IOCTL disk, NtQSI), RustWTM `wtm-sys` (best unsafe hygiene: denies `unsafe_op_in_unsafe_fn`) ([RustWTM](https://github.com/RustWTM/RustWTM)).

Task Manager parity caveat: the original author describes a timer-driven delta of kernel+user time ([Tom's Hardware](https://www.tomshardware.com/software/windows/original-task-manager-creator-explains-why-it-lies-to-you-about-cpu-usage-former-microsoft-engineer-shows-unique-solution-to-a-seemingly-simple-but-actually-complicated-task)); a reader comment quotes KB5062553 (July 2025) saying CPU is now computed differently, with an optional "CPU Utility" column (reader quote, unverified against Microsoft). Time-based deltas may not match the current Win11 figure. Task Manager's real API path is closed-source; "uses NtQSI" is inference from a tentative Q&A answer ([Microsoft Q&A](https://learn.microsoft.com/en-us/answers/questions/2118270/how-is-cpu-in-performance-tab-of-task-manager-dete)).

## 2. UI and window layer: GPU path is the footprint, not the toolkit

No source measures any Rust GUI below 20 MB private bytes on Windows. Datapoints are scattered and mutually inconsistent:

| Datapoint | Platform | Result | Quality |
|---|---|---|---|
| iced counter app, release | Win10 | wgpu ~76 MB RAM, glow ~27 MB RAM; exe 3.1-6 MB wgpu vs 1.5 MB glow | Forum post, metric unspecified ([iced #1531 mirror](https://github.stncp.dns-dynamic.net/iced-rs/iced/discussions/1531)) |
| Slint 1.3.2 femtovg | Win11 | 22.4 MB at start, 41.7 MB after minutes under a 1 ms timer | Old version, leak report ([slint #4079](https://github.com/slint-ui/slint/discussions/4079)) |
| rproc (Slint, software, GPU off) | Linux | ~25-30 MB; egui GPU version was ~135 MB | Author-reported, method unstated ([DEV](https://dev.to/trystan_sarrade/how-i-took-my-rust-gui-from-135-mb-to-30-mb-by-ditching-the-gpu-2i7d)) |
| taskman BENCHMARKS.md, minimal apps | Win11, Ryzen 7 5700X | egui+glow 6.1 MB exe / ~12 MB WS; egui+wgpu 12.3 MB / ~14 MB; iced+wgpu 9.5 MB / ~14 MB; slint+femtovg 10.9 MB / ~13 MB | Author-run, single machine ([BENCHMARKS.md](https://github.com/aufkrawall/taskman/blob/master/BENCHMARKS.md)) |
| taskman full app, 280 procs at 1 Hz | Win11 | 12.5 MB exe, ~28 MB WS, 40-55 ms sampling tick | Same caveat |
| RustWTM Cargo comment | Windows | wgpu "costs the window close to 200 MB more memory" than glow | Code comment, not a measurement ([Cargo.toml](https://raw.githubusercontent.com/RustWTM/RustWTM/HEAD/Cargo.toml)) |

**Conflict:** iced shows a ~50 MB wgpu penalty and RustWTM's comment claims ~200 MB, while taskman's own minimal-app table shows egui wgpu only ~2 MB above glow. The numbers differ in window size, driver, metric (working set vs "RAM") and age (Win10 vs Win11). Do not trust any single one; measure private bytes yourself. Working set also hides driver-side commit, and Microsoft documents that PerfMon's per-process GPU memory counter drifts upward on hide/restore ([MS Learn](https://learn.microsoft.com/en-us/troubleshoot/windows-client/performance/gpu-process-memory-counters-report-wrong-value)).

Idle CPU is a property of repaint discipline, not toolkit. winit `ControlFlow::Wait` blocks until an event ([winit](https://docs.rs/winit/latest/src/control_flow/control_flow.rs.html)); egui needs `request_repaint_after` and `repaint_causes` to hunt stray repaints ([egui docs](https://docs.rs/egui/latest/egui/struct.Context.html)). egui-glow on Windows had a per-frame `make_not_current` cost (20-30% CPU while the mouse moved, egui 0.26); the issue closed October 2026 via #8461, and which release carries the fix is unverified ([egui #4173](https://github.com/emilk/egui/issues/4173)). That cost is active-frame, not idle.

Minimized is the only non-visible state. While minimized the app should stop drawing, release the render surface if the toolkit allows it, and lower or stop sampling. Slint's `run_event_loop_until_quit` keeps running with no visible windows ([Slint](https://docs.slint.dev/latest/docs/rust/slint/fn.run_event_loop_until_quit)). eframe keeps its GL context alive while hidden, and a user reports tray events stop after `Visible(false)` ([egui #5127](https://github.com/emilk/egui/discussions/5127)); behavior while minimized is unverified for both toolkits.

Licensing: Slint is GPL-3.0 / royalty-free / commercial triple-licensed per source headers. The royalty-free terms were not checked. This project is MIT OR Apache-2.0. Slint is allowed for the stage 2 skeleton only, under the royalty-free licence with its attribution badge ([decisions.md](decisions.md)).

### Stack shortlist

All three use the section 1 data layer behind a platform trait. "Evidence" flags: S = sourced from third-party, I = inferred, U = unmeasured.

| Option | Data + UI + window | Idle CPU | RSS / private | Binary | Evidence |
|---|---|---|---|---|---|
| A | Hand NtQSI (`windows-sys`) + Slint 1.19.1 `renderer-software` + winit 0.30 via `WinitWindowAccessor` | U (target ~0 between ticks; a goal, not an estimate) | ~25-45 MB anchored on rproc Linux numbers (S, author-reported, Linux); Windows 11 figure U | U (Slint software renderer; femtovg minimal app 10.9 MB per taskman table, S) | Software path loads no GPU driver by construction (I). Slint docs: software renderer "portable and lightweight" ([docs](https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/)). Slint has no always-on-top API itself; reach winit (S, [Window docs](https://docs.slint.dev/latest/docs/rust/slint/struct.Window)) |
| B | Hand NtQSI + egui/eframe 0.38 on **glow** (not wgpu) + eframe viewport `with_always_on_top` | U | ~12 MB WS minimal / ~28 MB WS full app, on taskman's stack, self-reported (S); private bytes U | 6.1 MB minimal, 7.6 MB glow-only full app (S, taskman) | Largest ecosystem; rtm and taskman prove the UI shape. GL context stays alive hidden (S, #5127). `TableBuilder` virtualized rows ([docs](https://docs.rs/egui_extras/latest/egui_extras/struct.TableBody.html)) |
| C | Hand NtQSI + raw Win32 (`windows-sys`): virtual ListView (`LVS_OWNERDATA`) + GDI sparklines; manual snap via `WM_MOVING` | U | Only plausible sub-20 MB path (I); U | U, likely smallest (I) | No Rust Win32 task manager found; ListView/GDI claims are background knowledge (unverified). **UI layer is not portable**; Linux later means a second UI |

A and B are equal candidates: the Windows numbers quoted above do not support ordering them. A avoids a GPU context by construction; B has the larger ecosystem. C may win on footprint but forfeits the Linux goal and demands the most hand-written UI; it is not one of the skeletons to be measured. A fourth option, tiny-skia + winit + softbuffer with a custom widget layer, sits between A and C (inferred: no GPU, portable, but all widgets hand-built; no widget-level cost sourced). iced was dropped: no release in a year, no table virtualization source found.

## 3. Window behavior: topmost plus manual snap

| Aspect | AppBar (`SHAppBarMessage`) | Manual snap |
|---|---|---|
| Reserves work area | Yes; other windows respect it ([MS Learn](https://learn.microsoft.com/en-us/windows/win32/shell/application-desktop-toolbars)) | No; topmost sits above, maximized windows extend beneath |
| Protocol burden | ABM_NEW, QUERYPOS, SETPOS, re-fix size, ABN_POSCHANGED / FULLSCREENAPP handling, mandatory ABM_REMOVE | One move hook plus `GetMonitorInfoW(...).rcWork` lookup |
| Crash behavior | Docs silent; Zebar notes space "continually reserved" on dev hot-reloads ([app_bar.rs](https://github.com/glzr-io/zebar/blob/main/packages/desktop/src/common/windows/app_bar.rs)); real shell behavior unverified | None |
| Rust library | None maintained; Zebar and Seelen-UI files are references ([Seelen-UI](https://github.com/eythaann/Seelen-UI/blob/master/libs/utils/src/windows/app_bar.rs)) | Hand-written |
| Win11-specific breakage | Not found in any primary source (unverified either way) | n/a |

Recommendation: manual snap. Handle `WM_MOVING` (the RECT is modifiable in place, [MS Learn](https://learn.microsoft.com/en-us/windows/win32/winmsg/wm-moving)) by subclassing the HWND; winit's `Moved` event plus `set_outer_position` is async (`SWP_ASYNCWINDOWPOS`) and may jitter one frame ([winit-win32](https://github.com/rust-windowing/winit/blob/9b8e2afe61ccf740754ba1d15af6fd469274e214/winit-win32/src/window.rs)). Use an undecorated window so no invisible DWM border distorts edge math; otherwise compare `DWMWA_EXTENDED_FRAME_BOUNDS`, never hardcode border widths ([MS Learn](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute)). An undecorated window needs its own caption and resize hit-testing, and `WM_MOVING` only fires inside a move loop, so the snap depends on that hit-testing. Decided: manual snap, no AppBar.

Always-on-top: use winit `WindowLevel::AlwaysOnTop`; it sets `WS_EX_TOPMOST` and `HWND_TOPMOST` with `SWP_NOACTIVATE`, and docs call it "just a hint" ([winit-core](https://github.com/rust-windowing/winit/blob/9b8e2afe61ccf740754ba1d15af6fd469274e214/winit-core/src/window.rs)). Do not issue your own `SetWindowPos(HWND_TOPMOST)` without `SWP_NOACTIVATE`. Topmost per virtual desktop and over exclusive-fullscreen games are **unverified**; test on target. Undecorated-window quirks exist (winit #3698 gray titlebar on Win10; #2419 caption-style hiding), both Win10-reported.

Other Windows requirements: per-monitor-v2 DPI via manifest and handling `WM_DPICHANGED` ([MS Learn](https://learn.microsoft.com/en-us/windows/win32/hidpi/wm-dpichanged)); optionally `DWMWA_WINDOW_CORNER_PREFERENCE` (build 22000+). Snap-layout flyout needs `HTMAXBUTTON` hit-testing on custom chrome and a minimum width of at most 500 epx ([MS Learn](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/ui/apply-snap-layout-menu)); skip it, since the scope asks only for latch and topmost.

Portability: always-on-top flag, position and a work-area trait are portable; AppBar, DWM attributes, manifest DPI and snap layouts are Windows-only. Linux notes (X11 `_NET_WM_STATE_ABOVE`, `_NET_WM_STRUT_PARTIAL`; Wayland needs layer-shell, and winit `WindowLevel` and `set_outer_position` are unsupported on Wayland per [docs.rs](https://docs.rs/winit/latest/winit/window/enum.WindowLevel.html)) are partly unsourced background knowledge.

## 4. Residency and release profile

Autostart at logon uses the HKCU Run key and is built after the stack decision. Microsoft gives no latency guarantee for Run keys and says the system "may choose to delay" Run and Startup entries ([MS Learn](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys)); Explorer adds its own post-logon delay ([Old New Thing](https://devblogs.microsoft.com/oldnewthing/20160502-00/?p=93395)). The Startup folder adds nothing over HKCU Run for a per-user app (inferred). A per-user Task Scheduler logon task is plausibly not subject to Explorer's throttle, but this is inferred and its `Delay`/`RunLevel` schema was not confirmed on a primary page. Recommendation: HKCU Run (no elevation, simplest) and measure logon-to-window time; escalate to Task Scheduler only if the measurement shows a problem. Undocumented `Explorer\Serialize` tweaks are community-reported ([Windows Latest](https://www.windowslatest.com/2026/11/13/your-pc-isnt-slow-to-start-windows-11-is-quietly-holding-your-apps-back-on-purpose-and-one-tweak-cut-a-users-wait-from-2-5-minutes-to-30-seconds/)); an app should not edit them.

Working set: `EmptyWorkingSet` trims pages that usually go to standby/modified lists and soft-fault back; it lowers the working-set number, not private bytes or commit ([MS Learn](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-setprocessworkingsetsizeex), [PDC10 summary](https://learn.microsoft.com/en-us/archive/blogs/tims/pdc10-mysteries-of-windows-memory-management-revealed-part-two)). Treat it as an experiment to measure, not a given: once, debounced a few seconds after minimize, cancelled by a restore, never in a timer loop. Benefit and cost are **unmeasured**; private bytes only shrink by design (release the render surface, cap history buffers, free the process-table cache while minimized).

Release profile (stable only): `opt-level = "s"` (fixed in the workspace `Cargo.toml`), `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`, `debug = false` ([min-sized-rust](https://github.com/johnthagen/min-sized-rust)). Speed-oriented opt-level 3 is only justified if profiling shows per-tick cost matters (unmeasured). The `build-std` / `panic=immediate-abort` size tricks are nightly-only per that page; stabilization not confirmed, so avoid. UPX: avoid; AV false-positive risk is documented ([min-sized-rust](https://github.com/johnthagen/min-sized-rust), [SANS ISC](https://isc.sans.edu/diary/28960)), and packing would turn shareable image pages into private memory (inferred). Allocator: default `HeapAlloc` baseline; no Windows private-bytes comparison with mimalloc was found; mimalloc's purge/decommit knobs are the only lever to test ([mimalloc](https://github.com/microsoft/mimalloc)). `+crt-static`, `target-cpu`, relocation-model: not researched. Process timer: since Windows 11, an occluded or minimized window-owning process gets no better than default timer resolution ([MS Learn](https://learn.microsoft.com/en-us/windows/win32/api/timeapi/nf-timeapi-timebeginperiod)); do not call `timeBeginPeriod`.

## 5. Repos: nothing as-is, rtm is the only fork candidate

Metadata is from the GitHub API via a summarizing fetch or from scraped pages; stars and sizes are single-source. No repo was built or run.

| Repo | License | Last commit | Stars | Size / binary | Verdict |
|---|---|---|---|---|---|
| dofastted/rtm | MIT | 2026-12-02 (5b5b8d3, v0.7.0) | 49 | ~11K LOC src (25K total), ~250 unsafe lines; 5.6 MB zip | Reference; fork only after audit and own measurement. Created 2026-11-30; has Services/Users/Startup/taskbar/ETW/i18n to strip; README idle claims unconfirmed |
| aufkrawall/taskman | MIT | 2026-11-30 (69d7810, CI reported failing on that commit) | 13 | ~375K LOC incl. vendored egui fork; 12.5 MB exe; 2,328 unsafe lines | Reference (copy `SystemCollector` trait and demand-bitmask idea, not code); fork not advised |
| RustWTM/RustWTM | MIT | 2026-11-30 (194acca) | 299-301 | ~140K LOC, 8 crates; service, SQLite, Telegram, AI | Reference only: `wtm-sys` and `wtm-core` NT calls |
| faratech/htop-win | MIT | 2026-11-28 (a3c0aec) | 91 | ~33K LOC; 1.04 MB exe (README says ~930 KB) | Reference (NtQSI code, TUI) |
| psmux/pstop | MIT | 2026-11-07 (155570d) | 278 | ~11.6K LOC; 640 KB zip; 34 unsafe lines | Reference (per-core NtQuery) |
| Zektopic/sensorview | MPL-2.0 (crate; GitHub API null) | 2026-11-13 (9fad9f1) | 0 | ~20.8K LOC Rust; portable exe 83.5 MB (bundles .NET sidecar, inferred) | Reference for UI layout only; Windows perf data via LibreHardwareMonitor sidecar |
| ClementTsang/bottom | MIT | 2026-11-30 (7f0faeb) | 14.4k | Windows data layer is thin sysinfo wrappers | Reference (process semantics); not a library |
| zhy0216/gtop | None at root | 2026-03-10 (82d02c9) | 0 | 1.1K own LOC; unpinned Zed git GPUI | Discard (no license) |
| Trystan-SA/rproc | MIT | 2026-06-11 (9d53a25) | 134 | Slint software, Linux only | Reference: ~25-45 MB RAM claim (author) |
| pacholoamit/pachtop | MIT | 2024-10-15 (3fa1545) | 232 | Tauri/WebView2 | Discard |
| fschutt/wtaskman | None shown | 2018-03-11 | 13 | Linux, abandoned | Discard |
| Ray-lea/Argus | AGPL-3.0 | n/a | 3,595 (unverified) | ~360K LOC, vendored gpui | Excluded on license and size; not inspected |
| tekikaito/tmop | GPL-3.0 | n/a | n/a | ~96K LOC | Excluded on license; not inspected |

Build-vs-fork-vs-use, per candidate:
- **Use as-is:** none. Only sensorview, rtm, taskman and RustWTM are GUIs with both tabs; each exceeds scope or fails the footprint constraint.
- **Fork:** rtm is the only plausible base. Pros: MIT, egui, direct NT calls, reused buffer, `IOCTL_DISK_PERFORMANCE` (no admin). Cons: 3 days old, rapid release churn (v0.6.1, v0.6.2, v0.7.0 across 2026-12-01/02), Windows-only with no trait, and its README may be stale (v0.3 text against a v0.7.0 release). It was "developed and exercised under Wine on Linux". Stripping is moderate work; the audit of ~250 unsafe lines is the real cost. Hours were not estimated.
- **Build:** recommended. The data layer is small (one buffer parse, one per-core call, plus RAM/net/disk), and the unsafe surface is the part most worth owning. Take the idea of taskman's trait boundary, not its code.

Supply-chain caution: rtm (developed under Wine), taskman, RustWTM, htop-win and sensorview show signs of AI-assisted authorship (agent instruction and audit files in the repo); the three Nov 2026 repos are weeks to days old. Star counts are weak signals (Argus's 3.6k stars on a young repo is unexplained). Read the `unsafe` code, build scripts and dependencies of anything before building it, and do not copy from rtm, taskman or RustWTM: provenance is unclear. taskman's and RustWTM's self-reported numbers are unverified. RustWTM lists `rust-version 1.99`, which is valid since 1.99.0 shipped 2026-10-01 per the Rust blog.

## 6. UI proposals and cost

Costs below are qualitative; no figure is measured. "Carries" names the section 2 options.

**P1: Most basic.** Flat sortable table plus text readout. Carries: any of the three; best on A or C.
```
+------------------------------------------------+
| CPU 7%  RAM 6.1/15.7 GB  [search______] [End]  |
+------------------------------------------------+
| Name               PID    CPU%   Mem     Hdl   |
| chrome.exe        4120    1.2   410 MB   812   |
| ...                                            |
+------------------------------------------------+
```
Footprint risk: lowest. One 300-row table, no history buffers, repaint on 1 Hz tick only. Option C (Win32 ListView) is a natural fit.

**P2: Basic.** Tabs, table, one CPU/RAM sparkline row. Carries: A and B; C with GDI.
```
[ Processes | Performance ]
CPU ▁▂▃▂▁▂▅▃▂▁▁▂▃   RAM ▃▃▃▄▄▄▄▄▄▅▅▅▅
[search______]                 [End task]
Name           PID   CPU%   Memory   Disk   Net
```
Footprint risk: low. Adds ~60-point ring buffers (rproc used 60-point graphs). Main risk is accidental continuous repaint; verify with `repaint_causes` (egui) or damage-limited redraw (Slint software).

**P3: Medium.** Task-Manager-like Performance tab: per-core graphs, disk/net graphs, compact process view. Carries: A and B (egui_plot or manual lines; Slint `Path`).
```
+ CPU  7% -+ +--- CPU (overall | per core) ------+
| RAM 39% | | [c0][c1][c2][c3][c4][c5][c6][c7]   |
| Disk 2% | | [c8][c9]...  graphs, 60 s window   |
| Eth 1Mb | +------------------------------------+
+---------+ | Disk C: active %, R/W  | Net: send/recv
```
Footprint risk: moderate. Per-core and per-adapter history multiplies draw calls and buffers; on a software renderer, repaint cost scales with damaged area. Only the visible tab should be sampled and drawn (taskman uses a demand bitmask for this; its `SystemCollector` engine is the reference).

**P4: Heavy.** Full Windows 11 look: theming, animated graphs, grouping, details pane. Carries: B only in practice (egui), or taskman/rtm-style UI. Animation implies continuous repaint, which breaks the near-zero-idle goal; grouping needs window-title/exe-path lookups with handles per process; Win11 look needs Mica/backdrop (`set_system_backdrop` build 22523+) and rounded corners. Footprint risk: high; likely forces a GPU surface (private bytes tens of MB higher per iced and RustWTM datapoints, magnitude unmeasured). Not recommended for a resident app; outside the smallest-footprint goal.

## 7. Measurement protocol

Kept in [measurements/README.md](measurements/README.md).

## 8. Risks, open questions, and fact status

Risk list (V = verified from a fetched primary/official page, I = inferred, X = unverified):

| # | Risk | Status |
|---|---|---|
| 1 | No candidate has measured Windows 11 idle CPU or private bytes; any preference between stacks rests on third-party and structural evidence | V (none found) |
| 2 | `NtQuerySystemInformation` is documented but flagged as subject to change | V ([Learn](https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntquerysysteminformation)) |
| 3 | CPU% from time deltas may differ from post-2025 Task Manager "utility" figures | X (KB5062553 only via reader comment) |
| 4 | eframe keeps its GL context alive when hidden; whether either toolkit releases its render surface while minimized is unknown | V for hidden (discussion #5127); minimized X |
| 5 | egui-glow Windows frame-cost fix (#8461): which release has it | X |
| 6 | Slint royalty-free licence terms | X (headers only) |
| 7 | AppBar leaks reservation on crash | X (docs silent) |
| 8 | Topmost vs fullscreen games, virtual desktops | X |
| 9 | Two `windows` crate generations if sysinfo is used with windows 0.101 | V (Cargo constraints) |
| 10 | Task Scheduler logon task launches faster than Run key | I |
| 11 | `windows` 0.101 breaking changes vs 0.62 not reviewed | X |
| 12 | Young, AI-assisted repos: churn, audit burden | V (repo files); security impact I |
| 13 | `IOCTL_DISK_PERFORMANCE` handle access rights | X |
| 14 | eframe/egui 0.38 winit version; HWND access in 0.38 | X |

Conflicting source claims, not smoothed over:
- **sysinfo internals:** the ToolHelp32 reading comes from source via a summarizing fetch, and it conflicts on `NtQueryInformationProcess` (changelog says replaced, fetch summary says used for PEB/command line). Another reading, from background knowledge only, calls sysinfo "generally NT-API based internally". Treat the ToolHelp32 claim as likely but unconfirmed line by line; verify with Process Monitor on a sysinfo run.
- **wgpu cost:** ~2 MB (taskman minimal apps) vs ~50 MB (iced) vs ~200 MB (RustWTM comment); see section 2.
- **Dates/counts:** Rust 1.100.1 date (11-25 vs 11-27); RustWTM 299 vs 301 stars; taskman "0 issues" vs "1 fork"; htop-win README 930 KB vs 1.04 MB asset; sensorview README 7.1 MB vs 83.5 MB release. None changes a verdict.

Open questions are listed in [decisions.md](decisions.md); unconfirmed claims in [unverified.md](unverified.md).

Out of scope, noted: Services, Startup, Users and GPU tabs; tray icon, global hotkey and notifications; single-instance logic; installer; App history and Details tab; efficiency mode and process priority; per-process network (ETW, needs service/admin); auto-updater; i18n; theming beyond basic; per-process disk columns beyond scope.

## Conclusion

The research changes the question from "which crate" to "which GPU path and which repaint discipline", because the data layer is a solved, small problem (one NtQSI call, one per-core call) while UI footprint swings by tens of MB on the renderer choice alone and by orders of magnitude on stray repaints. What a resident app costs while minimized, and whether each toolkit stops drawing and releases its render surface there, is unverified for both candidates.

No Windows 11 measurement exists that can break the tie, so two skeleton apps (Slint-software and egui-glow, same data layer, same three window states) are measured first and the stack is picked from that table ([stages.md](stages.md)).
