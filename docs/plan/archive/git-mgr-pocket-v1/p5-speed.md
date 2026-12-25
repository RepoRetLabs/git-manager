---
title: "Remedy idle and navigation cost"
description: "Working text for idle CPU, navigation lag, and crash causes in the open repository session."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ../../../resources/cargo.md
last_updated: "2026-12-25"
---

# Remedy idle and navigation cost

Working text for idle CPU, navigation lag, and crash causes in the open repository session.

## Do

Look at CPU use while the window is idle, lag while the user moves through Files and the open repository, and a path that can crash the process. Fix a cost this pass can show. Leave the startup size and the memory the first document keeps for the life of the process alone.

Name the measurement and the change in the progress log when the phase closes. A guess without a measurement does not land.

## Done when

- The pass names what it measured and what it changed.
- An idle window does not keep doing the work that measurement removed.
- The checks named on the workboard pass for this edit.
