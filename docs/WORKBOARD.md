---
title: "Git Manager - Active Workboard"
description: "Source-managed clone replacement and bounded package release checklist."
version: "1.729.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/workboard.md
  - ../kit/rules/testing.md
  - ../SECURITY.md
  - ../CLI-GUIDE.md
  - ../CHANGELOG.md
last_updated: "2026-12-07"
---

# Workboard

**Updated:** 2026-12-07

**Primary program:** `source-managed-clones`

**Rules:** [workboard lifecycle](../kit/rules/workboard.md).

## Active program

**Goal:** Make registered linked clones usable as editable, source-managed copies:
no in-app commits or Push while linked; explicit source replacement when local
state differs; preserve non-overlapping local files. Detach enables independent
development and stops source updates.

**Implementation draft:** This replaces the earlier narrow legacy-metadata repair
program. The current uncommitted code enables only explicitly requested source
updates; no installed app was replaced and no phase is shipped or committed.
Testing user history is restricted to disposable copies.
The [superseded evidence](./plan/archive/clone-repair-superseded-2026-12-03.md)
is archaeology only; none of its phases or mutation procedures remain active.

**Current baseline:** The dirty, uncommitted implementation retains
private clone identity, no automatic metadata commits, linked Push protection,
safer clone staging/destination ownership, signed-out linked Refresh, README
preservation, archive support, and advisory divergence/recovery checks.
Do not revert these wholesale or describe them as released. Source replacement,
commit/Detach guards and Local only marks are implemented. The redundant source
approval UI is superseded by the one-click correction below.
A fresh disposable legacy copy updated from `faf08b6` to verified source
`8609195`, retained all four local-only files (including worklist), repeated as
current, refused linked commit, allowed detached commit and refused unsafe
Restore Link. Original file checksums are unchanged. Final focused backend/recovery
group: 484 passing; UI/source-update group: 140 passing. Isolated Debian packaging,
pre/post certification, payload inspection and exact packaged-app smoke passed.
Packages are available under `packaging/`, not installed. This is not a full-suite
result; existing warning/deferred issues remain recorded below.

**Owners on behavior change:** [CLI-GUIDE](../CLI-GUIDE.md) for user actions,
[SECURITY](../SECURITY.md) for trust/data-loss boundaries, archive/clone-state
schema owners where affected, and [CHANGELOG](../CHANGELOG.md) in the same change
set. This board is an execution plan, not the shipped product contract.
**Optional annex:** none.

## Decisions

| Decision | Required implementation boundary |
|----------|----------------------------------|
| Linked means source-managed | Editing is allowed; every in-app commit path and Push refuses with an explanation and Detach guidance. UI disabling alone is insufficient. Ordinary repositories remain unchanged |
| Push access is an ordinary repository | When an explicit repository list, or the live About body while signed-in Repository Management is open, reports push permission for the saved source, delete the private clone record and keep remotes. Commits and Push then use the ordinary paths, and a pending change shows the file lists. A response without push permission stays linked. The About cache cannot grant push. Detach still removes remotes and still blocks pushes to the old source. No socket on repository open, GitHub tab selection while that page stays closed, a timer, or FileMonitor |
| Detach means independent | Commits become available; source Refresh/Pull/replacement stops. Preserve files, history and source identity without an automatic commit. Existing Restore Link must not silently re-enable updates over independent work |
| External commits are expected | Detect local-only history and raw staged/worktree differences; do not classify commits as disposable from messages or authors. The explicit Update from source click authorizes replacement, with recovery preserved first |
| Source authority is explicit | One click aligns the current branch and index with the verified source commit and restores source-owned paths. A fresh fetch that already matches HEAD returns current without replacing local edits or requiring replacement-only API evidence |
| No merge machinery | Do not merge, rebase, cherry-pick, synthesize commits, or continue an automatic Push after a linked update |
| Local-only means absent from target source tree | Preserve current disk contents at non-colliding paths, including ignored/hidden files and files previously committed locally. Formerly tracked local-only files become untracked; existing ignore rules can still hide them from Git status |
| Source deletion is not local deletion | If a file is absent from the new source but still present locally, retain it as Local only. Explain this explicitly; old source files can remain on disk. A source rename can therefore leave the old path as Local only |
| Path collision is not simple overlap | A regular local file at a source-file path can be replaced after backup and confirmation. A file/directory, symlink, nested repository or unsupported type collision refuses with the exact path; never recursively delete it |
| Local-only display | Linked clones show a green name and a Local only icon in Files, with no change dot and no uncommitted color on a folder whose only changes are local-only. The repository list and Repository Center keep the clean status icon when every change is local-only. A source-file edit still shows uncommitted changes. The mark uses the verified source tree, not merely Git untracked status. Respect Files visibility/ignore settings; do not expose ignored data automatically or conflate the mark with staging |
| No unverified source fallback | Use checked saved source, configured branch and verified fetched target; revalidate before apply. Never substitute arbitrary HEAD, changed origin or stale tracking data. No new background network polling |
| Preservation precedes replacement | Preserve old committed history and all staged/disk data about to be overwritten. Backup-ref-only preservation is insufficient. If backup, verification or disk-space checks fail, make no replacement writes |

