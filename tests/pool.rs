use ion_of_notes::store::pool::Pool;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[test]
fn pool_reuses_values_bounds_concurrency_and_times_out() {
    let created = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&created);
    let pool = Pool::new(2, Duration::from_millis(30), move || {
        let id = counter.fetch_add(1, Ordering::SeqCst);
        Ok::<usize, std::io::Error>(id + 1)
    });
    let first = pool.checkout().unwrap();
    let second = pool.checkout().unwrap();
    assert_eq!(*first, 1);
    assert_eq!(*second, 2);
    assert_eq!(pool.live(), 2);
    assert_eq!(pool.idle(), 0);
    let timeout = pool.checkout().unwrap_err();
    assert_eq!(timeout.kind(), std::io::ErrorKind::TimedOut);
    drop(first);
    assert_eq!(pool.idle(), 1);
    let reused = pool.checkout().unwrap();
    assert_eq!(*reused, 1);
    assert_eq!(created.load(Ordering::SeqCst), 2);
    drop(reused);
    drop(second);
    assert_eq!(pool.idle(), 2);
}

#[test]
fn pool_discards_closed_connections_instead_of_reusing_them() {
    let created = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&created);
    let pool = Pool::with_validator(
        1,
        Duration::from_millis(30),
        move || {
            let id = counter.fetch_add(1, Ordering::SeqCst);
            Ok::<(usize, Arc<std::sync::atomic::AtomicBool>), std::io::Error>((
                id + 1,
                Arc::new(std::sync::atomic::AtomicBool::new(true)),
            ))
        },
        |(_, open)| open.load(Ordering::SeqCst),
    );
    let first = pool.checkout().unwrap();
    first.1.store(false, Ordering::SeqCst);
    drop(first);
    assert_eq!(pool.idle(), 0);
    assert_eq!(pool.live(), 0);
    let second = pool.checkout().unwrap();
    assert_eq!(second.0, 2);
    assert_eq!(pool.live(), 1);
}
