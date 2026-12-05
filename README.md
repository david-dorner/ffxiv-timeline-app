<p align="center">
  <img src="docs/FFXIVTimelineIcon.png" alt="FFXIV Timeline Reborn logo">
</p>
<p align="center">
  <img src="https://img.shields.io/badge/-Rust-CE422B?style=for-the-badge&logo=rust&logoColor=white&labelColor=555555" height="32"> <img src="https://img.shields.io/badge/-GPUI-000000?style=for-the-badge&labelColor=555555" height="32"> <img src="https://img.shields.io/badge/-gpui--component-4A4A4A?style=for-the-badge&labelColor=555555" height="32">
</p>

# FFXIV Timeline Reborn

**FFXIV Raid Timeline and Mitigation Planner**

Local desktop app for building and planning FFXIV raid timelines with drag-and-drop mitigation and boss ability placement. Import timelines to plan a mit sheet for your static, or create your own and share.

![The Canvas view of FFXIV Timeline Reborn showing a timeline with boss abilities and mitigation lanes](docs/screenshot-canvas.png)

*The Canvas view: boss abilities across the top, one lane per mitigation for each job in the roster.*

> **NOTE:** FFXIV Timeline Reborn is a fork of [rmoskwa/ffxiv-timeline-app](https://github.com/rmoskwa/ffxiv-timeline-app) (FFXIV Timeline), ported from the React/Tauri web app to the [GPUI](https://www.gpui.rs) framework in Rust. Planned updates are tracked on the [Issues page](https://github.com/david-dorner/ffxiv-timeline-reborn/issues). Please feel free to offer suggestions (and complain about bugs!)

## Features

### Real-time visual mitigation feedback in the Canvas view

The Canvas view shows mitigation coverage on the timeline as you place it.

### Mitigation planning at-a-glance in the Simple view

The Simple view gives a compact overview of the mitigation plan, and can be exported as an image, optionally limited to a single phase.

![The Simple view of FFXIV Timeline Reborn, one row per boss ability and one column per job](docs/screenshot-simple.png)

*The Simple view: every boss ability as a row, with each job's mitigation in its column.*

### Available mitigations

See the mitigation documentation [here.](docs/mitigation-data.md)

## Quickstart

1. Download the latest installer from the [Releases page](https://github.com/david-dorner/ffxiv-timeline-reborn/releases/latest)
2. Run the installer. It is not code-signed, so Windows SmartScreen may warn that the app is unrecognised: click **More info**, then **Run anyway**.
3. Launch from the Start menu. The app updates itself: it checks for updates on launch and prompts you when a new version is available.

**Requirements:**

- **Windows 10 or 11 (64-bit).** The app is currently Windows-only.

## For Developers

Built with [Rust](https://www.rust-lang.org) and the [GPUI](https://www.gpui.rs) UI framework, using [gpui-component](https://github.com/longbridge/gpui-component) for widgets. State lives in the core crate; persistence is JSON files.

### Setup

1. Install Rust via [rustup](https://rustup.rs). The toolchain is pinned to the `stable` channel in `rust-toolchain.toml`, so rustup installs it automatically on the first `cargo` command. Make sure the `rustfmt` and `clippy` components are present (`rustup component add rustfmt clippy`).
2. Install Microsoft C++ Build Tools: Visual Studio 2022 or newer with "Desktop development with C++", or the standalone Build Tools.
3. Clone the repository and run the app:
   ```
   git clone https://github.com/david-dorner/ffxiv-timeline-reborn.git
   cd ffxiv-timeline-reborn
   cargo run -p ffxiv-timeline
   ```
   First build takes several minutes — Cargo compiles all GPUI and Rust deps. Subsequent runs are fast.

### Commands

| Command | What it does |
|---|---|
| `cargo run -p ffxiv-timeline` | Build and launch the app. |
| `cargo build --release -p ffxiv-timeline` | Release build of the app executable. |
| `cargo test --workspace --locked` | Run all tests (core and app). |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Lint. |
| `cargo fmt --all --check` | Check formatting (`cargo fmt --all` to apply). |

These are the same checks CI runs on every push and pull request (`.github/workflows/ci.yml`).

### Installer

The Windows installer is built with NSIS from a release build:

```
cargo build --release -p ffxiv-timeline
.\installer\build.ps1
```

The installer is written to `installer\build\out`. `installer\sign.ps1` signs the installer for the in-app updater and needs the minisign secret key; it is only used by the release workflow.

## Repo structure

```
crates/
├── core/           ffxiv-timeline-core: domain, bundled mit library, persistence, state (no UI)
└── app/            ffxiv-timeline: the GPUI desktop app (views, dialogs, export)

installer/          NSIS installer script, build and signing scripts
docs/               Logo, screenshot and mitigation data
CONTEXT.md          Project glossary — canonical vocabulary
```

## Logo

Graphics by `Araiyme`

## Licence

MIT. This project is a fork of [rmoskwa/ffxiv-timeline-app](https://github.com/rmoskwa/ffxiv-timeline-app), which is also MIT licensed. The original copyright notice is kept and the fork's copyright is added in [LICENSE](LICENSE).