## Ordered phases

Status: `open` not started; `active` current; `blocked` external prerequisite;
`done` verified/shipped with recorded commit; `cancelled` dropped; `deferred` parked.
The implementation phases are co-integrated active drafts until an authorized
commit records shipment; no commits are authorized. Local package verification
is complete; neither installation nor shipment is implied.

| ID | Work | File | Draft | Status | Commit | Exit criterion |
|----|------|------|-------|--------|--------|----------------|
| clone-policy | Map routes and specify linked/detached guards and source ownership | `src/worktree/clone_record.rs` | verified | active | — | Enumerate commit, amend/resolution, link, update and both UI routes; record named fail-first assertions before fixes |
| clone-compare | Build one read-only source/local comparison and replacement preview | `src/git/source_update.rs` | implemented | active | — | Exact target, local commits, staged/disk changes, retained paths and blocking collisions shown without replacement writes |
| clone-preserve | Implement verified preservation and bounded interruption handling | `src/git/source_update.rs` | implemented | active | — | At-risk data recoverable, app/editor writes excluded, backup location reported, incomplete attempts block another replacement |
| clone-replace | Apply source-owned paths and align branch/index/link baseline | `src/git/source_update.rs` | implemented | active | — | Confirmed exact target applied; local-only contents preserved and untracked; no merge/commit/Push; actual partial state reported on failure |
| clone-ui | Wire one-click updates into both routes and add Local only marks | `src/app/window/staged_chooser.rs` | implemented | active | — | Same operation in open-repo and catalog routes; correct original repo identity after async work; preserve retained buffers and accessible file labels |
| clone-verify | Prove end-to-end behavior, migration and archive round trips | `src/git/source_update_tests.rs` | verified | active | — | Focused fixtures and disposable real legacy clone pass; original user clone unchanged; backup/restoration demonstrated |
| clone-release | Integrate contracts and deliver verified Debian packages | `packaging/linux/debian/deb13/build-deb.sh` | verified packages | active | — | Declared gates, isolated packaging/certification, package GUI smoke and known limitations recorded; no claim of full-suite success |
| clone-build-cleanup | Remove five development-build dead-code warnings | `src/worktree/` | verified | active | — | Remove obsolete classifier/tooltip/single-item trash wrapper, gate regression-only Pull helpers, preserve production safety tests and verify release compile plus declared gates |
| clone-source-diagnostics | Preserve source verification failure causes and show readable guidance | `src/worktree/clone_refresh.rs` | verified | active | — | Rate-limited, unreachable and changed source refusals stay non-destructive; both update routes show actionable details without weakening source checks |
| clone-one-click | Replace redundant approval with direct updates and normal current state | `src/app/window/staged_chooser.rs` | verified | active | — | Shared current button disabled after a successful check; already-current fetch is success, not API failure; both update routes apply directly with backups, locks and unsaved-buffer refusals |

## Execution boundaries

1. **Map before changing behavior.** Trace all commit entry points, including
   resolution commits, through shared Git-layer guards. Keep ordinary-repository
   behavior intact. Plan explicit handling of Restore Link after Detach: require
   a fresh comparison and confirmation; never silently reactivate source updates.
   Malformed clone metadata must refuse destructive actions, not imply detached.
2. **Compare one exact source snapshot.** Explicit update fetches first. Bind the
   internal plan to repository identity, saved source/branch, target OID, local
   HEAD, index, clone state and affected disk paths. Fetch can update
   objects/tracking refs even if replacement refuses. Missing objects,
   unavailable source evidence or changed inputs cause refusal, not automatic
   retries or an unverified apply. A genuinely current fetch makes no replacement.
