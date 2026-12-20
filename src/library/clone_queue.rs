//! Shared clone progress model (clone step 5, doc L77).
//!
//! GTK-free. The progress area paints line 1 from [`progress_line`], and
//! line 2 and the **Cancel all** button from [`CloneQueue`]. Plain clone and
//! Clone & Archive both register their running clone here. Step 7 feeds
//! the pending items.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::git::{self, CloneProgress};

/// One clone the area tracks: that worker's own cancel flag.
#[derive(Clone, Debug)]
pub struct CloneItem {
    pub cancel: Arc<AtomicBool>,
}

/// The running clone, the pending ones, and how many finished this batch.
#[derive(Debug, Default)]
pub struct CloneQueue {
    running: Option<CloneItem>,
    pending: Vec<CloneItem>,
    done: usize,
}

impl CloneQueue {
    /// A clone worker started. Refused (`false`) while another clone is
    /// running, so its cancel flag is never dropped (G2).
    pub fn start(&mut self, item: CloneItem) -> bool {
        if self.running.is_some() {
            return false;
        }
        self.running = Some(item);
        true
    }

    /// The running clone ended (cloned, failed or cancelled). The batch
    /// count resets once nothing is left.
    pub fn finish(&mut self) {
        if self.running.take().is_some() {
            self.done += 1;
        }
        if self.pending.is_empty() {
            self.done = 0;
        }
    }

    // Test-only. Units 11e through 14 do not call this from production.
    #[cfg(test)]
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Work is running or queued. **Cancel all** is shown only then (7a).
    #[must_use]
    pub fn busy(&self) -> bool {
        self.running.is_some() || !self.pending.is_empty()
    }

    /// Line 2, for example `1 of 1 · 0 pending`. `None` when idle.
    #[must_use]
    pub fn queue_line(&self) -> Option<String> {
        if !self.busy() {
            return None;
        }
        let total = self.done + usize::from(self.running.is_some()) + self.pending.len();
        // Between items nothing runs: count only the finished ones (G3).
        let current = (self.done + usize::from(self.running.is_some())).clamp(1, total);
        Some(format!(
            "{current} of {total} · {} pending",
            self.pending.len()
        ))
    }

    /// Set the cancel flag of the running clone and of every pending one,
    /// and empty the queue. The running worker stops on its flag; its own
    /// done path shows the toast and removes its folder. Returns the
    /// number of clones flagged.
    pub fn cancel_all(&mut self) -> usize {
        let mut flagged = 0;
        for item in self.running.iter().chain(self.pending.iter()) {
            item.cancel.store(true, Ordering::SeqCst);
            flagged += 1;
        }
        self.pending.clear();
        flagged
    }

    pub fn enqueue(&mut self, item: CloneItem) {
        self.pending.push(item);
    }

    /// Take one pending item out by its cancel flag (to start it, or for
    /// the row's X).
    pub fn take_pending(&mut self, cancel: &Arc<AtomicBool>) -> Option<CloneItem> {
        let at = self
            .pending
            .iter()
            .position(|item| Arc::ptr_eq(&item.cancel, cancel))?;
        Some(self.pending.remove(at))
    }
}

/// Line 1: the current clone's progress, plus the remaining time once the
/// transfer has a size.
#[must_use]
pub fn progress_line(tick: CloneProgress, elapsed: Option<Duration>) -> String {
    let text = git::clone_progress_copy(tick);
    let fraction = git::clone_progress_fraction(tick);
    match elapsed {
        Some(elapsed) if fraction > 0.0 => {
            format!("{text} · {}", git::clone_eta_copy(elapsed, fraction))
        }
        _ => text,
    }
}

