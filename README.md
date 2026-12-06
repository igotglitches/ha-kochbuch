# ha-kochbuch

Home Assistant add-on repository: a personal digital cookbook (Cooklang recipes,
cooking mode, variants with three-way merge, back-scheduling, shopping lists).

Add `https://github.com/igotglitches/ha-kochbuch` under
*Settings → Add-ons → Add-on Store → ⋮ → Repositories*.

This repository contains code only — never recipes or personal data.

## Layout

- `repository.yaml` – add-on repository manifest
- `kochbuch/` – the add-on (`config.yaml`, `Dockerfile`, `DOCS.md`, `CHANGELOG.md`)
  - `backend/` – FastAPI app (Python)
  - `frontend/` – Svelte app, built to static files served by the backend
- `scripts/check.sh` – runs all tests and the frontend build (pre-commit hook)
