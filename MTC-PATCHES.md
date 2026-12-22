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

## Carried from an upstream pull request

- **F10, `pause_when_minimized`:** the commit "xgview: pause the streams while every window is minimized" is the version offered to upstream, carried unchanged and without the `mtc` feature (`minimized.rs`, plus edits in `app/mod.rs`, `app/screens.rs`, `app/streams.rs`, `app/settings.rs`, `window.rs`, `lib.rs`, `config.rs`, the three language files and the README). When a tag brings upstream's own version, drop this commit, keep theirs, and move the `mtc::memory` hook to it. If their setting has another name, the deployment layer has to write that one.

Files added by the fork (no upstream counterpart): `CLAUDE.md`, `MTC-PATCHES.md`, `.github/workflows/mtc-windows.yml`.