3. **Authorize replacement once.** The Update from source click authorizes
   replacement, including staged/disk overlaps and local-only history. The
   tooltip and CLI guide describe this; no extra approval dialog or checkbox.
   Internally compare exact source paths, retained local-only files and
   collisions before any mutation. A current fetch preserves local edits
   rather than treating unchanged upstream as permission to overwrite them.
4. **Back up before mutation.** Keep a unique verified old-tip ref plus private
   recovery data for original index/staged blobs, clone state and every disk
   file to be overwritten. Do not copy credentials or raw remote configuration
   into logs. Verify readable backup contents and durability before proceeding;
   disclose that file backups may contain sensitive local content. Unsaved editor
   buffers must be saved or explicitly discarded by their owner before apply.
5. **Keep the safety scope finite.** Reuse proven app coordination, source checks
   and raw-file validation where appropriate, not the obsolete legacy classifier.
   Initially refuse active Git operations/conflicts, bare/linked worktrees,
   submodules, unsupported index formats/flags, symlinks/hard links and
   unsupported checkout filters/conversions with actionable reasons. Do not
   execute hooks or external filters. Inspect hidden/ignored collision paths.
   Preserve existing Git locks; do not infer ownership from age or PID.
6. **Apply only under the verified plan.** Coordinate current app instances and
   editable buffers for the whole operation, verify Git/ref/index locks, recheck
   inputs, then update source-owned paths and branch/index coherently. A blind
   hard reset or clean is not the algorithm: either can delete local-only data.
   Retained local-only staged/committed files must leave the index without their
   disk contents being removed. Preserve local-only deletions as absence.
   User must stop external writers; disclose that the app cannot enforce this.
7. **Verify before success.** Branch/index equal the verified target; source-owned
   bytes/modes match it; retained files match pre-operation contents; link/source
   and baseline survive; linked commit/Push guards still apply. Local-only files
   can legitimately leave Git status dirty. Refresh Files labels and archive
   freshness from the completed state, not from stale pre-update caches.
8. **Handle failure without building a repair framework.** Record sufficient
   intent and actual state to identify an incomplete operation, preserve backups
   and block further conflicting actions. No automatic replay, rollback, forced
   reset or Git-lock deletion. Report what changed and where recovery data lives.
   A tested manual recovery path is acceptable initially; general automatic
   recovery for arbitrary histories is outside this enhancement.
9. **Retire obsolete work deliberately.** Stop adding legacy-message classifiers
   and the old six-stage repair UI. Review existing experimental helpers and tests
   for reuse/removal as their callers change; do not delete functioning write
   guards or bypass a pre-existing unfinished journal. Existing journal artifacts
   remain preservation-only until independently verified recovery is possible.

## Required acceptance cases

Name concrete tests and flipping assertions before each fix, then demonstrate
isolated assertion-level failure and repeated passes per
[testing policy](../kit/rules/testing.md). Do not count setup failures or zero tests.

| Case | Required outcome |
|------|------------------|
| Fresh public clone; signed-out source update | Correct link/baseline, no app-generated commit; latest source applied through both product routes |
| Linked commit attempts and Detach | Git-layer refusal from every commit path while linked; detached commit works and source update refuses; ordinary repos unchanged |
| External local commits, including legacy metadata | One-click replacement retains old history and matches source, independent of commit signatures |
| Staged/unstaged source-path edits and local deletion | One click preserves distinct staged and disk versions before applying source |
| Already-current clone, including local edits/files | Known-even button is disabled Up to date; a successful current fetch preserves staged/disk bytes and avoids the replacement-only API lookup |
| Local-only committed/untracked/ignored files; upstream deletion/rename | Current non-colliding files survive byte-for-byte, leave index as needed and display Local only when visible |
| File/directory collision or unsupported state | Exact-path refusal before replacement; no recursive cleanup or lost sentinel |
| Stale preview, unsaved buffer, second app instance | Refusal or fresh review; no silent buffer loss; retained buffers have an explicit safe close lifecycle |
| Injected failure/interruption at actual mutation boundaries | No false success; backup readable, incomplete state detected after restart, manual recovery demonstrated |
| Archive/restore | Source/link baseline, preserved local-only work and required backup history survive; incomplete-operation archive refuses unless explicitly supported |
| Real legacy history | Use only a disposable copy of `~/code/CachyHyprDark`; verify source files, old history, local worklist, repeat update and original-clone checksums/refs |

## Wrap-up and release checks

Keep these necessary steps; do not reopen unrelated feature work.

