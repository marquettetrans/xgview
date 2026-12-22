# MTC hook points

Every place an upstream file is changed for an MTC patch. New code lives in `mtc` modules behind the cargo feature `mtc` (see `CLAUDE.md`); this list is what a merge of a new upstream tag has to carry over. A hook missing from here is a bug.

Base: upstream tag `xgview-v2.4.81` (`8298009`).

| File | Where | Patch | Why |
|---|---|---|---|
| `Cargo.toml` | new `[features]` table at the end | all | `mtc = ["monitor_core/mtc", "monitor_gui/mtc"]`: one switch for every MTC module. |
| `crates/monitor_core/Cargo.toml` | new `[features]` table at the end | all | `mtc = []` |
| `crates/monitor_gui/Cargo.toml` | new `[features]` table at the end | all | `mtc = ["monitor_core/mtc"]` |
| `crates/monitor_gui/src/lib.rs` | module list, after `mic` | all | `#[cfg(feature = "mtc")] pub mod mtc;` |
| `crates/monitor_gui/src/app/mod.rs` | `update_blackout`, the `scheduler.set_suspended` call | F10 | The wall is parked when the blank is on **or** when `mtc::minimize::tick` says the window has been minimized past its grace. Same scheduler switch the blackout uses, so parking and resuming need nothing else. |

Files added by the fork (no upstream counterpart): `CLAUDE.md`, `MTC-PATCHES.md`, `.github/workflows/mtc-windows.yml`.