impl CloneQueue {
    /// Condensed label for the Repository Center header **Clone** button.
    #[must_use]
    pub fn header_button_label(&self) -> String {
        if !self.busy() {
            return "Clone".to_string();
        }
        let total = self.done + usize::from(self.running.is_some()) + self.pending.len();
        let current = (self.done + usize::from(self.running.is_some())).clamp(1, total);
        format!("Clone ({current}/{total})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(_label: &str) -> CloneItem {
        CloneItem {
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    fn eta_is_sane(line: &str) {
        let lower = line.to_ascii_lowercase();
        assert!(
            !lower.contains("nan") && !lower.contains("inf") && !line.contains('-'),
            "{line}"
        );
    }

    #[test]
    fn two_line_progress_counts_and_eta_sane() {
        let mut queue = CloneQueue::default();
        assert_eq!(queue.queue_line(), None, "idle has no line 2");
        assert_eq!(queue.header_button_label(), "Clone");
        assert!(queue.start(item("o/one")));
        assert_eq!(queue.queue_line().as_deref(), Some("1 of 1 · 0 pending"));
        assert_eq!(queue.header_button_label(), "Clone (1/1)");
        assert_eq!(queue.pending_count(), 0);
        queue.enqueue(item("o/two"));
        assert_eq!(queue.queue_line().as_deref(), Some("1 of 2 · 1 pending"));
        assert_eq!(queue.header_button_label(), "Clone (1/2)");
        queue.finish();
        assert_eq!(
            queue.queue_line().as_deref(),
            Some("1 of 2 · 1 pending"),
            "between items (G3)"
        );
        assert_eq!(queue.header_button_label(), "Clone (1/2)");
        let tick = |current, total| CloneProgress {
            phase: crate::git::ClonePhase::Receiving,
            current,
            total,
        };
        let cases = [
            (tick(0, 0), Some(Duration::ZERO)),
            (tick(0, 10), Some(Duration::from_secs(3))),
            (tick(1, 1), Some(Duration::ZERO)),
            (tick(5, 3), Some(Duration::from_secs(9))),
            (tick(1, usize::MAX), Some(Duration::from_secs(u64::MAX / 4))),
            (tick(4, 10), None),
        ];
        assert_eq!(
            progress_line(tick(0, 0), Some(Duration::from_secs(5))),
            "Cloning…",
            "no ETA before the size is known"
        );
        for (tick, elapsed) in cases {
            let line = progress_line(tick, elapsed);
            assert!(line.starts_with("Cloning"), "{line}");
            eta_is_sane(&line);
        }
    }

    #[test]
    fn single_clone_keeps_eta() {
        let mut queue = CloneQueue::default();
        assert!(queue.start(item("o/one")));
        let line = progress_line(
            CloneProgress {
                phase: crate::git::ClonePhase::Receiving,
                current: 50,
                total: 100,
            },
            Some(Duration::from_secs(10)),
        );
        assert_eq!(line, "Cloning 50/100 · About 19 seconds left");
        let resolving = progress_line(
            CloneProgress {
                phase: crate::git::ClonePhase::Resolving,
                current: 50,
                total: 100,
            },
            Some(Duration::from_secs(10)),
        );
        assert_eq!(resolving, "Resolving 50/100 · About a few seconds left");
        assert_eq!(queue.queue_line().as_deref(), Some("1 of 1 · 0 pending"));
    }

    #[test]
    fn cancel_all_stops_running_and_pending() {
        let src = tempfile::tempdir().expect("src");
        let repo = git2::Repository::init(src.path()).expect("init");
        for n in 0..40 {
            std::fs::write(src.path().join(format!("f{n}.txt")), format!("{n}\n")).expect("file");
        }
        let mut index = repo.index().expect("index");
        index
            .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
            .expect("add");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("T", "t@example.test").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "seed", &tree, &[])
            .expect("commit");
        let url = format!(
            "file://{}",
            src.path().canonicalize().expect("abs").display()
        );
        let projects = tempfile::tempdir().expect("projects");
        let dest = projects.path().join("one");

        let mut queue = CloneQueue::default();
        let running = item("o/one");
        let waiting = [item("o/two"), item("o/three")];
        assert!(queue.start(running.clone()));
        for next in &waiting {
            queue.enqueue(next.clone());
        }
        assert_eq!(queue.queue_line().as_deref(), Some("1 of 3 · 2 pending"));

        // Deterministic: the flag is set before the worker's first check, so
        // the worker always stops. A mid-transfer race is step 7 (R7.1).
        assert_eq!(queue.cancel_all(), 3);
        let flag = running.cancel.clone();
        let worker_dest = dest.clone();
        let result = std::thread::spawn(move || {
            git::clone_public_anonymous(&url, &worker_dest, None, Some(&flag))
        })
        .join()
        .expect("worker");
        queue.finish();

        assert!(
            result
                .as_ref()
                .is_err_and(|err| err.message().contains("cancelled")),
            "the running clone stops: {result:?}"
        );
        assert!(!dest.exists(), "no partial folder (R7.1)");
        assert!(running.cancel.load(Ordering::SeqCst));
        assert!(waiting.iter().all(|w| w.cancel.load(Ordering::SeqCst)));
        assert_eq!(queue.pending_count(), 0);
        assert!(!queue.busy(), "Cancel all goes idle");
        assert_eq!(queue.queue_line(), None);
        assert!(queue.start(item("o/four")));
        assert_eq!(
            queue.queue_line().as_deref(),
            Some("1 of 1 · 0 pending"),
            "a new batch counts from 1"
        );
    }

    #[test]
    fn start_refuses_while_a_clone_runs() {
        let mut queue = CloneQueue::default();
        let first = item("o/one");
        let second = item("o/two");
        assert!(queue.start(first.clone()));
        assert!(!queue.start(second.clone()), "busy: refused (G2)");
        assert_eq!(queue.cancel_all(), 1);
        assert!(
            first.cancel.load(Ordering::SeqCst),
            "the running flag is kept"
        );
        assert!(!second.cancel.load(Ordering::SeqCst));
    }

    #[test]
    fn cancel_all_mid_transfer_stops_and_removes_the_folder() {
        let src = tempfile::tempdir().expect("src");
        let repo = git2::Repository::init(src.path()).expect("init");
        let mut seed = 0x9e37_79b9_u32;
        for n in 0..400 {
            let mut body = String::new();
            for _ in 0..512 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                body.push_str(&format!("{seed:08x}"));
            }
            std::fs::write(src.path().join(format!("f{n}.txt")), body).expect("file");
        }
        let mut index = repo.index().expect("index");
        index
            .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
            .expect("add");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("T", "t@example.test").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "seed", &tree, &[])
            .expect("commit");
        let url = format!(
            "file://{}",
            src.path().canonicalize().expect("abs").display()
        );
        let projects = tempfile::tempdir().expect("projects");
        let dest = projects.path().join("one");

        let mut queue = CloneQueue::default();
        let running = item("o/one");
        assert!(queue.start(running.clone()));
        queue.enqueue(item("o/two"));
        let slot = std::sync::Arc::new(git::CloneProgressSlot::new());
        let flag = running.cancel.clone();
        let worker_dest = dest.clone();
        let worker_slot = std::sync::Arc::clone(&slot);
        let worker = std::thread::spawn(move || {
            git::clone_public_anonymous(&url, &worker_dest, Some(worker_slot.as_ref()), Some(&flag))
        });
        // Wait for a receiving sample part-way through, then Cancel all (R5.2).
        let mid = loop {
            let tick = slot.latest();
            if tick.phase == git::ClonePhase::Receiving
                && tick.current > 0
                && tick.current < tick.total
            {
                break tick;
            }
            if worker.is_finished() {
                panic!("clone ended before a partial receiving sample: {tick:?}");
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(queue.cancel_all(), 2);
        let result = worker.join().expect("worker");
        queue.finish();
        assert!(mid.current < mid.total, "cancelled mid-transfer");
        assert!(
            result
                .as_ref()
                .is_err_and(|err| err.message().contains("cancelled")),
            "the running clone stops: {result:?}"
        );
        assert!(!dest.exists(), "no partial folder (R7.1)");
        assert!(!queue.busy(), "count 0, button idle");
    }
}
