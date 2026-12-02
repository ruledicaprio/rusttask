# Unverified claims

Do not assume any of these. Update a row when it is confirmed or refuted, with the date and how.

## Open and resolved items

| Claim or question | Status |
|---|---|
| GitHub accepts a push to a SHA-256 repository | **Confirmed** 2026-12-02: `main` pushed to this repository |
| sysinfo's Windows internals at line level (ToolHelp32 plus per-PID calls) | unverified |
| What `windows-sys` 0.101 exposes for NT process structures | unverified |
| Breaking changes in `windows` 0.101 versus 0.62 | unverified |
| Always-on-top behaviour on Show desktop / Win+D, over fullscreen apps and across virtual desktops | unverified |
| Slint 1.19.1 runtime renderer selection (software default with a GPU option) | unverified |
| Whether the egui-glow per-frame cost fix (#8461) is in 0.38.0 | unverified |
| Slint royalty-free licence 2.0, full text as shipped with 1.19.1 (so far known from search excerpts only) | unverified; read at stage 2 |
| Rust trademark guidance on "rust" in a project name | not checked |
| `cargo-bloat` 0.12.1 works on Rust 1.100.1 | unverified |

## Evidence quality of the research

- Nothing was measured. No Windows 11 idle CPU, private bytes or per-tick timing exists for any
  candidate. All such figures are third-party reports, derived, or "unmeasured".
- sysinfo internals were read through a summarizing fetch tool, and one source contradicts itself on
  `NtQueryInformationProcess`.
- wgpu memory cost is reported inconsistently: about 2 MB (taskman table), about 50 MB (iced thread),
  about 200 MB (RustWTM Cargo comment).
- Several referenced repositories are days to weeks old and show signs of AI-assisted authorship. Audit
  and supply-chain risk applies to anything taken from them.
- Repository stars, licences and sizes come from web pages or a single REST read.
- Also unconfirmed: AppBar behaviour after a crash and on Windows 11; Task Scheduler versus Run-key
  latency; exact PerfMon counter names ("Working Set - Private", per-process context switches); any
  advantage of `GetIfEntry2`; `IOCTL_DISK_PERFORMANCE` access rights; Linux window specifics (struts,
  layer-shell).
- Minor source conflicts: Rust 1.100.1 date (2026-11-25 manifest, 2026-11-27 blog); RustWTM stars 299
  or 301.
