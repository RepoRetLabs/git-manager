# Markdown enhancement plan (local artifact)

This folder holds the mission and the decisions. Live execution is [docs/WORKBOARD.md](../../WORKBOARD.md) program `markdown-enhance-v1`, map [docs/plan/markdown-enhance-v1/OOO.md](../../plan/markdown-enhance-v1/OOO.md).

It follows the spirit of the [repo-kit](https://github.com/shainemeister/repo-kit) WORKBOARD and PLAN patterns (frontmatter, phases, one owner per concern) but lives only here as design artifacts. It is not L4 and it is not the live product workboard.

## Contents

| File | Role |
|------|------|
| [PLAN.md](PLAN.md) | Mission, decisions, architecture, stages |
| [WORKBOARD.md](WORKBOARD.md) | Active multi-phase board |
| [docs/plan/](docs/plan/README.md) | Detailed phase briefs |

## How to use

1. Read `PLAN.md` for the overall shape.
2. Use `WORKBOARD.md` to track which phase is active.
3. Open the matching brief under `docs/plan/` when implementing a phase.

Render sizes and colors stay with the existing color engine. The dated light-theme catalog is [markdown-syntax-parametric-research.md](../markdown-syntax-parametric-research.md). The parser pin and the link-click trust rule stay where they are: `Cargo.toml` and [SECURITY.md](../../../SECURITY.md).
