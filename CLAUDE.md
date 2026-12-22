# XGView: MTC fork

This is Marquette Transportation's fork of `xhbl/xgview` (MIT), a Rust grid viewer for surveillance cameras. On MTC vessels it is the pilothouse camera viewer, pulling RTSP straight from the vessel's Uniview NVR. A separate MTC deployment layer (`lookout`, a private repo) provisions it: it discovers the cameras over the NVR's API, writes this viewer's config, and packages it. This file covers only how to work on the fork.

## Branches and syncing

- `master`: an untouched mirror of `xhbl/xgview` (GitHub's "Sync fork").
- `mtc` (default): an upstream **release tag** plus MTC patches. Never merge upstream `master` tip, only tags named `xgview-vX.Y.Z`.
- To sync: merge the tag into `mtc`, resolve conflicts, let CI build it, run the smoke tests, test on one vessel, then release.
- Upstream moves fast (a release every few days, mostly one author). **Merge cost is the main risk of this fork, so keep it low**, and offer generic patches upstream: its outside pull requests have so far been merged within days.

## Who this is for

The crew on the bridge, not IT. The brief: **make it very, very simple for the crew.** The crew screen shows the grid, a layout switcher, a camera list and a night-mode toggle, and nothing else. Settings sit behind the PIN; switching and editing layouts and night mode never need it. When in doubt, leave a control out.

## Hard rules for MTC changes

1. **Put new code in new modules:** `crates/monitor_core/src/mtc/`, `crates/monitor_gui/src/mtc/`, and so on, behind the cargo feature `mtc`. Existing upstream files may change only at small hook points.
2. Record every hook point in `MTC-PATCHES.md`: the file, the function, why it exists and which patch ID it belongs to. A hook missing from that file is a bug.
3. Don't reformat, rename or reorganize upstream code, even when it's tempting. Match upstream style (`rustfmt.toml`) in any hunk you touch.
4. Upstream's own targets (Windows, Linux, macOS and Android) must still build with `mtc` off. With `mtc` on, only Windows x64 must build.
5. If a change is generic (useful to every XGView user), write it upstream-style without `mtc`, keep it as its own commit, and offer it upstream as a PR. Every patch upstream accepts is one we no longer have to carry.
6. **Camera passwords are never stored in clear text** once F6 lands: the deployment writes the NVR's own RTSP URLs and a Live-View-only account into the config, and its password must be sealed (F6). Don't add any path that writes a password in clear (config, `.prev`, `.bak`, exports, logs).
7. Measure before and after any performance change, using the method in "Measuring" below, and put the numbers in the PR description.
8. Leave upstream's tests alone, except to fix them for a hook you added. Add tests for each MTC module.
9. Don't add NVR API (LAPI) logic here. Discovery, credentials and the NVR lockout guard belong to the deployment layer. Note from measurements: XGView stops a tile after one RTSP 401, which is what keeps a wrong password from locking the NVR account; don't change that.

## Code map (v2.4.x)

- `src/main.rs`: the viewer entry point and CLI flags (`--config`, `--fullscreen`, `--supervise`, `--install-autostart`, `--print-schedule`). `src/bin/xgview-cli.rs` is the console entry point (`xgview.com`).
- **`crates/monitor_core`** (no UI):
  - `config.rs`: `AppConfig`, the JSON config (`#[serde(default)]`, unknown keys dropped on save); credentials are stored in clear today, and every save keeps a `.prev` copy.
  - `model.rs`: `CameraSource`.
  - `layout.rs`: `GridLayout` / `CustomGrid`, up to 7×7 with merged cells.
  - `scheduler.rs`: which channels get decoded; `Suspend` / `Activate` plans.
  - `rtsp.rs`, `digest.rs` and `pipeline/`: its own RTSP client and the channel supervisor.
  - `access.rs`: the PIN gate (PBKDF2 record).
  - `blackout.rs`: the schedule that blanks the wall and lets the streams go.
  - `supervise.rs` and `autostart.rs`.
- **`crates/monitor_codec`:** decoders. `ffmpeg.rs` does FFmpeg with D3D11VA; frames are copied back to CPU memory and converted to RGBA once per frame per channel.
- **`crates/monitor_gui`:** the egui/wgpu UI: `grid.rs`, `tilebar.rs`, `app/mod.rs` (the frame loop, close handling), `app/input.rs`, `app/settings.rs`, `app/persist.rs` (`save_now`), `app/wall.rs`; `app/playback.rs` is playback, which MTC doesn't use.
- `docs/CONFIG.md` (build, config, environment variables) and `docs/DevMemo.md` (hard-won camera quirks). Read DevMemo before changing the RTSP or decode code.

## Build

- **CI is the build:** `.github/workflows/mtc-windows.yml` builds `cargo build --release --features mtc` on GitHub's Windows runner, with FFmpeg 9.0.2 from vcpkg at a pinned commit (cached after the first run; 9.1 doesn't bind with the `ffmpeg-sys-next` 9.0.1 that 2.4.81 locks, see the workflow) and libclang from the runner's LLVM, then packs the zip with `scripts\build-windows.ps1 -NoBuild` and uploads it as an artifact. The viewer and the tests compile side by side with quick settings (about 5 minutes). **What ships** is a manual run with `ship` ticked: upstream's full release profile, artifact `xgview-mtc-windows-x64-ship`. Don't edit the upstream script.
- Locally, if needed: Rust at or above upstream's `rust-version`, `VCPKG_ROOT` with `ffmpeg:x64-windows`, and `LIBCLANG_PATH`.
- Ship the same FFmpeg build upstream uses unless there's a reason not to. Check that its licence (LGPL or GPL) is acceptable before changing it.

