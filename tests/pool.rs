use ion_of_notes::store::pool::Pool;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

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

#[test]
fn pool_passes_remaining_deadline_to_factory_and_try_checkout_is_nonblocking() {
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorder = Arc::clone(&seen);
    let pool = Pool::with_deadline_factory(
        1,
        Duration::from_millis(200),
        move |remaining| {
            recorder.lock().unwrap().push(remaining);
            Ok::<usize, std::io::Error>(7)
        },
        |_| true,
    );
    let value = pool
        .checkout_with_timeout(Duration::from_millis(90))
        .unwrap();
    let remaining = seen.lock().unwrap()[0];
    assert!(
        remaining <= Duration::from_millis(90) && remaining > Duration::from_millis(5),
        "factory must receive the caller's remaining budget: {remaining:?}"
    );
    assert_eq!(*value, 7);

    // A full pool returns immediately from try_checkout instead of waiting
    // for the configured/default checkout timeout.
    let started = Instant::now();
    let error = pool.try_checkout().unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert!(
        started.elapsed() < Duration::from_millis(20),
        "try_checkout must not block: {:?}",
        started.elapsed()
    );
    drop(value);
    assert_eq!(pool.try_checkout().unwrap().to_owned(), 7);
}
