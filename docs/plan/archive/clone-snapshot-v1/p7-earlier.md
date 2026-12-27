---
title: "History depth"
description: "Working text for the history-depth dropdown on the History tab."
version: "1.0.5"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ./p2-limit.md
  - path: ./p4-update.md
last_updated: "2026-12-26"
---

# History depth

Working text for the history-depth dropdown on the History tab.

## Do

Depends on `p2`. History already pages through commits that are on disk, 256 at a time, in [history_list.rs](../../../../src/app/window/history_list.rs). That scroll stays.

Replace **Load earlier commits** with the same depth dropdown as clone: 0, 5, 10, 20, 50, 100, All. The label is **Commit history**. The dropdown tooltip says how many earlier commits to keep: a higher number pulls them from GitHub, and a lower number hides older ones. It sits under the commit list and shows the stored depth. A linked clone shows it, including a full history. A plain repository and a detached repository hide it.

The same row has a clock, **Choose a snapshot date**. The clock is blue while that date is locked. The sentence under the title is one line. The actions are the same 34px height as the rest of the window. The month asks for at most two commit pages and keeps the newest commit on each dotted day. Any day can be selected. The mark is a square centered on the number. A day with no loaded commit uses the newest loaded commit before that day, and the line names both days. A day before every loaded commit stays unconfirmed. **Use snapshot** checks that commit out. **Use current** checks out the latest source and leaves it free to follow later updates. **Cancel** does not fetch. Enter stays on Cancel. The link and the depth stay. An older commit is pinned. Tracked or staged edits refuse. An untracked file stays. A rate limit keeps the days already shown.

A higher step uses parents already stored when they cover that step, and fetches only when they do not. A missing parent on another local ref is sealed before the fetch, then the previous shallow file is restored if the fetch fails. All drops `depth` and fetches the rest of that commit's history. A lower step, including 0, asks once. Confirm writes the shallow boundary and then rebuilds the History list so the commits outside that limit leave. Depth 0 keeps only the snapshot commit on the list. The confirm says those commits can be loaded again from GitHub. Cancel returns the dropdown to the step it had. Enter stays on Cancel.

Changing the depth leaves the files, `base`, and `pinned`. Choosing a date changes the files and the pin. Both controls stay on the History tab.

## Done when

- A linked clone shows the dropdown on its stored step, including All for a full history.
- A higher step appends the parents for that step and stores the new depth. Parents already stored satisfy the step. A missing parent on another ref does not fail it.
- A locked date turns the History clock blue. A clean linked clone shows that commit's date in the title, with a padlock when the date is locked.
- A lower step asks once, then History drops the commits outside the new limit. Depth 0 lists the snapshot.
- Cancel leaves the stored depth and returns the dropdown.
- Files, `base`, and `pinned` stay as they were when the depth changes.
- Choosing a snapshot date changes the files and the pin. The depth stays. Cancel does not.
- The checks named on the workboard pass for this edit.