| Check | Required evidence before calling the package usable |
|-------|----------------------------------------------------|
| Preserve earlier clone fixes | Existing-staging refusal, destination replacement protection, no metadata commits, README preservation and private-state migration regressions pass |
| Keep archive and detached workflows | Focused archive/link round trips, ordinary Pull/commit and Detach/Restore Link controls remain correct after policy changes |
| Close rewrite proof gaps | Revalidate reused tests against new semantics; remove only superseded expectations. Old passing advisory tests do not prove replacement |
| Declared gates | `cargo fmt --check`; kit Clippy command in `kit/RULES.md`; `cargo audit --no-fetch`; declared pylint and Bandit commands |
| Behavioral validation scope | Focused Git, clone, editor, Files and product-route tests. Respect the user's existing no-full-suite-rerun instruction; record that limitation rather than claim `cargo test --all-targets` passed |
| Package delivery | Build via the documented Debian recipe in an isolated source copy so tracked certification files are not overwritten; pre/post certification and lintian error gate; inspect payload and smoke the exact packaged binary's clone/update/Detach UI |
| Release handoff | List package paths/version, install status, verified scenarios, known exclusions and recovery instructions. No install or git commit without authorization |

## Progress log

- 2026-12-07: package version is 0.6.6. Existing `.deb` files were not rebuilt.
- 2026-12-07 follow-up: the title-bar total matches the Local branches button height and stays unfilled until hover. The short id copies the full commit id. Choosing the date or subject opens History on that commit. Focused tests only; no full suite, package, or commit.
- 2026-12-07 follow-up: the title-bar panel is one fixed width. Last commit: labels the date. All changes is the only list, so the total is not repeated. Counts share one right edge. A cut-off path shows its full name. Rows use the standard button height. Focused tests only; no full suite, package, or commit.
- 2026-12-07 follow-up: hovering the title-bar worktree total washes the figures. A click opens the last commit, Copy, Recent changes, and All changes. A path opens on Files. All changes fills the preview in one scroll. Copy places that full diff on the clipboard. Conflicts left out of the total stay out of the list, the preview, and the paste. Focused tests only; no full suite, package, or commit.
- 2026-12-07 follow-up: the title bar, to the right of Local branches, shows one total of the worktree against the last commit. A line staged and then edited again is counted once. The total is hidden when there is nothing to count. Focused tests only; no full suite, package, or commit.
- 2026-12-07 follow-up: switching to GitHub leaves the changes list where it was. A row does not jump up under Repository Management. Focused tests only; no full suite, package, or commit.
- 2026-12-07 follow-up: line counts use a monospace face, a / between the figures, and a shared right edge. Hover icons keep their gap. Focused tests only; no full suite, package, or commit.
- 2026-12-07 follow-up: each Unstaged or Staged file shows added and removed lines, green + and red −. Unstaged is measured against the staged copy, and Staged against the last commit. Edit, stage, unstage, discard, and stash appear while the pointer is on that file. Focused tests only; no full suite, package, or commit.
- 2026-12-07 follow-up: a long Unstaged, Staged, or Conflicts list keeps every path and draws only the rows on screen, plus a short margin. Stage all, commit, the counts, and keyboard movement still include every file. Focused tests only; no full suite, package, or commit.
- 2026-12-06 follow-up: Repository Center groups signed-in GitHub repositories by owner. The signed-in account is first, then other owners by name. Linked clones stay under Clone from GitHub. Focused tests only; no full suite, package, or commit.
- 2026-12-06 follow-up: `./src/build/run-dev.sh` compiles through Meson, and that build option still injected the old GitHub App client ID over the shipped OAuth App ID. The option is now empty, so the built-in ID is used. No full suite or commit.
- 2026-12-06 follow-up: Sign in requests the OAuth App `repo` scope and ships that app's public client ID. An existing keyring token is unchanged until Sign out and Sign in. Focused tests only; no full suite, package, or commit.
- 2026-12-06 follow-up: a signed-in Repository Management About response with push permission drops the private clone record and keeps the remote, including when that repository is missing from the signed-in list. A pending change then leaves Repository Management. The About cache cannot grant push. Focused tests only; no full suite, package, or commit.
- 2026-12-06 follow-up: a repository list row with push permission drops the private clone record and keeps the remote, so commits and Push use the ordinary paths. Read-only rows stay linked. Focused tests only; no full suite, package, or commit.
- 2026-12-06 follow-up: package version is 0.6.5. Existing `.deb` files were not rebuilt.
- 2026-12-06 follow-up: Local only files on a linked clone no longer paint the uncommitted status icon in the repository list or Repository Center. A source-file edit still does. Focused test only; no full suite, package, or commit.
- 2026-12-06 follow-up: Archive & Close on a linked clone packs the same non-ignored files as Archive locally, including files that cannot be committed, then closes. Ordinary repositories still ask for a commit. Focused test only; no full suite, package, or commit.
- 2026-12-06 follow-up: restoring an archived linked clone left `.git/git-manager` group-writable, so the source fetch was refused and the GitHub tab showed “The source repository can't be reached.” Restore now seals that directory owner-only. Focused test only; no full suite, package, or commit.
- 2026-12-03 one-click fail-first evidence: both current-fetch route tests failed
  alone twice at their successful-result assertion (0.04–0.05 s), the known-current
  button failed alone twice at its disabled-action assertion (0.06–0.07 s), and
  the direct-update test failed alone twice before GTK pumping because the old
  dialog left no Pulling operation (0.32 s). The transport-injection seam retained
  the original dialog behavior for these proofs; it is not a mocked apply path.
  Logs are in the session's `files/source-verification/` workspace.
