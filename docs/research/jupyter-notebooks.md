---
title: "Jupyter notebooks"
description: "Explore-only workboard row for rendering notebooks against an external Jupyter server."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../WORKBOARD.md
  - ./README.md
  - ../../kit/rules/ai-docs-workspace.md
last_updated: "2026-10-12"
---

# Jupyter notebooks

Status: explore only. Moved off the workboard on 2026-10-12.

Workboard row, moved verbatim:

| ID | Note |
|----|------|
| jupyter-notebooks | Explore only, not a phase. After the bug-fix phase, video support, and the security hardening. The Rust UI renders .ipynb. The execution engine is an external Jupyter server. No Python is bundled. Nothing starts unless an .ipynb is opened and the user opts in to run it. Probe for an already-running server before showing a read-only, cross-platform helper README for installing Python, the Jupyter server, and dependencies. Treat kernel responses as untrusted. Bound message sizes. Use timeouts. Never shell out with unsanitized paths. Localhost-only binding. Pin the connection. Reject unexpected message types. The server keeps running across repository switches, like the terminal and notifications. Switching repos and coming back does not interrupt the notebook. |
