# Markdown enhancement plan (local artifact)

Archived. The shipped behavior is in `CLI-GUIDE.md` and `CHANGELOG.md`.

This folder holds the mission and the decisions. `markdown-enhance-v1` is complete. Its map is [archived](../../../plan/archive/markdown-enhance-v1/OOO.md). `markdown-enhance-v2` is also complete and [archived](../../../plan/archive/markdown-enhance-v2/OOO.md). Live status is [docs/WORKBOARD.md](../../../WORKBOARD.md), which has no active program. [markdown-enhancement-2](../markdown-enhancement-2/README.md) is complete through `p16`. The observation log remains [LOG.md](LOG.md).

It follows the spirit of the [repo-kit](https://github.com/shainemeister/repo-kit) WORKBOARD and PLAN patterns (frontmatter, phases, one owner per concern) but lives only here as design artifacts. It is not L4 and it is not the live product workboard.

## Contents

| File | Role |
|------|------|
| [PLAN.md](PLAN.md) | Mission, decisions, architecture, stages |
| [WORKBOARD.md](WORKBOARD.md) | v1 decision record. Live status is the root workboard |
| [docs/plan/](docs/plan/README.md) | v1 phase briefs |
| [data/icons/Adwaita/](../../../../data/icons/Adwaita/README.md) | Icon files, including the former research asset set |
| [ENHANCEMENTS.md](ENHANCEMENTS.md) | Decision record for `markdown-enhance-v2` |
| [LOG.md](LOG.md) | Observation log. The implementation order is [markdown-enhancement-2](../markdown-enhancement-2/README.md) |

## How to use

1. Read `PLAN.md` for the shipped shape.
2. Use [docs/WORKBOARD.md](../../../WORKBOARD.md) for what is pending.
3. Open [ENHANCEMENTS.md](ENHANCEMENTS.md) for the decision behind a phase.

Render sizes and colors stay with the existing color engine. The dated light-theme catalog is [markdown-syntax-parametric-research.md](../../../../plan/product-road/files-search-v1/markdown-syntax-parametric-research.md). The parser pin and the link-click trust rule stay where they are: `Cargo.toml` and [SECURITY.md](../../../../SECURITY.md).