- 2026-12-03 one-click update correction: user explicitly approves removal of
  the source-update dialog and checkbox, including for registered clones with
  local changes. Preserve source verification, complete recovery and editor
  safeguards, not the redundant approval step. No new automatic network checks.
  A successful same-fetch observation equal to current HEAD means no update:
  preserve local edits and avoid the replacement-only API request. Unknown or
  failed checks must never be labelled current. Shared known-even buttons must
  show disabled Up to date, including clones with local-only files.
  Named fail-first assertions, run alone twice before their fixes:
  `current_source_update_does_not_require_api` and
  `current_source_continue_does_not_require_api` require successful unchanged
  checkout with zero API calls; `linked_current_disables_update` requires no
  enabled update action; `source_update_starts_without_confirmation` requires
  an immediate Pulling state before pumping GTK, then verified target application
  and recovery preservation. Retained unsaved conflict Result must refuse,
  not be silently discarded. Both UI completion paths must report current
  normally and refresh their cached state after replacement.
- 2026-12-03 source verification diagnostics verified: all three named
  fail-first regressions passed alone twice after the fix. The focused
  protocol/source-update/clone-route/UI group passed 119 tests (5.68 s), including
  exact-ref checks, typed mismatch refusal, selectable scrollable diagnostics,
  default Close and unchanged ordinary Pull. Pre/post certification passed all
  declared gates; the development release rebuild finished in 39.79 s with no
  compiler warnings. Both initial/continue routes retain the actionable error;
  the before-apply check reports the same reason before backup or mutation.
  CLI-GUIDE, SECURITY and CHANGELOG were co-updated. No user clone was changed,
  no full suite was rerun, and no package was rebuilt, installed or committed.
  GitHub's exhausted anonymous quota remains an external prerequisite: wait
  for its reset and explicitly retry; no polling or verification bypass added.
- 2026-12-03 source verification diagnosis: the exact anonymous GitHub ref
  endpoint for the recently opened public clone returned HTTP 403 with
  `X-RateLimit-Remaining: 0` (60 requests per hour). Its reported reset was
  20:08:34 local time. No user clone was fetched, edited or replaced during
  diagnosis. The application currently discards this HTTP failure and reports
  generic unavailable/changed source evidence in a truncated toast.
  Planned fail-first assertions:
  `rate_limited_source_update_reports_cause_without_replacing` and
  `rate_limited_source_continue_reports_cause_without_replacing` require a
  rate-limit explanation while HEAD/index/disk/clone state stay unchanged.
  Run each alone twice before replacing the lossy lookup path. Keep anonymous,
  redirect-disabled source corroboration and before-apply verification mandatory.
  Both UI routes must show a readable, cancel-only diagnostic; no automatic
  retry, background polling, credential fallback or unverified checkout.
  `source_update_apply_rate_limit_preserves_checkout` additionally requires
  the second exact-ref check to report rate limiting before creating a backup,
  journal or replacement. Its error-text assertion must fail twice in isolation
  before changing apply's source lookup.
  Fail-first evidence: both route assertions failed alone twice with the
  generic unavailable/changed message (0.05–0.06 s); the before-apply assertion
  failed alone twice with its generic changed/unverifiable message (0.01 s).
  Logs are in the session's `files/source-verification/` workspace.

