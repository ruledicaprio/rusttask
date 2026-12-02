# Measurement protocol

Results so far: [process-list refresh](2026-12-02-process-list.md) (stage 1) and
[duty cycle at 1 Hz](2026-12-02-process-list-1hz.md) (stage 1b);
[skeleton checks](2026-12-03-stage-2-skeletons.md) (stage 2). No UI footprint has been measured. Result files go in this folder, each stating the machine, Windows build and process count, plus display scale and refresh rate for UI runs. Nothing is reported that was not measured.

Principle: report Private Bytes (commit) and Private Working Set as headline, Working Set as context; measure CPU as a CPU-time delta, not a percentage readout.

## Window states

| State | Meaning |
|---|---|
| visible | Window on screen and unobstructed |
| occluded | Window fully covered by another window |
| minimized | Minimized to the taskbar; the only non-visible state |

## Headline numbers

- Private bytes
- Private working set
- CPU-time delta over 10 minutes
- Binary size

Also record handles, threads and wakeups (WPR, as a separate pass).

## Method

- **Counters (typeperf / Get-Counter):** `\Process(<name>)\Private Bytes`, `Working Set`, `Working Set - Private` (name unconfirmed; pin with `typeperf -qx Process`), `Handle Count`, `Thread Count`, `ID Process`, `Page Faults/sec`; `\Thread(<name>/*)\Context Switches/sec` as a rough proxy. Names are localized, so resolve them on the test box with `typeperf -qx Process` and `Get-Counter -ListSet` ([Get-Counter](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.diagnostics/get-counter), [typeperf](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/typeperf)). Sample 1 s, 600 samples per run.
- **Idle CPU:** poll `TotalProcessorTime` (or `GetProcessTimes`/`QueryProcessCycleTime`) at start and end of a 10-minute window; divide by wall time; state whether per-core or per-total. Task Manager rounds and hides 0.1-0.4% loads.
- **Memory tools:** Process Explorer v17.21 and VMMap 3.4 for private/working-set breakdown by type ([Process Explorer](https://learn.microsoft.com/en-us/sysinternals/downloads/process-explorer), [VMMap](https://learn.microsoft.com/en-us/sysinternals/downloads/vmmap)); `GetGuiResources` for GDI/USER leaks ([MS Learn](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getguiresources)); Handle v5.0 needs admin. Do not run observers during the measured window.
- **Wakeups:** WPR `-start CPU.light -filemode`, then `-stop idle.etl`, in WPA's CPU Usage (Precise); `KiTimerExpiration` in ReadyThreadStack means timer wakeups ([WPR](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/windows-performance-recorder), [CPU analysis](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/cpu-analysis)). Run as a separate pass; tracing perturbs CPU. Expect about one wake per refresh per active thread; far more points to a render loop or high-resolution timer.
- **Conditions:** same machine, Windows build, power plan (`powercfg /getactivescheme`), AC, display scale and refresh rate; reboot plus 10 min settle; ~300 background processes; 2-3 min warm-up discarded. Three window states: visible, occluded, minimized; the Win11 occluded-timer rule means states differ ([timeBeginPeriod](https://learn.microsoft.com/en-us/windows/win32/api/timeapi/nf-timeapi-timebeginperiod)). At least 5 cold-launch runs per state, interleaved ABCABC, median and p95. These run counts are a design choice, not a published standard.
- **Static:** exe size; `cargo bloat --release --crates` (0.12.1, last updated 2024-05-10, so check it works on 1.100.1); `cargo llvm-lines`; `cargo tree`; `dumpbin /DEPENDENTS /IMPORTS` for DLLs loaded at start. Startup: stopwatch from `Start-Process` to main window, cold and warm, N>=10.
- **GPU:** per-process GPU counters are unreliable on hide/restore (documented bug); use Task Manager's whole-GPU pane or WPR GPU trace, name the adapter, and record "n/a" for CPU-rendered builds.

## Extra pass

One run on a second GPU vendor or in a Remote Desktop session, to expose driver variance and GL-context failure in the egui-glow skeleton.

## Experiment: working set after minimize

Measure with and without one debounced `EmptyWorkingSet` call after minimize. It changes the working set, not private bytes.

## Data-layer micro-benchmark (stage 1)

- **Data-layer micro-bench:** a hand-written harness (`cargo bench -p rusttask-platform`) on the refresh function alone, about 300 processes, same elevation as the app, release build; compare (a) one NtQSI call into a reused buffer, (b) sysinfo trimmed to CPU and memory, (c) ToolHelp32 plus per-PID calls. Report min, p50, p99, max, sample count and process count per run, with at least 1,000 samples per variant, warm-up discarded and variants interleaved; also CPU cycles per call. Cross-check: idle CPU% should roughly equal per-refresh CPU time over one second plus render cost.
