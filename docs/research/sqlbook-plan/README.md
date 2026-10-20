# SQL Notebook Plan (local artifact)

This folder contains a self-contained workboard-style plan for the data / SQL notebook tool discussed for the Git Manager.

It follows the spirit of the [repo-kit](https://github.com/shainemeister/repo-kit) WORKBOARD and PLAN patterns (frontmatter, phases, one owner per concern) but lives only here as design artifacts. It is not yet part of a product repository.

## Contents

| File | Role |
|------|------|
| [PLAN.md](PLAN.md) | Mission, non-goals, architecture, stages |
| [WORKBOARD.md](WORKBOARD.md) | Active multi-phase board |
| [docs/plan/](docs/plan/README.md) | Detailed phase briefs |

## How to use

1. Read `PLAN.md` for the overall shape.
2. Use `WORKBOARD.md` to track which phase is active.
3. Open the matching brief under `docs/plan/` when implementing a phase.

All concepts (`.sqlbook` format, Polars engine, RAM intermediates, tools-pane viewer, lightweight helpers) are captured from the design discussion and kept minimal by intent.
