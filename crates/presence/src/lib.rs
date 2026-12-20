mod activity;
mod protocol;
mod transport;
mod worker;

#[cfg(test)]
mod tests;

pub use activity::Work;

use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use worker::{Command, SharedStatus, Timing, Worker};

const EXIT_GRACE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Disabled = 0,
    Searching = 1,
    Connected = 2,
}

pub struct Presence {
    commands: Sender<Command>,
    finished: std::sync::mpsc::Receiver<()>,
    status: Arc<SharedStatus>,
    thread: Option<JoinHandle<()>>,
    last_work: std::sync::Mutex<Work>,
}

impl Presence {
    pub fn start() -> Self {
        Self::start_with(Box::new(transport::DiscordConnector), Timing::REAL)
    }

    pub(crate) fn start_with(connector: Box<dyn transport::Connector>, timing: Timing) -> Self {
        let (commands, receiver) = channel();
        let (finished_sender, finished) = channel();
        let status = Arc::new(SharedStatus::new());
        let worker = Worker {
            commands: receiver,
            finished: finished_sender,
            status: Arc::clone(&status),
            connector,
            timing,
        };
        let thread = thread::Builder::new()
            .name("perlune-presence".into())
            .spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worker.run()));
            })
            .ok();
        Presence {
            commands,
            finished,
            status,
            thread,
            last_work: Default::default(),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        let _ = self.commands.send(Command::Enabled(enabled));
    }

    pub fn set_work(&self, work: Work) {
        if let Ok(mut last) = self.last_work.lock() {
            if *last == work {
                return;
            }
            *last = work;
        }
        let _ = self.commands.send(Command::Work(work));
    }

    pub fn status(&self) -> Status {
        self.status.get()
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
        if self.thread.is_some() {
            let _ = self.finished.recv_timeout(EXIT_GRACE);
        }
    }
}
