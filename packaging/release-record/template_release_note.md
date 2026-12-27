---
title: "Release note template"
description: "Blank Keep a Changelog entry. Copy it once per GitHub release and delete every group you leave empty."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ./README.md
  - path: ../../kit/MARKDOWN-STANDARD.md
  - path: ../../kit/rules/versioning-and-git.md
last_updated: "2026-12-25"
---

# Release note template

Blank Keep a Changelog entry. Copy it once per GitHub release and delete every group you leave empty.

**Related:** [index](./README.md) · [markdown](../../kit/MARKDOWN-STANDARD.md) · [versioning](../../kit/rules/versioning-and-git.md)

The shape is [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/). The Debian changelog at `packaging/linux/debian/deb13/changelog` stays a separate file.

## How to copy

1. Copy the block below into `<version>_release_notes.md`.
2. Replace `0.0.0` and `YYYY-MM-DD`. The version has no `v`.
3. Write one bullet per change. Say what a person can see or do.
4. Delete every heading that has no bullets.
5. Leave this page's instructions here. They do not go into the release.

| Group | Use it for |
|-------|------------|
| Added | A new feature |
| Changed | Existing behavior that works differently |
| Deprecated | Still present, and named for removal later |
| Removed | Gone in this version |
| Fixed | A bug |
| Security | A vulnerability. Start with the CVE when there is one |

## Release body

```markdown
# 0.0.0

## [0.0.0] - YYYY-MM-DD

### Added

-

### Changed

-

### Deprecated

-

### Removed

-

### Fixed

-

### Security

-
```

## Tone

Keep a Changelog's own entries are short and ordinary:

- Danish translation.
- Missing periods at the end of each change.
- Unused normalize.css file.

A bullet names the change. It does not explain the file, the draft, or the rule.
