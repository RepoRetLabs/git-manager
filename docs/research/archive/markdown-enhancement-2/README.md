# Markdown enhancement 2

Archived. `p0` through `p16` are done. The shipped behavior is in `CLI-GUIDE.md` and `CHANGELOG.md`.

Implementation order built from [the observation log](../markdown-enhancement/LOG.md). Each log row is kept in a phase brief. This folder is not L4 and it is not [docs/WORKBOARD.md](../../../WORKBOARD.md).

## Contents

| File | Role |
|------|------|
| [PLAN.md](PLAN.md) | Mission, relations, and the order |
| [WORKBOARD.md](WORKBOARD.md) | Phase status for this order |
| [docs/plan/](docs/plan/README.md) | One brief per phase. The log rows are copied there, not shortened |

## How to use

1. Read `PLAN.md` for why a phase waits on another.
2. This order is complete through `p16`. Live status is [docs/WORKBOARD.md](../../../WORKBOARD.md), which has no active program.
3. Open the matching brief under `docs/plan/` before changing code. The brief holds the issue, the explanation, and the recommendation from the log.
