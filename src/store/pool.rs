//! Minimal bounded connection/resource pool (spec-364).
//!
//! It keeps up to `max` reusable values, creates new ones lazily while below
//! the limit, waits up to the acquire timeout with a condition variable and
//! returns values on drop. Used by the PostgreSQL and Redis adapters; no new
//! external dependency is required.

use std::io;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

type Factory<T> = Box<dyn Fn(Duration) -> io::Result<T> + Send + Sync>;
type Validator<T> = Box<dyn Fn(&T) -> bool + Send + Sync>;

struct State<T> {
    idle: Vec<T>,
    created: usize,
}

/// Bounded pool shared across threads.
pub struct Pool<T: Send + 'static> {
    state: Mutex<State<T>>,
    ready: Condvar,
    factory: Factory<T>,
    validator: Option<Validator<T>>,
    max: usize,
    timeout: Duration,
    defer_runtime_drop: AtomicBool,
}

/// A checked-out value returned to the pool on drop.
pub struct Pooled<'a, T: Send + 'static> {
    pool: &'a Pool<T>,
    value: Option<T>,
}

impl<T: Send + 'static> Pool<T> {
    /// Build a pool with at most `max` live values and an acquire timeout.
    pub fn new<F>(max: usize, timeout: Duration, factory: F) -> Arc<Self>
    where
        F: Fn() -> io::Result<T> + Send + Sync + 'static,
    {
        Self::with_validator(max, timeout, factory, |_| true)
    }

    /// Build a pool that discards idle or returned connections the validator
    /// rejects (for example after a database restart closed the socket).
    pub fn with_validator<F, V>(
        max: usize,
        timeout: Duration,
        factory: F,
        validator: V,
    ) -> Arc<Self>
    where
        F: Fn() -> io::Result<T> + Send + Sync + 'static,
        V: Fn(&T) -> bool + Send + Sync + 'static,
    {
        Self::with_deadline_factory(max, timeout, move |_| factory(), validator)
    }

    /// Build a pool whose factory receives the remaining caller budget for
    /// connection creation. Factories such as network clients can apply this
    /// budget to connect/read/write timeouts instead of using a fixed timeout.
    pub fn with_deadline_factory<F, V>(
        max: usize,
        timeout: Duration,
        factory: F,
        validator: V,
    ) -> Arc<Self>
    where
        F: Fn(Duration) -> io::Result<T> + Send + Sync + 'static,
        V: Fn(&T) -> bool + Send + Sync + 'static,
    {
        Arc::new(Self {
            state: Mutex::new(State {
                idle: Vec::new(),
                created: 0,
            }),
            ready: Condvar::new(),
            factory: Box::new(factory),
            validator: Some(Box::new(validator)),
            max: max.max(1),
            timeout,
            defer_runtime_drop: AtomicBool::new(false),
        })
    }

    /// Enable dropping pooled values on a dedicated standard thread when the
    /// pool is released inside a Tokio runtime. Synchronous PostgreSQL clients
    /// own an internal runtime whose drop blocks on that runtime and panics if
    /// the Tokio runtime context is currently entered (spec 0831).
    pub fn defer_runtime_drops(&self) {
        self.defer_runtime_drop.store(true, Ordering::SeqCst);
    }

    fn dispose_value(&self, value: T) {
        if self.defer_runtime_drop.load(Ordering::SeqCst)
            && tokio::runtime::Handle::try_current().is_ok()
        {
            let _ = std::thread::Builder::new()
                .name("ion-pool-drop".into())
                .spawn(move || drop(value));
        } else {
            drop(value);
        }
    }

    /// Check out an idle value without waiting or creating a new value.
    pub fn try_checkout(&self) -> io::Result<Pooled<'_, T>> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("connection pool poisoned"))?;
        while let Some(value) = state.idle.pop() {
            let valid = self
                .validator
                .as_ref()
                .is_none_or(|validate| validate(&value));
            if valid {
                return Ok(Pooled {
                    pool: self,
                    value: Some(value),
                });
            }
            state.created = state.created.saturating_sub(1);
            drop(state);
            self.dispose_value(value);
            state = self
                .state
                .lock()
                .map_err(|_| io::Error::other("connection pool poisoned"))?;
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "connection pool acquire timed out",
        ))
    }

    /// Check out a value, creating one if below the cap or waiting for a
    /// returned value until the acquire timeout. Invalid idle connections are
    /// discarded before a new one is created.
    pub fn checkout(&self) -> io::Result<Pooled<'_, T>> {
        self.checkout_before(Instant::now() + self.timeout)
    }

    /// Check out a value within an explicit caller deadline.
    pub fn checkout_with_timeout(&self, timeout: Duration) -> io::Result<Pooled<'_, T>> {
        self.checkout_before(Instant::now() + timeout)
    }

    /// Check out a value before an absolute monotonic deadline.
    pub fn checkout_before(&self, deadline: Instant) -> io::Result<Pooled<'_, T>> {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "connection pool acquire timed out",
            ));
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("connection pool poisoned"))?;
        loop {
            while let Some(value) = state.idle.pop() {
                let valid = self
                    .validator
                    .as_ref()
                    .is_none_or(|validate| validate(&value));
                if valid {
                    return Ok(Pooled {
                        pool: self,
                        value: Some(value),
                    });
                }
                state.created = state.created.saturating_sub(1);
                drop(state);
                self.dispose_value(value);
                state = self
                    .state
                    .lock()
                    .map_err(|_| io::Error::other("connection pool poisoned"))?;
            }
            if state.created < self.max {
                state.created += 1;
                drop(state);
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    if let Ok(mut state) = self.state.lock() {
                        state.created = state.created.saturating_sub(1);
                        self.ready.notify_one();
                    }
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "connection pool acquire timed out",
                    ));
                }
                return match (self.factory)(remaining) {
                    Ok(value) => {
                        if Instant::now() >= deadline {
                            self.dispose_value(value);
                            if let Ok(mut state) = self.state.lock() {
                                state.created = state.created.saturating_sub(1);
                                self.ready.notify_one();
                            }
                            return Err(io::Error::new(
                                io::ErrorKind::TimedOut,
                                "connection pool acquire timed out",
                            ));
                        }
                        Ok(Pooled {
                            pool: self,
                            value: Some(value),
                        })
                    }
                    Err(error) => {
                        if let Ok(mut state) = self.state.lock() {
                            state.created = state.created.saturating_sub(1);
                            self.ready.notify_one();
                        }
                        Err(error)
                    }
                };
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "connection pool acquire timed out",
                ));
            }
            let (next, wait) = self
                .ready
                .wait_timeout(state, deadline.saturating_duration_since(now))
                .map_err(|_| io::Error::other("connection pool poisoned"))?;
            state = next;
            if wait.timed_out() && state.idle.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "connection pool acquire timed out",
                ));
            }
        }
    }

    /// Number of live values created (idle plus checked out).
    pub fn live(&self) -> usize {
        self.state.lock().map(|state| state.created).unwrap_or(0)
    }

    /// Number of idle values available for reuse.
    pub fn idle(&self) -> usize {
        self.state.lock().map(|state| state.idle.len()).unwrap_or(0)
    }
}

