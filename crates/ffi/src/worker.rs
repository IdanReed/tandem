//! A Rust-side effect handler on its own thread (the S2 store worker,
//! generalised): one thread owns the handler's state and serves requests in
//! FIFO order; results go back through the
//! [`EffectRouter`](crux_core::effects::EffectRouter) via [`ResolveSink`],
//! which re-routes any follow-up effects.
//!
//! [`Worker::shutdown`] (also run on drop) closes the queue, lets the thread
//! finish every request already queued, and waits for it, so a fresh core on
//! the same files never races the previous one.

use std::{
    sync::{
        Mutex, MutexGuard, PoisonError, Weak,
        mpsc::{Sender, channel},
    },
    thread::{self, JoinHandle},
};

use crux_core::{Request, capability::Operation, effects::ResolveSink};

pub struct Worker<Op: Operation> {
    jobs: Mutex<Option<Sender<Request<Op>>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl<Op> Worker<Op>
where
    Op: Operation + Send + 'static,
{
    /// Start the thread. `init` runs on it (open files off the caller's
    /// thread); `run` serves each request.
    ///
    /// # Panics
    /// If the OS refuses to spawn a thread.
    pub fn spawn<R, S>(
        name: &str,
        sink: Weak<R>,
        init: impl FnOnce() -> S + Send + 'static,
        run: impl Fn(&mut S, &Op) -> Op::Output + Send + 'static,
    ) -> Self
    where
        R: ResolveSink<Op> + Send + Sync + 'static,
    {
        let (jobs, queue) = channel::<Request<Op>>();
        let thread = thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let mut state = init();
                while let Ok(mut request) = queue.recv() {
                    let output = run(&mut state, &request.operation);
                    // While the router is being torn down there is nobody to
                    // tell, but the work above still happened.
                    if let Some(sink) = sink.upgrade() {
                        // Only fails if this request was already resolved,
                        // which a once-only request never is.
                        let _ = sink.resolve_request(&mut request, output);
                    }
                }
            })
            .expect("failed to spawn a worker thread");
        Worker {
            jobs: Mutex::new(Some(jobs)),
            thread: Mutex::new(Some(thread)),
        }
    }

    /// Queue a request. Never blocks on I/O. Dropped after [`Self::shutdown`].
    pub fn handle(&self, request: Request<Op>) {
        if let Some(jobs) = &*lock(&self.jobs) {
            // Err only once the thread has exited, i.e. during teardown.
            let _ = jobs.send(request);
        }
    }

    /// Stop accepting requests, finish the queued ones, and wait for the
    /// thread (unless called on it). Idempotent.
    ///
    /// Requests resolved meanwhile still route their follow-up effects, so
    /// the shell's `process_effects` must not block on the calling thread.
    pub fn shutdown(&self) {
        drop(lock(&self.jobs).take());
        let thread = lock(&self.thread).take();
        if let Some(thread) = thread
            && thread.thread().id() != thread::current().id()
        {
            let _ = thread.join();
        }
    }
}

impl<Op: Operation> Drop for Worker<Op> {
    fn drop(&mut self) {
        drop(lock(&self.jobs).take());
        if let Some(thread) = lock(&self.thread).take()
            && thread.thread().id() != thread::current().id()
        {
            let _ = thread.join();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
