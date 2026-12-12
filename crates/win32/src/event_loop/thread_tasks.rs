use std::collections::VecDeque;
use std::io;
use std::sync::Mutex;

type Task = Box<dyn FnOnce() + Send>;

/// The event loop owns queued closures. Win32 messages carry no pointers.
pub(super) struct ThreadTasks(Mutex<State>);

struct State {
    generation: usize,
    queue: Option<VecDeque<Task>>,
}

impl State {
    fn queue(&mut self, generation: usize) -> io::Result<&mut VecDeque<Task>> {
        if generation != self.generation {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.queue
            .as_mut()
            .ok_or_else(|| io::ErrorKind::BrokenPipe.into())
    }
}

impl ThreadTasks {
    pub(super) fn new() -> Self {
        Self(Mutex::new(State {
            generation: 0,
            queue: Some(VecDeque::new()),
        }))
    }

    pub(super) fn generation(&self) -> usize {
        self.0.lock().unwrap().generation
    }

    pub(super) fn check_open(&self, generation: usize) -> io::Result<()> {
        self.0.lock().unwrap().queue(generation).map(|_| ())
    }

    pub(super) fn post(
        &self,
        generation: usize,
        task: impl FnOnce() + Send + 'static,
        wake: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        // PostMessageW never waits for the receiver. Hold the lock through posting
        // so the receiver cannot consume the wake before the task is visible.
        let mut guard = self.0.lock().unwrap();
        let queue = guard.queue(generation)?;
        wake()?;
        queue.push_back(Box::new(task));
        Ok(())
    }

    pub(super) fn run_next(&self, generation: usize) {
        let task = self
            .0
            .lock()
            .unwrap()
            .queue(generation)
            .ok()
            .and_then(VecDeque::pop_front);
        if let Some(task) = task {
            task();
        }
    }

    // Windows from the previous run must not post into the next one. Already
    // queued Win32 wakeups also carry the generation that owns their task.
    pub(super) fn reset(&self) {
        let pending = {
            let mut state = self.0.lock().unwrap();
            state.generation = state.generation.wrapping_add(1);
            state.queue.replace(VecDeque::new())
        };
        drop(pending);
    }

    pub(super) fn close(&self) {
        // Captures may schedule more work in Drop. Release the mutex first.
        let pending = self.0.lock().unwrap().queue.take();
        drop(pending);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    struct Capture(Arc<AtomicUsize>);

    impl Drop for Capture {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn rejected_and_cancelled_tasks_release_captures_once() {
        let tasks = ThreadTasks::new();
        let dropped = Arc::new(AtomicUsize::new(0));
        let never_run = || {
            let capture = Capture(dropped.clone());
            move || {
                drop(capture);
                panic!("cancelled task executed");
            }
        };

        tasks
            .post(0, never_run(), || Err(io::ErrorKind::WouldBlock.into()))
            .unwrap_err();
        assert_eq!(dropped.load(Ordering::SeqCst), 1);
        tasks.run_next(0);
        tasks.post(0, never_run(), || Ok(())).unwrap();
        tasks.close();
        assert_eq!(dropped.load(Ordering::SeqCst), 2);
        tasks
            .post(0, never_run(), || panic!("woke closed loop"))
            .unwrap_err();
        tasks.run_next(0);
        tasks.close();
        assert_eq!(dropped.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn next_run_discards_old_work_and_rejects_stale_wakes_and_windows() {
        let tasks = ThreadTasks::new();
        let old = tasks.generation();
        let dropped = Arc::new(AtomicUsize::new(0));
        let capture = Capture(dropped.clone());
        tasks.post(old, move || drop(capture), || Ok(())).unwrap();
        tasks.reset();
        assert_eq!(dropped.load(Ordering::SeqCst), 1);
        tasks.check_open(old).unwrap_err();
        tasks
            .post(old, || {}, || panic!("stale window posted a wake"))
            .unwrap_err();

        let next = tasks.generation();
        tasks.check_open(next).unwrap();
        let executed = Arc::new(AtomicUsize::new(0));
        let count = executed.clone();
        tasks
            .post(
                next,
                move || {
                    count.fetch_add(1, Ordering::SeqCst);
                },
                || Ok(()),
            )
            .unwrap();
        tasks.run_next(old);
        assert_eq!(executed.load(Ordering::SeqCst), 0);
        tasks.run_next(next);
        assert_eq!(executed.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn executes_once_in_order_and_allows_reentry() {
        let tasks = Arc::new(ThreadTasks::new());
        let count = Arc::new(AtomicUsize::new(0));
        for expected in 0..2 {
            let nested = tasks.clone();
            let count = count.clone();
            tasks
                .post(
                    0,
                    move || {
                        assert_eq!(count.fetch_add(1, Ordering::SeqCst), expected);
                        nested.check_open(0).unwrap();
                    },
                    || Ok(()),
                )
                .unwrap();
        }
        tasks.run_next(0);
        tasks.run_next(0);
        tasks.run_next(0);
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }
}
