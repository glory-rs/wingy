use std::collections::VecDeque;
use std::io;
use std::sync::Mutex;

type Task = Box<dyn FnOnce() + Send>;

/// The event loop owns queued closures. Win32 messages carry no pointers.
pub(super) struct ThreadTasks(Mutex<Option<VecDeque<Task>>>);

impl ThreadTasks {
    pub(super) fn new() -> Self {
        Self(Mutex::new(Some(VecDeque::new())))
    }

    pub(super) fn check_open(&self) -> io::Result<()> {
        if self.0.lock().unwrap().is_some() {
            Ok(())
        } else {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    pub(super) fn post(
        &self,
        task: impl FnOnce() + Send + 'static,
        wake: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        // PostMessageW never waits for the receiver. Hold the lock through posting
        // so the receiver cannot consume the wake before the task is visible.
        let mut guard = self.0.lock().unwrap();
        let queue = guard.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        wake()?;
        queue.push_back(Box::new(task));
        Ok(())
    }

    pub(super) fn run_next(&self) {
        let task = self
            .0
            .lock()
            .unwrap()
            .as_mut()
            .and_then(VecDeque::pop_front);
        if let Some(task) = task {
            task();
        }
    }

    pub(super) fn close(&self) {
        // Captures may schedule more work in Drop. Release the mutex first.
        let pending = self.0.lock().unwrap().take();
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
            .post(never_run(), || Err(io::ErrorKind::WouldBlock.into()))
            .unwrap_err();
        assert_eq!(dropped.load(Ordering::SeqCst), 1);
        tasks.run_next();
        tasks.post(never_run(), || Ok(())).unwrap();
        tasks.close();
        assert_eq!(dropped.load(Ordering::SeqCst), 2);
        tasks
            .post(never_run(), || panic!("woke closed loop"))
            .unwrap_err();
        tasks.run_next();
        tasks.close();
        assert_eq!(dropped.load(Ordering::SeqCst), 3);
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
                    move || {
                        assert_eq!(count.fetch_add(1, Ordering::SeqCst), expected);
                        nested.check_open().unwrap();
                    },
                    || Ok(()),
                )
                .unwrap();
        }
        tasks.run_next();
        tasks.run_next();
        tasks.run_next();
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }
}
