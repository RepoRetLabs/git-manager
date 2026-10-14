use super::*;

fn slugs(batch: &CloneBatch) -> Vec<(&str, RowState)> {
    batch
        .rows()
        .iter()
        .map(|row| (row.slug.as_str(), row.state.clone()))
        .collect()
}

#[test]
fn queue_runs_in_order_and_a_failure_does_not_stop_the_rest() {
    let mut queue = CloneQueue::default();
    let mut batch = CloneBatch::default();
    for slug in ["o/a", "o/b", "o/c"] {
        assert!(batch.add(&mut queue, slug));
    }
    assert_eq!(queue.queue_line().as_deref(), Some("1 of 3 · 3 pending"));
    let (first, flag) = batch.next(&mut queue).expect("first");
    assert_eq!(first, "o/a");
    assert!(batch.next(&mut queue).is_none(), "serial: one at a time");
    assert_eq!(queue.queue_line().as_deref(), Some("1 of 3 · 2 pending"));
    batch.done(&mut queue, &flag, Ok(()));
    let (second, flag) = batch.next(&mut queue).expect("second");
    assert_eq!(second, "o/b");
    batch.done(&mut queue, &flag, Err("Couldn't reach GitHub.".into()));
    assert!(batch.add(&mut queue, "o/d"), "added mid-run appends");
    let (third, flag) = batch.next(&mut queue).expect("third");
    assert_eq!(third, "o/c", "the failure did not stop the rest");
    assert_eq!(queue.queue_line().as_deref(), Some("3 of 4 · 1 pending"));
    batch.done(&mut queue, &flag, Ok(()));
    let (fourth, flag) = batch.next(&mut queue).expect("fourth");
    assert_eq!(fourth, "o/d");
    batch.done(&mut queue, &flag, Ok(()));
    assert!(!queue.busy());
    assert_eq!(
        slugs(&batch),
        [("o/b", RowState::Failed("Couldn't reach GitHub.".into()))],
        "the failed row stays (B8)"
    );
}

#[test]
fn x_on_a_pending_row_removes_only_it() {
    let mut queue = CloneQueue::default();
    let mut batch = CloneBatch::default();
    for slug in ["o/a", "o/b", "o/c"] {
        assert!(batch.add(&mut queue, slug));
    }
    let (_, running) = batch.next(&mut queue).expect("first");
    let b_flag = batch.rows()[1].cancel.clone();
    batch.cancel(&mut queue, "O/B");
    assert!(b_flag.load(Ordering::SeqCst));
    assert!(
        !running.load(Ordering::SeqCst),
        "the running clone keeps going"
    );
    assert_eq!(queue.pending_count(), 1);
    assert_eq!(
        slugs(&batch),
        [("o/a", RowState::Cloning), ("o/c", RowState::Waiting)]
    );
}

#[test]
fn x_on_the_running_row_stops_it_and_the_next_starts() {
    let mut queue = CloneQueue::default();
    let mut batch = CloneBatch::default();
    assert!(batch.add(&mut queue, "o/a"));
    assert!(batch.add(&mut queue, "o/b"));
    let (_, running) = batch.next(&mut queue).expect("first");
    batch.cancel(&mut queue, "o/a");
    assert!(
        running.load(Ordering::SeqCst),
        "X flags the running clone (7e)"
    );
    batch.done(&mut queue, &running, Err("clone cancelled".into()));
    assert_eq!(
        slugs(&batch),
        [("o/b", RowState::Waiting)],
        "a cancel is not a failure"
    );
    assert_eq!(
        batch.next(&mut queue).map(|(slug, _)| slug).as_deref(),
        Some("o/b")
    );
}

#[test]
fn queued_repo_is_refused_and_retry_queues_a_failed_one_again() {
    let mut queue = CloneQueue::default();
    let mut batch = CloneBatch::default();
    assert!(batch.add(&mut queue, "o/a"));
    assert!(!batch.add(&mut queue, "O/A"), "already in the queue (R6.2)");
    let (_, flag) = batch.next(&mut queue).expect("first");
    assert!(batch.holds("o/a"), "a running repo is held too");
    batch.done(&mut queue, &flag, Err("Couldn't reach GitHub.".into()));
    assert!(!batch.holds("o/a"), "a failed row does not block a new add");
    assert!(batch.retry(&mut queue, "o/a"));
    assert!(!batch.retry(&mut queue, "o/a"), "only a failed row retries");
    assert_eq!(slugs(&batch), [("o/a", RowState::Waiting)]);
    assert_ne!(
        Arc::as_ptr(&batch.rows()[0].cancel),
        Arc::as_ptr(&flag),
        "retry gets a fresh cancel flag"
    );
    assert_eq!(queue.pending_count(), 1);
}

#[test]
fn cancel_all_drops_waiting_rows() {
    let mut queue = CloneQueue::default();
    let mut batch = CloneBatch::default();
    assert!(batch.add(&mut queue, "o/a"));
    assert!(batch.add(&mut queue, "o/b"));
    let (_, running) = batch.next(&mut queue).expect("first");
    assert_eq!(queue.cancel_all(), 2);
    batch.done(&mut queue, &running, Err("clone cancelled".into()));
    batch.sweep();
    assert!(batch.rows().is_empty());
    assert!(batch.next(&mut queue).is_none());
    assert!(!queue.busy());
}
