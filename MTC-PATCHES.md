# MTC hook points

Every place an upstream file is changed for an MTC patch. New code lives in `mtc` modules behind the cargo feature `mtc` (see `CLAUDE.md`); this list is what a merge of a new upstream tag has to carry over. A hook missing from here is a bug.

Base: upstream tag `xgview-v2.4.81` (`8298009`).

| File | Where | Patch | Why |
|---|---|---|---|
| `Cargo.toml` | new `[features]` table at the end | all | `mtc = ["monitor_core/mtc", "monitor_gui/mtc"]`: one switch for every MTC module. |
| `crates/monitor_core/Cargo.toml` | new `[features]` table at the end | all | `mtc = []` |
| `crates/monitor_gui/Cargo.toml` | new `[features]` table at the end | all | `mtc = ["monitor_core/mtc"]` |
| `crates/monitor_gui/src/lib.rs` | module list, after `mic` | all | `#[cfg(feature = "mtc")] pub mod mtc;` |
| `crates/monitor_gui/src/app/mod.rs` | `update_minimized_pause`, after its log line | F10 | `mtc::memory::pause_changed(paused)`: 3 s into a pause, the working set is trimmed. |
| `crates/monitor_core/src/lib.rs` | module list, after `mse` | all | `#[cfg(feature = "mtc")] pub mod mtc;` |
| `crates/monitor_core/src/config.rs` | `AppConfig` after `access`, and its `Default` | F3 | `mtc: Option<serde_json::Value>`: the section is kept raw, so no save drops a key this build does not know. |
| `crates/monitor_gui/src/app/mod.rs` | module list after `layout_editor`; field `crew` after `persisted`, and in `new` | F3, F8 | `app::mtc` (`src/mtc/crew.rs`) has to be a child of `app` to reach its private state. |
| `crates/monitor_gui/src/app/mod.rs` | `require_access`, after the no-PIN return | F3 | `mtc_no_pin`: layouts, magnifying and swapping can skip the PIN. |
| `crates/monitor_gui/src/app/mod.rs` | `draw_chrome` | F3 | The bottom bar only when `mtc_status_bar`; otherwise an empty band. |
| `crates/monitor_gui/src/app/screens.rs` | the bars of a secondary window | F3 | The same. |
| `crates/monitor_gui/src/app/mod.rs` | `draw_chrome`, the branch without bars | F3 | `mtc_leave_fullscreen_button`: a mouse way out of full screen. |
| `crates/monitor_gui/src/app/mod.rs` | `update` and `end_frame`, both `close_requested` checks | F8 | `mtc_hold_close` asks about an unsaved layout first; neither check acts while it is up. |
| `crates/monitor_gui/src/app/input.rs` | `paint_bar_bands` | F3 | A band without height is not claimed. |
| `crates/monitor_gui/src/app/bars.rs` | `toolbar`, after the portrait check | F3 | `mtc_toolbar` draws the listed buttons instead. |
| `crates/monitor_gui/src/app/persist.rs` | `save_now` | F8 | `mtc_on_disk` writes the saved layouts in place of a draft. |
| `crates/monitor_gui/src/app/persist.rs` | applying an imported configuration, after `normalize` | F3, F8 | `mtc_reload` |

## Carried from an upstream pull request

- **F10, `pause_when_minimized`:** the commit "xgview: pause the streams while every window is minimized" is the version offered to upstream, carried unchanged and without the `mtc` feature (`minimized.rs`, plus edits in `app/mod.rs`, `app/screens.rs`, `app/streams.rs`, `app/settings.rs`, `window.rs`, `lib.rs`, `config.rs`, the three language files and the README). When a tag brings upstream's own version, drop this commit, keep theirs, and move the `mtc::memory` hook to it. If their setting has another name, the deployment layer has to write that one.

Files added by the fork (no upstream counterpart): `CLAUDE.md`, `MTC-PATCHES.md`, `.github/workflows/mtc-windows.yml`.