impl<T: std::fmt::Debug + Send + 'static> std::fmt::Debug for Pooled<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.value.fmt(f)
    }
}

impl<T: Send + 'static> Deref for Pooled<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.value.as_ref().expect("pooled value present")
    }
}

impl<T: Send + 'static> DerefMut for Pooled<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.value.as_mut().expect("pooled value present")
    }
}

impl<T: Send + 'static> Drop for Pooled<'_, T> {
    fn drop(&mut self) {
        if let Some(value) = self.value.take() {
            let valid = self
                .pool
                .validator
                .as_ref()
                .is_none_or(|validate| validate(&value));
            if valid {
                if let Ok(mut state) = self.pool.state.lock() {
                    state.idle.push(value);
                    self.pool.ready.notify_one();
                    return;
                }
            } else if let Ok(mut state) = self.pool.state.lock() {
                state.created = state.created.saturating_sub(1);
                self.pool.ready.notify_one();
            }
            self.pool.dispose_value(value);
        }
    }
}

impl<T: Send + 'static> Drop for Pool<T> {
    fn drop(&mut self) {
        let values = self
            .state
            .lock()
            .map(|mut state| std::mem::take(&mut state.idle))
            .unwrap_or_default();
        for value in values {
            self.dispose_value(value);
        }
    }
}
