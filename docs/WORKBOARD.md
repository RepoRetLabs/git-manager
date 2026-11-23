---
title: "Git Manager — Active Workboard"
description: "Live multi-phase board. Column shape follows repo-kit (Decisions, File, Draft) and keeps Commit. Path stays docs/WORKBOARD.md."
version: "1.638.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/workboard.md
  - ../kit/RULES.md
  - ../CHANGELOG.md
  - ./concept/PLAN-CONCEPT.md
last_updated: "2026-11-22"
---

# Workboard

Open multi-phase work. One program is active at a time.

**Updated:** 2026-11-23

**Primary program:** `test-failure-triage`

**Rules:** [kit/rules/workboard.md](../kit/rules/workboard.md)

| Status | Meaning |
|--------|---------|
| `open` | Not started |
| `active` | Current phase (prefer exactly one) |
| `blocked` | Waiting on a decision |
| `done` | Finished |
| `cancelled` | Dropped |
| `deferred` | Parked |

The board path stays `docs/WORKBOARD.md`. Columns follow upstream [repo-kit WORKBOARD.md](https://github.com/shainemeister/repo-kit/blob/main/WORKBOARD.md) (Decisions, File, Draft) and keep **Commit** plus **Recently completed**.

## Active program

| Field | Value |
|-------|--------|
| **Goal** | Isolate and resolve application test failures without hiding regressions |
| **Base** | Existing working tree and `cargo test --all-targets --locked` baseline |
| **L4 docs to update** | CLI-GUIDE.md or SECURITY.md if shipped behavior changes |
| **Optional annex** | — |
| **Smoke / gates** | Isolated fail-first for behavior fixes; all-target tests; declared style and SAST gates |

### Decisions

| Rule | Owner |
|------|--------|
| — | — |

### Phases

| ID | Work | File | Draft | Status | Commit | Notes |
|----|------|------|-------|--------|--------|-------|
| fixtures | Isolate failures and fix shared test setup | Rust tests | — | done | — | Corrected shared cleanup, fixtures, and expectations; full suite passes |
| behavior | Triage reproducible behavioral failures against contracts | Rust product and tests | — | done | — | Reproducible fixes have isolated fail-first evidence |
| source-asserts | Review source-structure assertions against runtime behavior | Rust tests | — | done | — | Twelve corrected assertions pass individually and in the full run |
| verify | Run all-target tests and declared gates | Repository | — | done | — | Normal and fatal-criticals X11 suites, isolated GNOME Wayland regressions, delayed-frame checks, and declared gates pass; certification verified outside the working tree |

### Failure classification

The counts below refer to the 31-failure X11 baseline. A failed first assertion can conceal later failures; no category proves that all covered product behavior is correct.

| Category | Count | Evidence / next action |
|----------|-------|------------------------|
| Source assertions | 12 | Preview-host switch; file header; undo-map deletion; picker/Worklist; CSS properties; undo/redo visibility and positioning; link helper; list-key binding; Markdown preview rebuild and toggle; empty Files notice. Review against actual call paths and retain behavioral coverage. |
| Compare fixtures / expectations | 3 | Park-load count targets a test-only old path; failed-pick fixture makes the cached left file unreadable instead of the newly loaded file; narrow Tools test forbids the dim that `CLI-GUIDE.md` requires. Correct tests while covering actual failure and tuck behavior. |
| Review fixture geometry | 1 | The review-release test requests 960×760 but waits for an exact 960×760 allocation; the host measures 950×750. Repair the fixture's size precondition, then verify release: it was not reached. |
| Shared process or ordering | 10 | Both helper-hover tests, summary icon layout, both excludes watches, review layout, both link-dialog focus tests, and both preview-registry tests pass alone but fail in the same-backend serial suite. Trace retained GTK state and callbacks; the precise cause is not yet proven. |
| Window-manager dependent | 1 | Replacing one compare side preserves scroll with Openbox but not without a window manager. Validate on a supported desktop before attributing the result. |
| Unresolved GUI | 4 | Link Helper animation; YAML gap; streaming-toolbar offset; compare-header visibility. Investigate fixture geometry and product behavior separately. |

The in-memory-settings full run found three additional scroll failures: returning to a repo and reload scroll passed alone, while `second_file_keeps_the_preview_scroll` failed alone both with and without Openbox. It is a candidate product regression, not yet a proven root cause.

### Progress log (newest first, max ~15 lines)

- 2026-11-22 Link Helper critical proof plan: `link_panel_scroll_does_not_reposition_after_window_unmaps` will open the helper, unmap its window, clear its pointing rectangle, emit the editor adjustment's value-changed signal, and immediately assert that the detached panel was not repositioned. Show that assertion failing alone before guarding the scroll callback, then repeat the isolated pass and the previously critical four-test sequence with fatal criticals.
- 2026-11-22 The scroll regression failed its own detached-panel assertion three times (0.22–0.24s) before the mapped-widget guard and passed three times afterward (0.22–0.25s). The four-test fatal-criticals sequence still fails in a distinct deferred placement callback. Before fixing it, `link_panel_idle_does_not_reposition_after_detach` will open the helper, detach it before its idle runs, and assert that the pointing rectangle stays unset after the queued idle turn.
- 2026-11-22 The idle-placement assertion failed three times before its mapped-view guard (0.30–0.32s) and passed three times afterward (0.29–0.34s); all 19 Link Helper tests then passed together with GLib criticals fatal. Next, `pending_carried_preview_restores_after_window_remaps` will exercise a pending compare preview fill across an unmapped interval and assert the carried offset after remapping and final layout.
- 2026-11-22 The pending-preview unmap/remap test passed four isolated private-X11 runs (0.46–0.49s), preserving the offset after remapping. The offscreen-PDF fixture was calling `close()` twice on the same Adwaita dialog; it now waits for the first close rather than closing again. A new suite run and fatal-criticals check are required after this fixture edit.
- 2026-11-22 The remaining Adwaita critical is a deferred Center card action from a prior test: after its window closed, the callback still dispatched Sign In. Before fixing, `center_action_is_cancelled_when_center_closes` will queue a mock Sign In action, close the Center before the idle turn, and assert that the mock was not invoked. The existing Ctrl+Enter test must use a mock action rather than any network-capable action.
- 2026-11-22 The Center regression failed its stale mock-action assertion three times (0.32–0.34s) before the guard and passed three times afterward (0.32–0.47s). The keyboard test now replaces Sign In with a mock; it and the subsequent About test pass together with criticals fatal. The regression also checks that the same action still runs while the Center is open.
- 2026-11-22 The all-target private-X11/Openbox suite passed 2,105 tests, three ignored, after the popup, Center, and PDF-fixture fixes; the earlier popup and Adwaita criticals did not recur. The test-only window gate now initializes a missing GLib program name once, without overriding an existing name. The affected compare test passes twice with criticals fatal; a full run must verify the shared fixture.
- 2026-11-22 The next all-target run had one failure: `helper_menu_closes_when_the_pointer_crosses_or_leaves` waited exactly 200 ms for a 200 ms leave timer, so the assertion could race the timer. The fixture now waits for each actual menu transition instead of elapsed time. The run emitted no GLib/GTK/Adwaita criticals.
- 2026-11-22 With criticals fatal, the next full run stopped in the picture-preview test on an intermittent `g_signal_handler_disconnect` with handler 0. The test also reproduces it alone intermittently; a diagnostic interposer traced it to GTK's adjustment/frame-clock unmap internals, not a Rust disconnect call. The exact reentrant trigger remains unconfirmed. This stronger diagnostic is not the normal all-target gate and is not being suppressed.
- 2026-11-22 The final normal private-X11/Openbox all-target run passed 2,105 tests, three ignored; rustfmt, kit Clippy, offline cargo-audit, pylint, and Bandit passed. The intermittent GTK teardown critical appeared in this run. A longer captured stack shows it occurs as the picture-preview test's window guard hides the window; GTK unmaps widgets and its internal adjustment/frame-clock callback disconnects handler 0. Do not equate this with a proven application bug or hide it; the frame-starved/native-desktop check and certification regeneration remain open. Clippy emits existing warnings and cargo-audit five allowed warnings.
- 2026-11-22 Interposing adjustment writes shows the reentrant write comes from `hold_open_top` during GTK unmap: it resets the source adjustment inside GTK's own animation cleanup. Before changing it, `opening_source_does_not_reset_scroll_during_unmap` will assert that an unmap-time adjustment change is not rewritten, while a mapped adjustment change still is; prove the former assertion fails alone before guarding the callback.
- 2026-11-22 `opening_source_does_not_reset_scroll_during_unmap` ran alone twice without the guard and failed its assertion at `editor_tests.rs:6742`, reporting an unmap-time offset of 0 instead of 100; the mapped pin assertion passed in both runs. The callback now leaves the adjustment alone when its scroller is unmapped.
- 2026-11-22 The new regression passed twice alone (0.62s and 0.66s); the existing mapped open-top test passed. The previously intermittent picture-preview test passed eight isolated runs with criticals fatal and adjustment tracing enabled, without a traced adjustment write during unmap. This is focused evidence, not yet a full-suite result.
- 2026-11-22 After the unmap fix, the serial private-X11/Openbox all-target suite passed 2,106 tests with three ignored (182.32s); a separate run with criticals fatal also passed 2,106 with three ignored (181.31s). GTK sizing warnings remain. Rustfmt, kit Clippy, offline cargo-audit, pylint, and Bandit passed; Clippy has existing warnings and cargo-audit reports five allowed warnings. Native-desktop and deliberately frame-starved runs are still unperformed; pre-existing modified certification artifacts were preserved.
- 2026-11-22 The three ignored tests also passed individually on private X11: undo restoration (0.13s), short-source opening (2.10s), and the opt-in card capture (5.53s). Card PNGs are in `target/visual/`; no previous manifest existed, so the capture was not compared to a previous run and still needs visual review.
- 2026-11-22 Seven focused scroll, unmap, Center, and Link Helper regressions passed on an isolated headless GNOME Shell Wayland compositor; the pending-fill test also passed there. This is native-compositor evidence, not an interactive physical-desktop review.
- 2026-11-22 GDB deliberately stopped the test process for one second with a carried preview offset pending on a mapped widget, before its restoration tick. The pending-fill test passed twice (1.66s each), and the remap regression passed once (1.71s). The earlier unpaused runs also passed; no production timing was changed.
- 2026-11-22 The source-reload regression also passed twice (2.12s and 2.09s) with its restoration callback deliberately paused in GDB for one second, in addition to its earlier unpaused runs.
- 2026-11-22 Ran the actual certification harness with its output redirected to the session folder, compiled an isolated Meson release, and passed pre/post checks including hardening and strip-check. SHA-256 checks confirmed all four previously modified tracked certificates were untouched; the isolated reports are not replacements for the tracked artifacts.
- 2026-11-22 VTE disassembly shows the critical follows `g_get_prgname()` returning null in the Rust test harness. Supplying a program name under the debugger makes the same fatal-criticals compare test pass. This isolates a harness initialization difference, not a proven product defect. The About and Link Helper tests pass individually with fatal criticals; a four-test Link Helper sequence reproduces the latter in the editor scroll callback.
- 2026-11-23 The serial private-X11/Openbox all-target run passed 2,101 tests with three ignored. Seven scroll and cancellation regressions also passed together on private X11 without a window manager. This is not a native-desktop or frame-starved verification; the run still emitted GLib, GTK, and Adwaita criticals.
- 2026-11-23 Declared rustfmt, kit Clippy, offline cargo-audit, pylint, and Bandit gates passed. Clippy has existing warnings; cargo-audit reports five allowed warnings. The pre-existing modified certification artifacts were preserved rather than regenerated.
- 2026-11-23 The 12 source-structure failures pass individually after correcting bounded scans, selector/property discrimination, and checks for current call paths. Their behavioral assertions remain; a full-suite result is pending.
- 2026-11-23 With fatal GLib criticals enabled, the compare fixture traps on a worker thread inside `libvte-2.91-gtk4.so`, called through GIO's thread pool; no Rust compare frame appears on that stack. This locates the warning outside the compare assertion but does not yet establish its trigger or rule out an application integration issue.
- 2026-11-22 Scroll fix proof plan: `pending_preview_fill_does_not_reset_carried_scroll` will open a real compare pair while a chunked preview fill is pending and assert its saved offset after both fill and layout. The existing `second_file_keeps_the_preview_scroll` and `replacing_one_side_scrolls_only_that_side` remain integration checks. A companion user-scroll/file-switch check must demonstrate that an old restoration cannot override later intent. Run the new assertion alone, without the fix, repeatedly before implementation.
- 2026-11-22 `pending_preview_fill_does_not_reset_carried_scroll` failed its own 0-versus-120 assertion three times (0.74s) before the fix and passed three times afterward (0.72–0.78s). A carried offset is now restored after the pending fill and next layout, and cancelled by preview scroll input or a file switch; two focused tests exercise those cancellations. The original second-file test passed five times in isolation. Seven affected scroll tests together passed six; the source reload test still failed at 35 versus 400 and requires separate investigation.
- 2026-11-22 Reload diagnosis: the test passes three times alone but fails three times following a preview-window test. The loop sees a partial maximum of 35 for three 16ms checks and declares the layout settled before GTK finishes measuring the source. Before any change, `reload_scroll_after_preview_window_closes` will reproduce the whole sequence within one isolated test and assert 400 after the reload; run its assertion repeatedly without the fix. Preserve cancellation by later user/programmatic scrolling and shorter-file clamping.
- 2026-11-22 `reload_scroll_after_preview_window_closes` reproduced the 35-versus-400 assertion in isolation without the fix (the race also passed in other runs). The reload loop now only treats a stable layout as settled when it can contain the saved offset; shorter files still clamp at the existing 1.5s safety deadline. The regression passed six times (0.99–1.02s); all nine reload-scroll tests passed together, including later scroll and file-switch cancellation, and a new shorter-file clamp test passed.
- 2026-11-22 Corrected the failed-pick fixture to make the newly read file unreadable, updated narrow-Tools dim expectations to the GUI contract, and checked that opening Tools does not reload the pair. The legacy park fixture now verifies buffer reuse rather than an obsolete disk load. All three pass on private X11, though two emit an existing GLib `g_utf8_make_valid` critical that still needs investigation. The review-release fixture now waits for a mapped host large enough for the dialog rather than exact window dimensions; its six-dialog release check passes.
- 2026-11-22 GUI fixture findings: Link Helper targeted an off-screen character (target -9); the test now places a visible character and passed three repeats. YAML's synthetic 200px window allocation recorded a 42px request against a stale 34px allocation; resizing the actual window and waiting for that allocation made the narrow/wide assertion pass three repeats. The toolbar compared different filenames; comparing the same filename during and after loading passed three repeats. The compare-header fixture now initializes the normal Tools progress and checks current link wiring; additional obsolete source-window bounds were corrected. These results are private-X11 evidence, not native-desktop verification.
- 2026-11-22 Declared formatting, Clippy, offline cargo-audit, pylint, and Bandit gates passed after the preview-release work. Clippy reports existing warnings; cargo-audit reports five allowed warnings. All-target testing remains failing as recorded below; certification artifacts were not regenerated because they already contain user changes.
- 2026-11-22 After the preview-release fix, the serial private-X11 all-target run reports 2073 passed, 23 failed, three ignored. None of the seven prior `drain_pending` failures recur; other failures remain, including the independent preview-scroll candidate. This is one display-specific run, not proof that all shared GTK state is isolated.
- 2026-11-22 Preview-scroll investigation: `second_file_keeps_the_preview_scroll` asserts that the existing preview scroller remains in the left compare column at its saved offset after opening file two. It fails alone on X11 with and without Openbox. Before any fix, repeat this test alone and identify the offset loss; the same assertion must pass afterward without suppressing animation or altering the fixture's expected offset.
- 2026-11-22 Isolated scroll runs vary: two failures and one pass. Diagnostic runs show the failure when the scroller is moved while Markdown's chunked fill is pending (`scroll_hold` true); completed fills retain the offset. A temporary `pending_preview_fill_does_not_reset_carried_scroll` test failed its offset assertion three times (0.72–0.74s). Cancelling the pending restoration at transfer did not fix it: a value-change backtrace also showed GTK clamping the adjustment during allocation while the rebuilt content was short. The attempted fix and temporary test were removed. The next fix must preserve the offset through both fill and layout, respect later user scrolling and file switches, and repeat fail-first proof before shipping.
- 2026-11-22 Shared-context bisection identifies `source_file_scrolls_with_tools_open` as a predecessor to a failing excludes watch. GDB shows the retained `reveal_parked_previews` idle repeatedly processing an unmarked hidden `GtkLabel`. `preview_release_ignores_unparked_hidden_children` exercised the real Markdown-to-source transition and failed at its own main-preview assertion three times (0.44–0.45s) before the fix; it passed three times afterward (0.45–0.47s). Preview parking now skips already-hidden children and release handles only marked blocks, clearing each marker when revealed. A companion test checks both real parked and independently hidden children. The editor/excludes two-test reproduction passed three times (0.47–0.49s); broader impact remains to be measured.
- 2026-11-22 The preview-release regression now waits for an actual unparked hidden child rather than a fixed delay. With only the release fix removed, its assertion failed three times (0.34–0.36s); with the fix restored it passed three times (0.35–0.37s), and the editor/excludes pair passed three times (0.47–0.52s).
- 2026-11-22 `stream_toolbar_theme_does_not_leak` measures an actual themed widget after GTK applies a rendered frame and checks restoration of the prior Adwaita color scheme. With only the scoped cleanup reverted, its CSS-leak assertion failed three times (0.13s); with the fix it passed three times (0.12–0.13s). The streaming toolbar fixture now holds scoped CSS and restores the previous color scheme; production theme installation is unchanged. The effect on suite-wide failures remains to be measured.
- 2026-11-22 Serial X11 full run after the theme cleanup: 2066 passed, 28 failed, three ignored. Both hover tests pass in this run, but seven `drain_pending` failures remain. Failure counts vary, so one run does not establish that the CSS leak caused the hover failures.
- 2026-11-22 Matching-backend serial X11 full run: 2059 passed, 34 failed, three ignored. All ten tests that passed alone without a window manager failed in the same-backend full run, establishing a process-context difference but not its specific cause. Three extra scroll failures appeared versus the 31-failure baseline: two pass alone with and without Openbox; `second_file_keeps_the_preview_scroll` fails alone on both (0 instead of 165), a candidate regression against CLI-GUIDE's preserved-preview-scroll promise.
- 2026-11-22 Each of the 31 failures ran alone on private X11 with Openbox and in-memory GSettings: 11 passed, 20 failed. Twelve failures are source-text assertions; their first failing checks require test review rather than presuming a product bug. Three more compare tests exercise a cached-file load, an obsolete park path, or a no-dim expectation that conflicts with the current tucked-row contract. Five GUI failures (link animation, YAML sizing, toolbar positioning, compare header, review-host sizing) remain unresolved. Passing alone does not distinguish suite-order effects from the changed window manager and settings backend.
- 2026-11-22 Of the 11 that passed alone with Openbox, ten also passed alone on X11 without a window manager using the same in-memory settings; `replacing_one_side_scrolls_only_that_side` failed without a window manager and passed with one. A matching-backend full run is needed to separate ordering from settings effects for the ten.
- 2026-11-22 Confirmed examples of false source assertions: the picker dismissal is 658 bytes after the toggle (test scans 640); Markdown parsing is 667 bytes into the preview fill (test scans 400); the CSS `overflow` match is a selector name, not a property. The failed Ctrl-click fixture makes the already-open left file unreadable, but the compare path reuses its buffer; the expected failed read is not exercised.
- 2026-11-22 Failure classification underway: run each of the 31 X11-suite failures alone on private X11 with Openbox and an in-memory GSettings backend; compare these diagnostic results with the shared-process suite, then inspect the failing assertions and contracts. This diagnostic environment differs from the original suite and cannot alone prove a product defect.
- 2026-11-22 With all current cleanup changes, the isolated serial X11 suite reports 2062 passed, 31 failed, three ignored. An isolated Openbox window manager makes `fpc_dialog_start_focus_lands_on_button` pass alone; the YAML gap, streaming-toolbar 2px displacement, and obsolete compare-park load assertion still fail alone with Openbox. These probes are not a full native-desktop run.
- 2026-11-22 Latest serial isolated X11 suite without concurrent Cargo: 2059 passed, 33 failed, three ignored; includes the tracking-review cleanup proof. The result remains display-dependent and does not establish a native baseline.
- 2026-11-22 `yaml_animation_setting_is_restored_after_panic` failed three isolated X11 runs (0.09s) at `YAML fixture leaves GTK animations enabled` before the scoped restore, and passed three afterward (0.09s). The original YAML layout test still fails alone on X11 with a 56px gap; restoring the setting does not resolve that separate failure.
- 2026-11-22 `tracking_review_window_closes_after_panic` failed three isolated runs (0.12–0.13s) at `review fixture window survives a panic` before registering the real `present_review` fixture, and passed three afterward (0.11–0.12s).
- 2026-11-22 Migrated direct test-only CSS installations to a shared scoped provider, preserving the existing fail-first color-lookup assertion. The 14 `helper_` tests pass together on X11. The production theme installer is still called in one test and can leak process-wide state; do not conclude all CSS is isolated.
- 2026-11-22 Isolated X11 full run: 2057 passed, 34 failed, three ignored; focus/layout and frame-dependent results differ from the native baseline. After CSS isolation, an X11 run reported 2056 passed, 35 failed, three ignored, but a concurrent Cargo rebuild removed the running test executable and caused the subprocess test to fail. Rerun without concurrent builds.
- 2026-11-22 Diagnostic full suite on private Broadway with `GTK_A11Y=none` hit the 300s process limit before finishing; failures included display-dependent layout and focus checks. No full post-cleanup result is available. GTK4 Broadway was stopped after the probes.
- 2026-11-22 Archive fixture also adopts its window. `archive_card_window_closes_after_panic` failed three times before the guard and passed three afterward (0.11–0.12s per run); the archive menu test passed alone.
- 2026-11-22 Worklist, summary, and duo fixtures now adopt their windows before showing them. Their isolated `*_window_closes_after_panic` assertions each failed three times before the guard and passed three times afterward (0.14–0.16s per run); original tests passed alone. These changes do not prove all suite windows are tracked.
- 2026-11-22 Three cleanup tests also pass on private GTK4 Broadway. The full Broadway suite crashed in `app::window::island_tests::body_toast_keeps_the_header_height`; it also crashes alone. GDB shows a null call in `gtk_accessible_announce` from `island.rs:525`; the isolated test passes with `GTK_A11Y=none` and on the native display. The underlying cause is not established. Disabling accessibility is diagnostic only, not a normal suite or accessibility validation.
- 2026-11-22 Window cleanup needs investigation: `summary_counts_stay_on_one_description_line` and `worklist_menu_offers_open_in_split_view` present untracked windows and only hide them after assertions; a panic bypasses that cleanup. The window permit only closes registered windows. Reproduce the impact and add panic-safe cleanup before attributing failures to leaked windows.
- 2026-11-22 `helper_collapses_from_the_editor_column_and_the_mode_slot` leaked a display-wide CSS provider. Its new color-lookup assertion failed three isolated runs (0.30s each) before scoped cleanup and passed three afterward (0.30–0.32s). All 14 `helper_` tests then passed together. Full serial suite still has 21 failures (2066 passed, three ignored), including hover tests: other tests also install display-wide CSS and require separate isolation.
- 2026-11-22 The isolated compare park test fails expecting one disk load, but the path now reuses compare-buffer text. The park helper itself is test-only; the current Tools contract and `tools_open_collapses_compare_on_narrow_window` instead keep both buffers and tuck the right side. Check coverage of real Tools behavior before replacing this obsolete-path assertion.
- 2026-11-22 Six push-guard tests pass with an explicit `--git-dir`; four GTK tests now use the shared GTK test thread. A Files-tree assertion was updated to match the CLI contract requiring dirty-folder dots. Latest serial suite: 19 failed, 2068 passed, three ignored; hover-menu test passed in isolation but failed in the suite.
- 2026-11-22 **test-failure-triage active.** Isolated push-guard setup fails because Git's `safe.bareRepository=explicit` rejects implicit bare-repository discovery.
- 2026-10-29 **No active program.** Failure history, future optimizations, and the timing-test list were removed. They were not a program.
- 2026-10-29 **No active program.** The long road is parked at [product-road](./plan/product-road/WORKBOARD.md). Phases and bug sessions stay on those version boards.
- 2026-10-28 **No active program.** Release 0.6.0 is in CHANGELOG. The phase table is empty.

## Deferred

| ID | Note |
|----|------|
| — | — |

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| [files-list-v1](./plan/archive/files-list-v1/README.md) | 2026-10-28 | Files list, trash undo, and OS open at `2b5335af` |
| [markdown-enhancement-2](./research/archive/markdown-enhancement-2/README.md) | 2026-10-28 | `p4`–`p16` at `f621512a` |
| [core-host-v1](./plan/core-host-v1/README.md) | 2026-10-25 | Host split `53f9d9f8` |
| [md-fix-v1](./plan/archive/md-fix-v1/) | 2026-10-21 | Drop, YAML, spell, helper, pictures, light print |
| [markdown-enhance-v2](./plan/archive/markdown-enhance-v2/) | 2026-10-20 | `duo-link` is `8d45523e` |

## Not on this board

| Concern | Where |
|---------|--------|
| Mission / shipped stack | [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) (no root `PLAN.md`) |
| Finished markdown order | [markdown-enhancement-2](./research/archive/markdown-enhancement-2/README.md) |
| Parked plan packs | [duo-motion-v1](./plan/duo-motion-v1/), [md-modular-v1](./plan/md-modular-v1/), [core-host-v1](./plan/core-host-v1/README.md) |
| Product road | [product-road](./plan/product-road/WORKBOARD.md). Parked. Not the active program. Bug sessions stay on the version boards |
| Zip and 7z browsing | [archive-browse-v1](./plan/product-road/archive-browse-v1/WORKBOARD.md). Version 0.16.0 on that road |
| Core / host map | [core-host-architecture](./research/core-host-architecture/README.md) |
| Kit law | [kit/RULES.md](../kit/RULES.md) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Deep history | [plan/archive](./plan/archive/) |
| Session order | `AGENTS.md` |

## Document history

| Version | Notes |
|---------|--------|
| 1.638.0 | Register application test failure triage (2026-11-22) |
| 1.637.0 | Drop the failure-history, optimizations, and timing-test notes (2026-10-29) |
| 1.636.0 | Point at the parked product road. No active program (2026-10-29) |
| 1.635.0 | No active program. Release 0.6.0 is in CHANGELOG (2026-10-28) |
| 1.634.0 | `files-list-v1` recorded at `2b5335af` (2026-10-28) |
| 1.633.0 | No active program. `files-list-v1` archived. The phase table is empty (2026-10-28) |
| 1.632.0 | `launch-jail` through `open-native` done. Commit — (2026-10-28) |
| 1.631.0 | Open checkpoint. `launch-jail` through `preview-gate`, then `open-native` (2026-10-28) |
| 1.630.0 | `open-native` order of operations is open-native.md (2026-10-28) |
| 1.629.0 | `open-native` open. Double-click and preview **Open** use the OS default app (2026-10-28) |
| 1.628.0 | Files Ctrl+Z, outside paste, drag acceleration, and row hover (2026-10-28) |
| 1.627.0 | `files-list-v1` done. Gap, tail, drag scroll, copy, paste, undo delete, folder marks (2026-10-28) |
| 1.626.0 | `files-list-v1` open. Files gap, tail, drag scroll, copy, paste, undo delete, folder marks (2026-10-28) |
| 1.625.0 | No active program. `markdown-enhancement-2` closed. The phase table is empty (2026-10-28) |
| 1.624.0 | `p11`–`p16` recorded at `f621512a` (2026-10-28) |
| 1.623.0 | `p16` done. File 1 keeps its scroller when a second file opens (2026-10-28) |
| 1.622.0 | `p16` open. One scroller per slot (2026-10-28) |
| 1.621.0 | `p15` done. The kept buffer stays loaded. An empty preview box paints (2026-10-28) |
| 1.620.0 | `p15` open. One preview writer. The painted record travels with the widgets (2026-10-28) |
| 1.619.0 | `p14` done. The open preview is reused between one file and two (2026-10-27) |
| 1.618.0 | `p13` done. Ctrl is read on press. Next is `p14` (2026-10-27) |
| 1.617.0 | `p13` and `p14` open. Ctrl+Click other-pane link and one-to-two pane reuse (2026-10-27) |
| 1.616.0 | `p11` and `p12` done. File 2 enters and leaves at the right edge. Duo typing is on (2026-10-27) |
| 1.615.0 | `p10` commit is `a893c6fa` (2026-10-27) |
| 1.614.0 | `p10` done. Next is `p11` (2026-10-27) |
| 1.613.0 | `p7`–`p9` done. Next is `p10` (2026-10-26) |
| 1.612.0 | `p6` done. Next is `p7` (2026-10-26) |
| 1.611.0 | `p5` done. Next is `p6` (2026-10-26) |
| 1.610.0 | `markdown-enhancement-2` is primary. `p4` done. `p5`–`p12` queued. `core-host-v1` closed (2026-10-25) |
| 1.609.0 | `p11-payload` done. Debian packaging is `packaging/linux/debian/deb13/` (2026-10-24) |
| 1.608.0 | `p10-host-rest` done. Tools host leaves and the spell checker split (2026-10-24) |
| 1.607.0 | `p9-app-shell` done. Files tree moved whole (2026-10-24) |
| 1.606.0 | `p8-library-jobs` done (2026-10-24) |
