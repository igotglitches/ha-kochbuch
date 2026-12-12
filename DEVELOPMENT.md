# Development

The add-on is a single container: a FastAPI backend that also serves the built Svelte frontend
behind Home Assistant's ingress proxy. This repository contains code only — never recipes or
personal data (`*.cook` is ignored).

## Layout

| Path | Content |
|---|---|
| `repository.yaml` | add-on repository manifest |
| `kochbuch/config.yaml` | add-on manifest (version, ingress, permissions) |
| `kochbuch/Dockerfile` | builds the frontend, installs the backend |
| `kochbuch/backend/app/` | FastAPI app: `recipes_api.py`, `capture_api.py`, `shopping_api.py`, Cooklang parser (`cooklang.py`), scaling (`scaling.py`), AI capture (`capture.py`), Home Assistant client (`homeassistant.py`) |
| `kochbuch/backend/tests/` | pytest suite |
| `kochbuch/frontend/src/` | Svelte 5 app (`views/`, `components/`, `lib/` with vitest tests) |
| `scripts/check.sh` | backend tests, frontend tests, build, version consistency |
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

```sh
python -m venv .venv
.venv/Scripts/pip install -r kochbuch/backend/requirements-dev.txt   # bin/ on Linux/macOS
cd kochbuch/frontend && npm ci && cd ../..
scripts/install-hooks.sh        # runs scripts/check.sh before every commit
```

Run the UI check (needs `playwright install chromium webkit`):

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
