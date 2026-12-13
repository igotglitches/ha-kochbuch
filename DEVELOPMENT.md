# Development

The add-on is a single container: a Rust backend (axum) that also serves the built Svelte frontend
behind Home Assistant's ingress proxy. This repository contains code only — never recipes or
personal data (`*.cook` is ignored).

## Layout

| Path | Content |
|---|---|
| `repository.yaml` | add-on repository manifest |
| `kochbuch/config.yaml` | add-on manifest (version, ingress, permissions) |
| `kochbuch/Dockerfile` | builds the frontend and the backend, copies both into a slim Debian image |
| `kochbuch/backend/src/` | Rust backend: HTTP routes (`api/`), Cooklang parser (`cooklang.rs`), YAML as PyYAML reads and writes it (`yaml.rs`), scaling (`scaling.rs`), AI capture (`capture.rs`), Home Assistant client (`homeassistant.rs`) |
| `kochbuch/backend/tests/` | API tests (`cargo test`; unit tests sit next to the code) |
| `kochbuch/frontend/src/` | Svelte 5 app (`views/`, `components/`, `lib/` with vitest tests) |
| `scripts/check.sh` | backend format/lint/tests, frontend tests, build, version consistency |
| `scripts/ui_check.py` | Playwright click-through against a fake Home Assistant |

## Data

Everything lives in the add-on's `/data` folder, so it is part of Home Assistant backups:
`recipes/<slug>.cook` (Cooklang with YAML front matter) plus a media folder per recipe,
`pins.json`, `settings.json`, `drafts/` (capture drafts, removed after 14 days) and `trash/`.

## Home Assistant

The backend talks to Home Assistant through the Supervisor proxy (`homeassistant_api: true`).
Capture uses `ai_task.generate_data` with a JSON structure; photos are passed as
`media-source://` attachments from `/media/kochbuch/erfassen` and removed afterwards.

## Setup

Install Rust with [rustup](https://rustup.rs). On Windows use the GNU toolchain plus the
WinLibs MinGW tools (`scripts/check.sh` finds them in the WinGet folder):

```sh
winget install Rustlang.Rustup BrechtSanders.WinLibs.POSIX.UCRT
rustup default stable-x86_64-pc-windows-gnu
cd kochbuch/frontend && npm ci && cd ../..
scripts/install-hooks.sh        # runs scripts/check.sh before every commit
```

Backend alone: `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt` in
`kochbuch/backend`; `cargo run` serves on port 8099 (`KOCHBUCH_DATA` sets the data folder).

Run the UI check (Python with `pip install playwright pillow`, then `playwright install chromium webkit`):

```sh
.venv/Scripts/python scripts/ui_check.py ui-shots            # Chromium
KB_BROWSER=webkit .venv/Scripts/python scripts/ui_check.py   # WebKit (Safari engine)
```

## Releases

1. Bump `version` in `kochbuch/config.yaml` and `kochbuch/frontend/package.json` (must match).
2. Add a `## x.y.z` section at the top of `kochbuch/CHANGELOG.md` (user-facing, German).
3. Push to `main`. GitHub Actions runs the tests and publishes
   `ghcr.io/igotglitches/ha-kochbuch-{amd64,aarch64}`; Home Assistant then offers the update.

Code, comments and commit messages are in English; everything the user sees is German.