## MTC patches

| ID | What | Status | Acceptance |
|---|---|---|---|
| F1 | **Night mode:** black chrome, dim red labels, a video dimming slider (shader or overlay alpha), hotkey `N`, optional schedule built on `blackout.rs` | This round | Toggling costs < 1 % CPU. The setting persists. Readable at arm's length in a dark room. |
| F2 | **Memory:** profile first. Candidate: scale to the tile's on-screen size before the RGBA conversion, re-scale on magnify or resize, cap pool depth | Later, if the pilot shows the viewer over budget | 12 sub-stream tiles under the agreed budget (target < 500 MB, down from ~934 MB), no visible quality loss, no added latency. Offer upstream. |
| F3 | **Crew screen:** `mtc.ui` in `xgvconfig.json` says whether there is a bottom bar (with the author's name on it), which buttons the top bar has and in what order, and which of `layout`, `magnify` and `swap` skip the PIN. Written by the deployment layer; without the section everything is stock. Names: `layouts`, `save_layout`, `pages`, `minimize`, `fullscreen`, `settings`, `add_devices`, `lock` (`night` comes with F1). Removing a button only takes the button away: `F1`, `F2` and the right-click menu are still there, so a crew screen needs a PIN | This round | The section survives a save. The bar shows the listed buttons in order. With a PIN set, Settings, adding and deleting cameras ask for it; freed functions don't. Full screen still hides the bar. |
| F4 | **Branding:** "Lookout" window title and icon under `mtc` | Later (product name undecided) | Upstream branding unchanged with `mtc` off. |
| F5 | **NVR status on tiles:** "Camera offline (NVR)" from the deployment agent's local status endpoint | Later, optional | Changes within 60 s of the camera dropping; the viewer is unaffected if the agent is down. |
| F6 | **Sealed camera passwords:** `password` (and `mse_password`) stored sealed in `xgvconfig.json` as `"dpapi:v1:" + base64(blob)`, where the base64 is the standard alphabet, padded, and the blob is `CryptProtectData` over the UTF-8 password with `CRYPTPROTECT_LOCAL_MACHINE` and the entropy `xgview mtc camera password v1`. Machine scope, so the SYSTEM-run deployment can write it and the crew user's viewer can open it. This format is a contract with the deployment layer; change it only as `dpapi:v2:`. Clear-text values from older files are read, and sealed on the next save | This round | No clear-text password in `xgvconfig.json`, `.prev`, `.bak`, exports or logs; a sealed config copied to another PC doesn't open there; upstream behaviour unchanged with `mtc` off. Offer upstream as an option. |
| F7 | ~~Camera swap~~ | **Dropped**: stock click-and-drag is fine | n/a |
| F8 | **Save layout:** with `save_layout` on the bar, grids and camera positions are a draft until it is pressed; an unsaved draft is gone after a restart. Everything else saves at once, as stock. Without the button layouts save at once too | This round | A saved layout survives a restart, an unsaved one doesn't, and another setting changed meanwhile is kept. |
| F9 | ~~Snapshot of the main stream~~ | **Dropped**: not important for the crew | n/a |
| F10 | **Pause when minimized:** a switch on the Display tab, `pause_when_minimized` (off by default; the deployment layer turns it on). After 10 s with every window minimized, suspend every channel through the path the blackout schedule uses, then trim the working set. Never while someone is listening to a magnified camera or talking to one; on restore, resume. The switch is the version offered upstream, only the trim is ours | This round | Within 15 s of minimizing: no RTSP sessions open, CPU near 0, private working set well below the streaming level (numbers in the PR). Pictures back within 5 s of restore. An Alt-Tab under 10 s drops nothing. Offer upstream. |

## Measuring

- Release build only, on a real pilothouse PC or one of the same model.
- Sample the private working set, GPU shared memory, handle count and CPU every 5 s to CSV for 1 h, at 1×1, 12 tiles and 16 tiles, all on sub streams; then with one tile magnified. Write the results in the PR next to the same run on the upstream tag.

## Don't

- Don't change the config file format in ways upstream would reject. If MTC needs extra fields, add `#[serde(default)]` fields under an `mtc` sub-object.
- Don't touch the Android, macOS or Linux code paths except to keep them compiling.