- 2026-12-03 warning cleanup: reproduced all five reported `dead_code` warnings
  with `meson compile -C build`. The old history classifier and disabled-Push
  tooltip have no production callers; remove them and their obsolete assertions.
  Keep the two already-fetched Pull entry points only under `cfg(test)`, where
  they exercise refusal/continuation regressions. Migrate single-item trash
  tests to the production batch restore route and remove its unused wrapper.
  No warning allowances or runtime-policy changes are introduced.
  Final `meson compile -C build` reports zero compiler warnings (39.95s).
  All 263 focused clone, Push, continuation, staged-chooser and trash-restore
  controls pass (5.91s). The normal development pre/post certification sequence
  passes every declared gate and ELF/strip check, without launching the GUI.
  Audit retains its five previously allowed dependency warnings. Certificate
  pairs were regenerated normally; their prior contents are saved in session
  `files/warning-cleanup/`, with before/after build and focused-test logs.
  The existing `.deb` files predate this cleanup and were not rebuilt.
- 2026-12-03 cleanup baseline exposed one outdated Push-guard test (8 pass,
  1 fail): `linked_clone_still_allows_commit_and_pull` still expected linked
  commits to succeed. Migrate that test to assert the current linked commit and
  unconfirmed Pull refusals, preserving an external Git commit as fixture input.
  Actual Restore Link guards retain independent disk/index/history coverage.
  Focused verification and declared gates passed as recorded above; no
  full-suite rerun, installation or commit.

- 2026-12-03 delivery: `packaging/git-manager_0.6.0_amd64.deb` (local uncommitted
  build) and optional `packaging/git-manager-nautilus_0.6.0_all.deb` are ready.
  Neither was installed. Source, logs, certificate pairs and GUI results remain
  in session `files/source-managed-release/`; tracked worktree certification
  outputs were not regenerated by this build.
- 2026-12-03 final package pre/post certificates report `OverallPass=true`:
  Rustfmt, kit Clippy, offline audit, pylint, Bandit and post-build ELF
  RELRO/BIND_NOW/PIE/strip checks all pass. Audit retains five allowed warnings;
  Clippy retains non-denied warnings. Lintian's error gate passes both packages;
  core retains an AppStream metadata-validation warning. Installed recovery
  guides match the current canonical files; both package payloads were inspected.
- 2026-12-03 exact packaged binary smoke passed on a private nested X11 display,
  private bus/settings and disposable projects folder, without installation.
  Public Clone fetched `8609195` and stored its baseline without a commit.
  Catalog Cancel preserved an overlapping README edit; the replace button was
  disabled until stopped-writers confirmation. Both catalog and open-repository
  replacements restored source bytes, retained a Local only sentinel, created
  completed private backups and required no Git author identity. Files exposed
  the textual Local only mark; Detach cleared it and preserved HEAD/files.
  Linked staged Commit stayed disabled, detached staged Commit became enabled
  after local refresh, safe Restore Link confirmed, and independent staged work
  then refused Restore Link without loss. No GUI test commit was created.
  Initial private-session startup encountered the host portal/keyring service;
  the smoke bus allowed accessibility only, avoiding shared desktop services.
  All task-owned GUI/display helpers were stopped. Original clone checksums
  still match; its sole status entry remains the pre-existing worklist directory.

- 2026-12-03 packaged UI found an unnecessary Name/Email prompt before linked
  source updates in both Pull entry points. Planned regression:
  `source_update_does_not_write_git_identity` asserts a linked update continuation
  runs without copying remembered identity into repository config. Demonstrate
  the config assertion failing twice through the shared Pull identity gate, then
  bypass identity only for valid linked state; ordinary Pull retains its gate.
  The named config assertion failed twice (0.31s each) and passed twice
  (0.29/0.31s). Both catalog and open-repository entry points now use the gate.
  The isolated package was rebuilt and the packaged UI smoke completed afterward.

- 2026-12-03 final focused verification: 484 backend, clone-policy, update,
  archive and journal controls passed (5.03s); 139 UI/source-update controls
  passed (9.49s), including the updated live-clone action caption. After the
  packaged-smoke identity fix, the expanded UI group passed 140 tests (10.00s).
  Rustfmt passed. No full-suite rerun or install.

- 2026-12-03 proof evidence: Restore Link's tracked-edit refusal failed twice
  at its named assertion (0.01s each) without the preflight and passed twice with
  it. Ahead-only source action failed twice (0.10/0.12s), then passed twice
  (0.14/0.11s). Unconfirmed linked checkout failed its refusal assertion twice
  (0.05s), then passed twice (0.06/0.05s). The ordinary I/O-failure regression
  remains an ordinary-repository test, not permission to bypass linked preview.
