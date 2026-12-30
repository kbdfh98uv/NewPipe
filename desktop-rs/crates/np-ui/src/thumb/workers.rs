// SPDX-License-Identifier: GPL-3.0-or-later
use super::{DIR, Item, Request, Session, initial_usage, load, session, store};
use eframe::egui::Context;
use std::{
    collections::VecDeque,
    fs, io,
    path::Path,
    sync::{Arc, Condvar, Mutex, OnceLock, atomic::Ordering, mpsc::SyncSender},
    time::Duration,
};

type Usage = Arc<OnceLock<Mutex<u64>>>;

#[derive(Default)]
struct State {
    jobs: VecDeque<Request>,
    running: usize,
    closed: bool,
    http: Option<Session>,
}

// Submission and retirement share a lock: a job cannot be stranded if the
// last worker times out just as a new grid becomes visible. Network, disk,
// image decoding, channel sends and TLS teardown all run outside that lock.
#[derive(Default)]
pub(super) struct Workers {
    state: Mutex<State>,
    ready: Condvar,
    size: (u32, u32),
    disk_limit: u64,
    pub(super) nano: bool,
}

impl Workers {
    pub(super) fn new(size: (u32, u32), disk_limit: u64, nano: bool) -> Arc<Self> {
        Arc::new(Self {
            size,
            disk_limit,
            nano,
            ..Default::default()
        })
    }

    // None starts just the initial disk scan for an existing cache.
    pub(super) fn submit(
        self: &Arc<Self>,
        ctx: &Context,
        out: &SyncSender<Item>,
        disk: &Usage,
        job: Option<Request>,
    ) -> io::Result<bool> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Cola de miniaturas cerrada"))?;
        let (limit, capacity) = if self.nano { (1, 4) } else { (2, 12) };
        if state.jobs.len() >= capacity {
            return Ok(false);
        }
        if state.running < limit {
            let workers = self.clone();
            let (ctx, out, disk) = (ctx.clone(), out.clone(), disk.clone());
            match std::thread::Builder::new()
                .name("np-thumbnail".into())
                .stack_size(768 * 1024)
                .spawn(move || workers.run(ctx, out, disk))
            {
                Ok(_) => state.running += 1,
                Err(e) if state.running == 0 => return Err(e),
                Err(_) => (), // The other worker can still drain the queue.
            }
        }
        if let Some(job) = job {
            state.jobs.push_back(job);
            self.ready.notify_one();
        }
        Ok(true)
    }

    fn next(&self) -> Option<(Request, Session)> {
        let idle = Duration::from_secs(if self.nano { 5 } else { 30 });
        let (mut state, _) = self
            .ready
            .wait_timeout_while(self.state.lock().ok()?, idle, |s| {
                !s.closed && s.jobs.is_empty()
            })
            .ok()?;
        if let Some(job) = state.jobs.pop_front() {
            let agent = state.http.get_or_insert_with(|| session(self.nano)).clone();
            return Some((job, agent));
        }
        state.running -= 1;
        if state.running == 0 {
            let session = state.http.take();
            drop(state);
            drop(session);
        }
        None
    }

    // The UI discards only jobs that have not been claimed by a worker.
    // Claimed jobs still use their cancellation ticket and send completion.
    pub(super) fn discard_cancelled(&self, mut discarded: impl FnMut(&str)) {
        if let Ok(mut state) = self.state.lock() {
            state.jobs.retain(|job| {
                if job.cancel.load(Ordering::Relaxed) {
                    discarded(&job.url);
                    false
                } else {
                    true
                }
            });
        }
    }

    pub(super) fn close(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.closed = true;
            state.jobs.clear();
            self.ready.notify_all();
        }
    }

    fn run(&self, ctx: Context, out: SyncSender<Item>, disk: Usage) {
        let max = self.disk_limit;
        let usage = disk.get_or_init(|| {
            if max > 0 {
                let _ = fs::create_dir_all(DIR);
            }
            Mutex::new(initial_usage(max))
        });
        let mut scratch = Vec::new();
        let reuse_limit = if self.nano { 16 * 1024 } else { 64 * 1024 };
        while let Some((Request { url, cancel }, agent)) = self.next() {
            let (image, save) =
                match load(&agent, &url, usage, max, self.size, &cancel, &mut scratch) {
                    Some((image, path)) if !cancel.load(Ordering::Relaxed) => (Some(image), path),
                    _ => (None, None),
                };
            // Publish before disk I/O. If both slots are busy, use the time
            // to persist the image before blocking on the bounded channel.
            let deferred = match out.try_send((url, image)) {
                Ok(()) => {
                    crate::notify_ready(&ctx);
                    None
                }
                Err(std::sync::mpsc::TrySendError::Full(item)) => Some(item),
                Err(std::sync::mpsc::TrySendError::Disconnected(_)) => return,
            };
            if let Some(path) = save
                && !cancel.load(Ordering::Relaxed)
            {
                store(Path::new(&path), &scratch, usage, max);
            }
            if scratch.capacity() > reuse_limit {
                scratch = Vec::new();
            } else {
                scratch.clear();
            }
            if let Some(item) = deferred {
                if out.send(item).is_err() {
                    return;
                }
                crate::notify_ready(&ctx);
            }
        }
    }
}
