# Stage 2 skeletons, 2026-12-03

Checks that the two skeletons work and sit idle. **No footprint is measured here**; that is Stage 3.

## Conditions

Intel Core i5-4570, 16 GB RAM, Windows 11 Pro 25H2 build 26200.9974, 1920 x 1080 at 100 % scale, High
performance power plan, not elevated, rustc 1.100.1, release profile. A developer desktop with other
applications running.

## Smoke check (bare windows, before the skeletons)

| Check | Slint | egui | How |
|---|---|---|---|
| Text in Segoe UI | yes | yes | screenshot |
| Always-on-top | yes | yes | `WS_EX_TOPMOST` set |
| Edge snap | yes | yes | keyboard move loop, 3 repeat runs each |

A visible edge snaps once within 16 px of the work area, stays while the cursor asks for a position in
that range and leaves beyond it. One first run of the egui window stopped 25 px short; it did not recur
in six later egui runs. A drag with the mouse was not tested.

## Painted frames

`--frames`, both windows visible side by side for 3 minutes, minimized for 140 s, restored. A painted
frame is a `WM_PAINT` message, counted in the shared window glue. Code at commit `bad6069`.

| | Slint | egui |
|---|---|---|
| Visible, each of the first three minutes | 60, 60, 69 | 60, 60, 60 |
| Minimized, 130 s: paints / samples | 0 / 0 | 0 / 0 |
| After restore, 40 s | 40 | 40 |

- The pointer was moved during the visible phase. The 9 extra Slint paints all fell in one second, by
  Slint's own log (`SLINT_DEBUG_PERFORMANCE=refresh_lazy,console`): otherwise it reports 1 frame in
  each visible second and 0 while minimized. Hovering is the likely cause; it was not confirmed.
- egui: `repaint_causes`, traced in a separate 45 s run at commit `0835dc4`, names only the skeleton's
  own once-a-second request between start-up and window close.

## Binary size

| | bytes |
|---|---|
| `skeleton-slint.exe` | 8,141,824 |
| `skeleton-egui.exe` | 3,478,528 |

## Known asymmetries between the builds

| Area | Slint | egui |
|---|---|---|
| Renderer | CPU (software). No GPU context | OpenGL; loads the graphics driver |
| Redraw | Retained scene; may redraw only what changed (not verified) | Rebuilds and redraws the whole window every frame |
| Table | `StandardTableView`, Fluent style, with hover and row selection | Drawn by hand: same row, header and padding sizes; no hover, no selection |
| Row text | New strings and row models for visible rows after each tick | Formatted for visible rows on every frame, including input frames |
| Font | Segoe UI through the toolkit's system font lookup | The Segoe UI file read at start-up and rasterized by egui |
| Look | Brighter text; header sits a few pixels higher | Dimmer text |
| Tick | Repeating timer, stopped while minimized; ticks at once on restore | Asks for its own next frame; ticks on the first frame after restore |
| Extra crates | Clipboard and menu crates come with the winit backend | Clipboard off |
| Windows bindings | Also links `windows` 0.62 | `windows-sys` only |
| Diagnostics under `--frames` | Slint's environment variable | Also counts toolkit frames and prints repaint causes |

Both: bar sparklines (`Path` would need an unapproved Slint feature), accessibility off, theme follows
the system, no explicit release of the render surface while minimized.

## Limits

- Mouse-drag snap and minimize/restore were tried by hand later, before the stage was accepted; no
  figures were recorded.
- Slint's restore tick was moved to the event loop after these counts (commit `81895ce`); minimize and
  restore were rechecked with a short run.
- Snap distance is 16 physical pixels, not scaled for display DPI.
- Behaviour on Show desktop, over full-screen applications and across virtual desktops is not tested.
- Frame counts are from one run.