- 2026-12-03 preservation evidence: archive recovery assertion failed twice
  (0.02s), passed twice (0.02s) after collecting/fingerprinting private recovery
  data. Manual recovery passed at all five injected boundaries twice
  (0.05/0.04s). Existing 107 journal controls pass. Full source-update controls
  cover ignored files, staged-only blobs, disk/staged deletion, leases, stale
  metadata/ref/disk, foreign locks, unsupported types and actual baseline-save
  failure; source replacement does not infer a failed apply was non-mutating.
- 2026-12-03 UI evidence: stale Local only assertion failed twice
  (0.33/0.34s); deterministic existing-row checks pass twice (0.32s).
  Cancel/default-close preserves post-fetch index and HEAD; saved-editor close
  releases the lease and dirty buffers retain their contents/lease.
- 2026-12-03 gates: Rustfmt, kit Clippy, offline audit, pylint and Bandit pass
  on the implementation; Clippy has non-denied existing warnings and audit has
  five allowed warnings. Package certification will rerun the declared gates.
  Final focused controls and isolated package smoke are recorded above; no
  full-suite rerun.
- 2026-12-03 real-copy evidence is in session `files/source-managed-release/`:
  `real-copy-test.log`, original checksum list, disposable `legacy-copy/`.
  The one temporary acceptance test was removed from the isolated package source.
- 2026-12-03 stale-ref proof: the migrated
  `source_update_rejects_tracking_change_during_tip_check` assertion failed
  twice (0.06s/0.07s): snapshot revalidation compared the observation to the
  planned OID but not the current tracking ref. Add a current upstream-OID
  comparison to `verify_plan`, then repeat isolated passes.
- 2026-12-03 bypass proof plan: `linked_unconfirmed_pull_refuses_file_deletion`
  fetches a real upstream deletion and calls the lower, already-fetched Pull
  route; it must refuse without deleting the old file. Demonstrate the named
  refusal assertion twice before gating linked fast-forward checkout. Only the
  verified source-preview/apply route may write a linked checkout.
- 2026-12-03 UI proof plan: `local_only_marks_follow_link_state_without_row_changes`
  asserts the same Files row loses green/text after Detach and gains it after
  Restore Link. First show the stale-mark assertion fail twice, then update
  existing-row chrome. Editor controls exercise dirty refusal and saved-buffer
  lease release without pumping autosave. Source updates must remain reachable
  when the card's ordinary action would be Stage Dirty.
- 2026-12-03 preservation proof plan: `source_update_archive_retains_recovery`
  asserts archive/restore contains the completed recovery manifest, disk/staged
  bytes and backup ref. Run twice before adding recovery members to the archive.
  `source_update_manual_recovery_restores_original` mirrors the documented
  manual recovery procedure at each injected interruption, verifying old branch,
  exact raw index, clone state and disk snapshot before clearing the pending
  marker. It is a new acceptance control, not automatic recovery code.
- 2026-12-03 continuation proof plan: `restore_link_refuses_independent_work`
  asserts Restore Link refuses changed HEAD, staged bytes and raw worktree edits
  while leaving the detached state unchanged; remove only the restore preflight
  for repeated fail-first proof. `linked_ahead_offers_source_update` asserts an
  ahead-only linked card offers an enabled Pull action rather than disabled Push;
  run twice before changing the painter, then twice afterward. Retain the
  independent Git-layer no-Push assertion. Latest implementation compiles with
  `cargo check --tests`; no package or completion claim yet.
- 2026-12-03 replacement proof plan: `source_update_preserves_local_only_and_all_versions`
  asserts a confirmed update succeeds on arbitrary local commits and staged/disk
  overlap, restores source bytes, keeps absent-source files untracked, and retains
  the old tip plus distinct staged/disk backups. `source_update_refuses_stale_or_colliding_paths`
  asserts changed previews and file/directory collisions refuse without replacing
  work. `source_update_failure_keeps_pending_and_backup` injects an error after a
  real file write and asserts restart detection plus recoverable backups. Start
  with non-applying scaffolds, show the named success assertion fail twice, then
  implement and repeat; refusal/failure cases are additional controls.
