use crate::Status;
use crate::activity::{Work, build_activity};
use crate::protocol::{
    OPCODE_CLOSE, OPCODE_FRAME, OPCODE_HANDSHAKE, OPCODE_PING, OPCODE_PONG, Pipe, parse_json,
    read_frame, write_frame,
};
use crate::transport::Connector;
use serde_json::{Value, json};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const APPLICATION_ID: &str = "1584237078055620763";
const LONG_WAIT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
pub struct Timing {
    pub retry: Duration,
    pub min_gap: Duration,
    pub response: Duration,
    pub poll: Duration,
    pub idle_wake: Duration,
}

impl Timing {
    pub const REAL: Timing = Timing {
        retry: Duration::from_secs(15),
        min_gap: Duration::from_secs(4),
        response: Duration::from_secs(2),
        poll: Duration::from_millis(10),
        idle_wake: Duration::from_secs(1),
    };
}

pub enum Command {
    Enabled(bool),
    Work(Work),
    Shutdown,
}

pub struct SharedStatus(AtomicU8);

impl SharedStatus {
    pub fn new() -> Self {
        SharedStatus(AtomicU8::new(0))
    }

    pub fn get(&self) -> Status {
        match self.0.load(Ordering::Relaxed) {
            1 => Status::Searching,
            2 => Status::Connected,
            _ => Status::Disabled,
        }
    }

    fn set(&self, status: Status) {
        self.0.store(status as u8, Ordering::Relaxed);
    }
}

struct Session {
    pipe: Box<dyn Pipe>,
    nonce: u64,
    timing: Timing,
}

impl Session {
    fn open(connector: &dyn Connector, timing: Timing) -> io::Result<Session> {
        let mut pipe = connector.connect()?;
        let hello = json!({ "v": 1, "client_id": APPLICATION_ID }).to_string();
        write_frame(pipe.as_mut(), OPCODE_HANDSHAKE, hello.as_bytes())?;
        let frame = read_frame(pipe.as_mut(), timing.response, timing.poll)?;
        let answer = parse_json(&frame)?;
        if frame.opcode != OPCODE_FRAME || answer["evt"] != "READY" {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionRefused,
                "no READY event",
            ));
        }
        Ok(Session {
            pipe,
            nonce: 0,
            timing,
        })
    }

    fn command(&self, nonce: u64, activity: Option<Value>) -> String {
        json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": activity },
            "nonce": nonce.to_string(),
        })
        .to_string()
    }

    fn set_activity(&mut self, activity: Value) -> io::Result<()> {
        self.nonce += 1;
        let body = self.command(self.nonce, Some(activity));
        write_frame(self.pipe.as_mut(), OPCODE_FRAME, body.as_bytes())?;
        let frame = read_frame(self.pipe.as_mut(), self.timing.response, self.timing.poll)?;
        match frame.opcode {
            OPCODE_FRAME if parse_json(&frame)?["evt"] != "ERROR" => Ok(()),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Discord refused the activity",
            )),
        }
    }

    fn clear(&mut self) {
        let body = self.command(self.nonce + 1, None);
        let _ = write_frame(self.pipe.as_mut(), OPCODE_FRAME, body.as_bytes());
    }

    fn service(&mut self) -> io::Result<()> {
        while self.pipe.available()? >= 8 {
            let frame = read_frame(self.pipe.as_mut(), self.timing.response, self.timing.poll)?;
            match frame.opcode {
                OPCODE_CLOSE => return Err(io::ErrorKind::ConnectionAborted.into()),
                OPCODE_PING => write_frame(self.pipe.as_mut(), OPCODE_PONG, &frame.payload)?,
                _ => {}
            }
        }
        Ok(())
    }
}

pub struct Worker {
    pub commands: Receiver<Command>,
    pub finished: Sender<()>,
    pub status: Arc<SharedStatus>,
    pub connector: Box<dyn Connector>,
    pub timing: Timing,
}

struct State {
    enabled: bool,
    work: Work,
    started_at: u64,
    session: Option<Session>,
    sent: Option<Work>,
    last_send: Option<Instant>,
    next_retry: Instant,
}

impl State {
    fn pending(&self) -> bool {
        self.session.is_some() && self.sent != Some(self.work)
    }
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

impl Worker {
    pub fn run(self) {
        let mut state = State {
            enabled: false,
            work: Work::Idle,
            started_at: 0,
            session: None,
            sent: None,
            last_send: None,
            next_retry: Instant::now(),
        };
        loop {
            match self.commands.recv_timeout(self.wait_time(&state)) {
                Ok(Command::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(command) => self.apply(&mut state, command),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.tick(&mut state);
        }
        if let Some(session) = state.session.as_mut() {
            session.clear();
        }
        let _ = self.finished.send(());
    }

    fn apply(&self, state: &mut State, command: Command) {
        match command {
            Command::Enabled(true) if !state.enabled => {
                state.enabled = true;
                state.started_at = unix_seconds();
                state.next_retry = Instant::now();
            }
            Command::Enabled(false) => state.enabled = false,
            Command::Work(work) => state.work = work,
            _ => {}
        }
    }

    fn wait_time(&self, state: &State) -> Duration {
        let now = Instant::now();
        if !state.enabled {
            return LONG_WAIT;
        }
        if state.session.is_none() {
            return state.next_retry.saturating_duration_since(now);
        }
        let mut wait = self.timing.idle_wake;
        if let (true, Some(last)) = (state.pending(), state.last_send) {
            wait = wait.min((last + self.timing.min_gap).saturating_duration_since(now));
        }
        wait
    }

    fn tick(&self, state: &mut State) {
        if !state.enabled {
            if let Some(mut session) = state.session.take() {
                session.clear();
            }
            self.status.set(Status::Disabled);
            return;
        }
        if state.session.is_none() && Instant::now() >= state.next_retry {
            self.try_connect(state);
        }
        if state.session.is_some() && self.drive(state).is_err() {
            state.session = None;
            state.next_retry = Instant::now() + self.timing.retry;
            self.status.set(Status::Searching);
        }
    }

    fn try_connect(&self, state: &mut State) {
        match Session::open(self.connector.as_ref(), self.timing) {
            Ok(session) => {
                state.session = Some(session);
                state.sent = None;
                self.status.set(Status::Connected);
            }
            Err(_) => {
                state.next_retry = Instant::now() + self.timing.retry;
                self.status.set(Status::Searching);
            }
        }
    }

    fn drive(&self, state: &mut State) -> io::Result<()> {
        let due = state
            .last_send
            .is_none_or(|last| last.elapsed() >= self.timing.min_gap);
        let work = state.work;
        let started_at = state.started_at;
        let pending = state.pending();
        let Some(session) = state.session.as_mut() else {
            return Ok(());
        };
        session.service()?;
        if pending && due {
            session.set_activity(build_activity(work, started_at))?;
            state.sent = Some(work);
            state.last_send = Some(Instant::now());
        }
        Ok(())
    }
}
