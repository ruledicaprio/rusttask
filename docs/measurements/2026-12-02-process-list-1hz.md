# Duty cycle at 1 Hz, 2026-12-02

Stage 1b. The [Stage 1 benchmark](2026-12-02-process-list.md) sampled every few tens of milliseconds
with warm caches. Here every variant ticks once per second.

## Conditions

Common to both: Intel Core i5-4570 (4 cores), 16 GB RAM, Windows 11 Pro 25H2 build 26200.9974, High
performance power plan, mains, not elevated, rustc 1.100.1 (20ddd0171 2026-11-25), code at commit
`be564c6` with a clean tree.

| | busy | quiet |
|---|---|---|
| Opened on purpose | Chrome playing a video, Task Manager, Notepad++, a terminal | one terminal |
| Closed | | Chrome, Task Manager, Notepad++ (no process of any of them running) |
| Also running | the Electron-based development tool that launched the run; a Settings window | a Settings window (not closed); the development tool was quit |
| Launched from | the development tool | Windows Terminal |
| Processes on the system, start / end | 258 / 253 | 172 / 168 |
| Start (local time) | 23:01 | 23:17 |

Windows shell processes that own windows were present in both.

Reproduce:

```
cargo bench -p rusttask-platform --bench process_list -- --1hz
```

## Method

600 measured rounds (10 minutes) after 30 discarded warm-up rounds, one run per condition. A round
lasts 1 s and has four slots 250 ms apart: `nt`, `sysinfo` and `toolhelp` as in Stage 1, and
`full-tick`, a second `WindowsCollector` doing a whole tick (processes, cores, memory, network,
disks). The order rotates each round, so the gap between one variant's ticks is 0.75 s three times,
then 1.75 s. No timer resolution was changed. No slot started late in either run. Percentiles are
nearest-rank.

## Results: busy

Times in microseconds.

| variant | samples | processes: median (min-max) | with memory data | min | p50 | p99 | max | p50 Mcycles |
|---|---|---|---|---|---|---|---|---|
| nt | 600 | 257 (255-261) | 256 | 1504 | 1848 | 3723 | 5900 | 5.81 |
| sysinfo | 600 | 257 (255-261) | 144 | 7841 | 9132 | 18832 | 96337 | 25.72 |
| toolhelp | 600 | 257 (255-261) | 144 | 6291 | 7440 | 11200 | 177813 | 21.74 |
| full-tick | 600 | 257 (255-264) | 256 | 2791 | 3416 | 7311 | 93242 | 9.09 |

| full-tick collector | samples | min | p50 | p99 | max | p50 Mcycles |
|---|---|---|---|---|---|---|
| processes | 600 | 1642 | 1839 | 5635 | 18553 | 5.789 |
| cores | 600 | 4 | 8 | 170 | 16635 | 0.027 |
| memory | 600 | 54 | 66 | 162 | 2177 | 0.210 |
| network | 600 | 950 | 1398 | 3230 | 57928 | 2.944 |
| disks | 600 | 9 | 10 | 22 | 141 | 0.034 |

## Results: quiet

| variant | samples | processes: median (min-max) | with memory data | min | p50 | p99 | max | p50 Mcycles |
|---|---|---|---|---|---|---|---|---|
| nt | 600 | 171 (170-174) | 171 | 1047 | 1090 | 1219 | 1445 | 3.49 |
| sysinfo | 600 | 171 (170-174) | 62 | 5205 | 5530 | 6729 | 9180 | 16.79 |
| toolhelp | 600 | 171 (170-174) | 62 | 4433 | 4723 | 5046 | 5378 | 14.21 |
| full-tick | 600 | 171 (170-175) | 171 | 2015 | 2424 | 2795 | 2992 | 6.42 |

| full-tick collector | samples | min | p50 | p99 | max | p50 Mcycles |
|---|---|---|---|---|---|---|
| processes | 600 | 1056 | 1089 | 1267 | 1443 | 3.477 |
| cores | 600 | 4 | 7 | 52 | 120 | 0.024 |
| memory | 600 | 34 | 36 | 53 | 66 | 0.117 |
| network | 600 | 880 | 1266 | 1544 | 1797 | 2.726 |
| disks | 600 | 9 | 10 | 19 | 22 | 0.034 |

"with memory data" is the count after the last tick of the run.

## Reading

### 1 Hz against warm (the cold-cache cost)

p50 wall time in microseconds, with microseconds per process in brackets. Warm is the range of the
three Stage 1 runs (267-268 processes).

| variant | Stage 1 warm | 1 Hz busy (257) | 1 Hz quiet (171) |
|---|---|---|---|
| nt | 1747-1768 (6.5-6.6) | 1848 (7.2) | 1090 (6.4) |
| sysinfo | 8886-8953 (33.2-33.5) | 9132 (35.5) | 5530 (32.3) |
| toolhelp | 7288-7331 (27.2-27.5) | 7440 (28.9) | 4723 (27.6) |

- The busy condition is the closer comparison with Stage 1. There p50 is higher than warm by 4-6 %
  for `nt`, 2-3 % for sysinfo and 1-2 % for ToolHelp32, with slightly fewer processes; per process
  the increases are 9-10 %, 6-7 % and 5-7 %.
- In cycles, warm to busy: `nt` 5.56-5.63 to 5.81 M; sysinfo 25.90-26.04 to 25.72 M; ToolHelp32
  21.69-21.71 to 21.74 M.
- The cost of a cold cache is therefore small here. It is not isolated: the sessions also differ in
  process count and in what else was running. Quiet has too few processes to be compared directly.
- `full-tick` has no warm counterpart.

### Busy and quiet

These are two conditions, not a measurement and its correction.

- Busy: 257 processes, `nt` p50 1848 us, full tick p50 3416 us wall, with long tails (full-tick p99
  7.3 ms, max 93 ms).
- Quiet: 171 processes, `nt` p50 1090 us, full tick p50 2424 us wall, with short tails (full-tick p99
  2.8 ms, max 3.0 ms).
- The order of the variants is the same in both.

### CPU time of a full tick

At one tick per second:

| | p50 CPU time per tick | share of one core | mean CPU time per tick | share of one core |
|---|---|---|---|---|
| busy | 2857 us | **0.286 %** | 2883 us | 0.288 % |
| quiet | 2011 us | **0.201 %** | 2002 us | 0.200 % |

- CPU time is thread cycles divided by the cycle rate (3.18-3.19 GHz, calibrated at the start of each
  run by busy spinning).
- Stage 3 checks idle CPU against this. A CPU-time delta over 10 minutes compares with the mean.
- It covers the sampling thread only: not the UI, and not work that other processes or kernel threads
  may do on its behalf.
- Processes and network make up almost all of it. By p50 cycles, network (`GetIfTable2`) is 32 % of
  the busy tick and 42 % of the quiet one.

## Limits

- One machine, one run per condition.
- The two conditions were launched differently, as listed above.
- A Settings window stayed open in the quiet run.
- Four variants share each second, so each runs 250 ms after another, not on an otherwise idle
  second.