- 2026-12-03 implementation proof plan: `linked_clone_refuses_both_commit_routes`
  stages a real edit and asserts both Git-layer commit entry points refuse without
  changing HEAD/index, then Detach permits commit. `detached_clone_refuses_source_pull`
  retains a configured remote while marking the clone detached and asserts Pull
  refuses before updating HEAD. Run each alone twice before its guard and twice
  afterward. Existing ordinary commit and Detach controls must still pass.
## Deferred

| Concern | Disposition |
|---------|-------------|
| PDF settings popover | Explicitly deferred by user: intermittent `pdf_settings_gear_sets_zoom_and_leaves_versions_put` failure; no fix claimed and no release claim that it passed |
| Streaming clipboard | Earlier `s3_select_and_copy_during_load` transfer-format failure remains unexplained despite isolated passes; record as known limitation, investigate separately unless reproduced by the clone rewrite |
| Ordinary staged-chooser recovery | Pre-existing partial-restoration risk remains outside the linked replacement route; avoid routing linked updates through it |
| General history repair / automatic recovery | Cancelled as an implementation goal for this enhancement; no arbitrary merge-conflict solver |

## Recently completed

| Program | Ended | Pointer |
|---------|-------|---------|
| Test-failure triage | 2026-11-22 | `d3ab9611`; subsequent intermittent failures remain disclosed above |

## Not on this board

Shipped stack: [PLAN-CONCEPT](./concept/PLAN-CONCEPT.md). Product behavior:
[CLI-GUIDE](../CLI-GUIDE.md). Trust: [SECURITY](../SECURITY.md). Release notes:
[CHANGELOG](../CHANGELOG.md). Historical plans:
[archive](./plan/archive/). No other program is activated by this rewrite.

## Document history

| Version | Notes |
|---------|-------|
| 1.729.0 | Record package version 0.6.6 (2026-12-07) |
| 1.728.0 | Record the title-bar total button box, commit-id copy, and History open (2026-12-07) |
| 1.727.0 | Record the fixed-width All changes panel, aligned counts, and Last commit label (2026-12-07) |
| 1.726.0 | Record the title-bar total panel: last commit, Copy, Recent changes, All changes, and Files open (2026-12-07) |
| 1.725.0 | Record the title-bar worktree total to the right of Local branches (2026-12-07) |
| 1.724.0 | Record that switching to GitHub leaves the changes list where it was (2026-12-07) |
| 1.723.0 | Record monospace line counts, a slash, right alignment, and icon spacing (2026-12-07) |
| 1.722.0 | Record added and removed line counts on Unstaged and Staged rows (2026-12-07) |
| 1.721.0 | Record windowed Unstaged, Staged, and Conflicts lists (2026-12-07) |
| 1.720.0 | Record Repository Center owner sections (2026-12-06) |
| 1.719.0 | Record the dev build no longer overriding the OAuth App client ID (2026-12-06) |
| 1.718.0 | Record OAuth App `repo` scope on device-code sign-in (2026-12-06) |
| 1.717.0 | Record About-body push permission dropping a linked clone record (2026-12-06) |
| 1.716.0 | Record list-row push permission dropping a linked clone record (2026-12-06) |
| 1.715.0 | Record package version 0.6.5 (2026-12-06) |
| 1.714.0 | Record the linked-clone clean status icon for Local only files (2026-12-06) |
| 1.713.0 | Record linked-clone Archive & Close packing uncommitted files (2026-12-06) |
| 1.712.0 | Record owner-only restore of a linked clone's private directory (2026-12-06) |
| 1.711.0 | Record the release-build unused Files mark helpers (2026-12-06) |
| 1.710.0 | Record the linked-clone Repository Management page and the Local only icon (2026-12-06) |
| 1.709.0 | Record the source-update button, linked commit-list, and repository-list animation follow-ups (2026-12-06) |
| 1.708.0 | Track approved one-click clone updates and normal current-state handling (2026-12-03) |
| 1.707.0 | Diagnose anonymous GitHub quota refusal and track source-verification diagnostics fix (2026-12-03) |
| 1.706.0 | Track removal of five development-build dead-code warnings and migration of obsolete regression expectations (2026-12-03) |
| 1.705.0 | Record final focused checks, package certification, exact packaged GUI smoke and uninstalled delivery (2026-12-03) |
| 1.704.0 | Record source-managed implementation, fail-first evidence and disposable legacy-copy acceptance (2026-12-03) |
| 1.703.0 | Replace legacy repair process with source-managed clone enhancement and bounded release checklist (2026-12-03) |
