use super::*;

#[test]
fn interval_callback_can_remove_itself() {
  let intervals = Arc::new(Intervals::default());
  let timer_id = Arc::new(AtomicUsize::new(0));
  let callback = {
    let intervals = Arc::downgrade(&intervals);
    let timer_id = Arc::clone(&timer_id);
    Arc::new(move |()| {
      intervals
        .upgrade()
        .unwrap()
        .remove(timer_id.load(Ordering::Relaxed));
      Ok(())
    })
  };
  timer_id.store(
    intervals.register(0, 0, callback).unwrap(),
    Ordering::Relaxed,
  );
  assert!(intervals.poll(|err| panic!("{err}")).is_none());
  assert_eq!(intervals.len(), 0);
}
