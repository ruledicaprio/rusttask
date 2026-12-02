# Unverified claims

Do not assume any of these. Update a row when it is confirmed or refuted, with the date and how.

## Open and resolved items

| Claim or question | Status |
|---|---|
| GitHub accepts a push to a SHA-256 repository | **Confirmed** 2026-12-02: `main` pushed to this repository |
| sysinfo's Windows internals at line level (ToolHelp32 plus per-PID calls) | **Confirmed** 2026-12-02 by reading 0.40.5: a ToolHelp32 snapshot, then per process `GetProcessTimes`, `GetSystemTimes` and `GetProcessMemoryInfo` when refreshing CPU and memory; handles opened once and kept |
| What `windows-sys` 0.101 exposes for NT process structures | **Confirmed** 2026-12-02: `SYSTEM_PROCESS_INFORMATION` is truncated, with creation and CPU times inside `Reserved1[48]`. `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION` does expose idle, kernel and user time |
| Breaking changes in `windows` 0.101 versus 0.62 | unverified |
| Always-on-top behaviour on Show desktop / Win+D, over fullscreen apps and across virtual desktops | unverified |
| Slint 1.19.1 runtime renderer selection (software default with a GPU option) | partly: with only `renderer-software` enabled no GPU renderer is built in (2026-12-03); the default build's selection is unverified |
| Whether the egui-glow per-frame cost fix (#8461) is in 0.38.0 | **Confirmed** 2026-12-03: it is included; its merge commit is an ancestor of the 0.38.0 tag |
| Slint royalty-free licence 2.0, full text as shipped with 1.19.1 (so far known from search excerpts only) | **Read** 2026-12-03; see [decisions.md](decisions.md) |
| `IOCTL_DISK_PERFORMANCE` handle access rights | **Confirmed** 2026-12-02 on one machine: a handle opened with no access rights works non-elevated, for three physical drives |
| Rust trademark guidance on "rust" in a project name | not checked |
| `cargo-bloat` 0.12.1 works on Rust 1.100.1 | unverified |

## Evidence quality of the research

- The research measured nothing: its Windows 11 idle CPU, private bytes and timing figures are
  third-party reports, derived, or "unmeasured". Only the data layer's refresh cost has been measured since
  ([measurements](measurements/README.md)).
- The research read sysinfo internals through a summarizing fetch tool. They have since been checked
  against the source (table above).
- wgpu memory cost is reported inconsistently: about 2 MB (taskman table), about 50 MB (iced thread),
  about 200 MB (RustWTM Cargo comment).
- Several referenced repositories are days to weeks old and show signs of AI-assisted authorship. Audit
  and supply-chain risk applies to anything taken from them.
- Repository stars, licences and sizes come from web pages or a single REST read.
- Also unconfirmed: AppBar behaviour after a crash and on Windows 11; Task Scheduler versus Run-key
  latency; exact PerfMon counter names ("Working Set - Private", per-process context switches); any
  advantage of `GetIfEntry2`; Linux window specifics (struts,
  layer-shell).
- Minor source conflicts: Rust 1.100.1 date (2026-11-25 manifest, 2026-11-27 blog); RustWTM stars 299
  or 301.
