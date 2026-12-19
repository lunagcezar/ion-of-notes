//! Minimal bounded connection/resource pool (spec-364).
//!
//! It keeps up to `max` reusable values, creates new ones lazily while below
//! the limit, waits up to the acquire timeout with a condition variable and
//! returns values on drop. Used by the PostgreSQL and Redis adapters; no new
//! external dependency is required.

use std::io;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

type Factory<T> = Box<dyn Fn() -> io::Result<T> + Send + Sync>;

struct State<T> {
    idle: Vec<T>,
    created: usize,
}

/// Bounded pool shared across threads.
pub struct Pool<T> {
    state: Mutex<State<T>>,
    ready: Condvar,
    factory: Factory<T>,
    max: usize,
    timeout: Duration,
}

/// A checked-out value returned to the pool on drop.
pub struct Pooled<'a, T> {
    pool: &'a Pool<T>,
    value: Option<T>,
}

impl<T> Pool<T> {
    /// Build a pool with at most `max` live values and an acquire timeout.
    pub fn new<F>(max: usize, timeout: Duration, factory: F) -> Arc<Self>
    where
        F: Fn() -> io::Result<T> + Send + Sync + 'static,
    {
        Arc::new(Self {
            state: Mutex::new(State {
                idle: Vec::new(),
                created: 0,
            }),
            ready: Condvar::new(),
            factory: Box::new(factory),
            max: max.max(1),
            timeout,
        })
    }

    /// Check out a value, creating one if below the cap or waiting for a
    /// returned value until the acquire timeout.
    pub fn checkout(&self) -> io::Result<Pooled<'_, T>> {
        let deadline = Instant::now() + self.timeout;
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("connection pool poisoned"))?;
        loop {
            if let Some(value) = state.idle.pop() {
                return Ok(Pooled {
                    pool: self,
                    value: Some(value),
                });
            }
            if state.created < self.max {
                state.created += 1;
                drop(state);
                return match (self.factory)() {
                    Ok(value) => Ok(Pooled {
                        pool: self,
                        value: Some(value),
                    }),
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

impl<T: std::fmt::Debug> std::fmt::Debug for Pooled<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.value.fmt(f)
    }
}

impl<T> Deref for Pooled<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.value.as_ref().expect("pooled value present")
    }
}

impl<T> DerefMut for Pooled<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.value.as_mut().expect("pooled value present")
    }
}

impl<T> Drop for Pooled<'_, T> {
    fn drop(&mut self) {
        if let Some(value) = self.value.take()
            && let Ok(mut state) = self.pool.state.lock()
        {
            state.idle.push(value);
            self.pool.ready.notify_one();
        }
    }
}
