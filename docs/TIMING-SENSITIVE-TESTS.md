---
title: Timing-sensitive tests
description: Test functions whose failures should be checked for timing before a product change. Names only. Not a gate and not kit law.
version: "1.0.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ./project_build/testing.md
  - ../kit/rules/testing.md
last_updated: "2026-10-17"
---

# Timing-sensitive tests

Check these first when a GUI failure looks like a race. A miss here is not by itself a reason to raise a timeout.

`s14_flush_during_load_keeps_undo` is not on this list. Its earlier crash was a reveal source removed twice, which is lifecycle, not timing.

## Stream reveal

| Function | File |
|----------|------|
| `app::window::files_tree::dlstream_tests::s7_fast_load_shows_no_indicator` | `src/app/window/dlstream_tests.rs` |

`s7_fast_load_shows_no_indicator` no longer waits for a fully idle main context. Other suite work leaves ready sources, so global idle is not this load's state.
It settles for at most 500ms on this load only: the indicator stays hidden, and reveal, hold, fade, fade_running, and hold_fill are clear.

## Window size and allocation

| Function | File |
|----------|------|
| `app::window::island_tests::body_toast_keeps_the_header_height` | `src/app/window/island_tests.rs` |
| `app::window::island_tests::task_notice_shows_count_and_only_the_width_grows` | `src/app/window/island_tests.rs` |
| `app::window::files_tree::open_in_files_tests::compare_tools_zero_deployed_width_agrees` | `src/app/window/files_tree.rs` |
| `app::window::files_tree::dlstream_tests::s6_toolbar_bar_is_an_overlay` | `src/app/window/dlstream_tests.rs` |
| `tools::pane::tests::tools_half_width_is_half_content` | `src/tools/pane_tests.rs` |
| `tools::pane::tests::tools_overlay_lock_width_grows_from_half_to_full` | `src/tools/pane_tests.rs` |
| `app::window::clone_panel::tests::clone_panel_spinner_keeps_clone_width_while_checking` | `src/app/window/clone_panel_tests.rs` |
| `app::window::picker_size::split_primary_fits_and_keeps_open_width` | `src/app/window/picker_size.rs` |
| `worktree::editor::tests::t35_viewer_y_cache_invalidates_on_rebuild_theme_resize` | `src/worktree/editor_tests.rs` |
| `worktree::editor::tests::wide_tools_column_keeps_markdown_split_and_editor_controls` | `src/worktree/editor_tests.rs` |

## File watcher

| Function | File |
|----------|------|
| `app::window::files_tree::dlstream_tests::r3_watch_write_cannot_cut_a_loading_file` | `src/app/window/dlstream_tests.rs` |
| `app::window::files_tree::dlstream_tests::r8_watch_then_ctrl_s_keeps_the_full_file` | `src/app/window/dlstream_tests.rs` |
| `worktree::editor::tests::watch_file_buffer_does_not_load_status` | `src/worktree/editor_tests.rs` |
| `app::window::files_tree::open_in_files_tests::moved_excludes_file_still_dims_after_the_watch_moves` | `src/app/window/files_tree.rs` |
| `app::window::files_tree::open_in_files_tests::expanded_deep_folder_updates_past_the_watch_cap` | `src/app/window/files_tree.rs` |
| `git::tests::git_watch_relative_lists_git_metadata` | `src/git/tests.rs` |

## Broadway caret refocus

These two fail only on Broadway, on the pre-DBG16 tree and on this tree. They pass on display `:0`. A separate hardening pass owns them.

| Function | File |
|----------|------|
| `app::window::files_tree::open_in_files_tests::refocus_after_end_keeps_the_caret` | `src/app/window/files_tree.rs` |
| `app::window::files_tree::open_in_files_tests::refocus_after_another_window_was_active_keeps_the_caret` | `src/app/window/files_tree.rs` |

## Task notice click

`app::window::island_tests::task_notice_click_keeps_the_queue_when_leave_stops` (`src/app/window/island_tests.rs`) is intermittent since 14c. A failure emits a Gdk-CRITICAL and a GObject-CRITICAL pair. This is separate from `s6_toolbar_bar_is_an_overlay`.

## Broadway environment

These fail on Broadway and fail the same way on the pre-16e tree. A later pass should wait on a condition.

| Function | File |
|----------|------|
| `worktree::editor::tests::open_top_pin_puts_a_new_source_file_at_the_top` | `src/worktree/editor_tests.rs` |
| `app::window::files_tree::open_in_files_tests::refocus_after_end_keeps_the_caret` | `src/app/window/files_tree.rs` |
| `app::window::files_tree::open_in_files_tests::refocus_after_another_window_was_active_keeps_the_caret` | `src/app/window/files_tree.rs` |
| `app::window::picker_size::repo_panels_share_content_size_at_the_default_window` | `src/app/window/picker_size.rs` |

