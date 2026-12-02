# Process-list refresh, 2026-12-02

Stage 1 micro-benchmark: one refresh of the process list, three ways.

## Conditions

| | |
|---|---|
| CPU | Intel Core i5-4570, 4 cores, 4 threads |
| RAM | 16 GB |
| OS | Windows 11 Pro 25H2, build 26200.9974 |
| Power | High performance plan, mains |
| Elevation | none |
| Toolchain | rustc 1.100.1 (20ddd0171 2026-11-25), x86_64-pc-windows-msvc |
| Build | bench profile, inheriting release: `opt-level = "s"`, fat LTO, 1 codegen unit |
| Code | commit `06c1792` |
| Processes | 266-273 (see table); the target of about 300 was not padded to |
| Machine state | A developer desktop with other applications running, not an isolated box |

Reproduce:

```
cargo bench -p rusttask-platform --bench process_list
```

## Variants

| Variant | Work per tick | Handles |
|---|---|---|
| `nt` | The collector's `refresh_processes`: one `NtQuerySystemInformation` call, decode, sort, CPU deltas | none |
| `sysinfo` 0.40.5 | One reused `System`, `refresh_processes_specifics` with CPU and memory only: one ToolHelp32 snapshot, then `GetProcessTimes`, `GetSystemTimes` and `GetProcessMemoryInfo` per process | opened once per process and reused; a refused open is not retried |
| `toolhelp` | One ToolHelp32 snapshot, then `GetProcessTimes` and `K32GetProcessMemoryInfo` per process, CPU deltas | opened once per PID and **reused** (not opened per tick); a refused open is not retried |

sysinfo's CPU list is refreshed once at setup; without it every process reads 0 % CPU.

## Method

3 runs, 2000 samples per variant per run, after 200 discarded warm-up rounds. Variants are
interleaved and their order rotates each round. Each sample follows a 10 ms sleep request. Wall time
is `Instant` around the refresh call; cycles are `QueryThreadCycleTime` around the same call.
Percentiles are nearest-rank. State is rebuilt for each run.

## Results

Times in microseconds.

| run | variant | samples | processes: median (min-max) | with memory data | min | p50 | p99 | max | p50 Mcycles |
|---|---|---|---|---|---|---|---|---|---|
| 1 | nt | 2000 | 267 (266-272) | 271 | 1683 | 1764 | 5544 | 12062 | 5.62 |
| 1 | sysinfo | 2000 | 267 (266-272) | 157 | 7995 | 8886 | 18661 | 29352 | 25.90 |
| 1 | toolhelp | 2000 | 267 (266-272) | 157 | 6770 | 7294 | 14260 | 22131 | 21.71 |
| 2 | nt | 2000 | 268 (267-271) | 267 | 1642 | 1768 | 5585 | 12450 | 5.63 |
| 2 | sysinfo | 2000 | 268 (267-271) | 154 | 7924 | 8908 | 19912 | 30324 | 25.99 |
| 2 | toolhelp | 2000 | 268 (267-271) | 154 | 6745 | 7288 | 15461 | 24582 | 21.69 |
| 3 | nt | 2000 | 267 (266-273) | 266 | 1616 | 1747 | 6628 | 17762 | 5.56 |
| 3 | sysinfo | 2000 | 267 (266-273) | 154 | 8072 | 8953 | 19714 | 40287 | 26.04 |
| 3 | toolhelp | 2000 | 267 (266-273) | 154 | 6847 | 7331 | 16131 | 23971 | 21.71 |

"with memory data" is the count after the last tick of the run, so it can differ slightly from the
median process count.

## Reading

- **sysinfo is not within noise of the NT call.** Its p50 is 5.0-5.1 times higher (7.1-7.2 ms
  more), while the run-to-run spread of p50 is under 0.1 ms for every variant.
- `toolhelp` has a p50 4.1-4.2 times that of `nt`.
- The baselines also return less. Non-elevated, they have memory figures for 154-157 processes, about
  58 %; the rest refused to open. `nt` has them for every process, and also private working set,
  handle count and thread count. The baselines are slower while doing the per-process work for
  fewer processes.
- Why sysinfo is slower than `toolhelp` was not investigated. It calls `GetSystemTimes` once per
  process, which `toolhelp` does not; that is a candidate, not a finding.

## Limits

- One machine, one session, one process count.
- Back-to-back sampling with short sleeps is not a 1 Hz tick. That was measured afterwards:
  [duty cycle at 1 Hz](2026-12-02-process-list-1hz.md).
- The split between the system call and decoding in `nt` was not measured.
- p99 and max include interference from other software on the machine.
- Memory footprint, idle CPU and the other collectors (cores, memory, network, disk) were not
  benchmarked.
