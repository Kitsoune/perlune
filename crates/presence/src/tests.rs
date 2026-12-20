use crate::protocol::{OPCODE_FRAME, OPCODE_HANDSHAKE, Pipe, write_frame};
use crate::transport::Connector;
use crate::worker::Timing;
use crate::{Presence, Status, Work};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TIMING: Timing = Timing {
    retry: Duration::from_millis(100),
    min_gap: Duration::from_millis(150),
    response: Duration::from_secs(1),
    poll: Duration::from_millis(2),
    idle_wake: Duration::from_millis(20),
};

#[derive(Default)]
struct Server {
    accepting: bool,
    generation: u32,
    connects: usize,
    frames: Vec<(u32, Value)>,
}

#[derive(Clone)]
struct FakeDiscord(Arc<Mutex<Server>>);

impl FakeDiscord {
    fn new(accepting: bool) -> Self {
        FakeDiscord(Arc::new(Mutex::new(Server {
            accepting,
            ..Server::default()
        })))
    }

    fn connects(&self) -> usize {
        self.0.lock().unwrap().connects
    }

    fn activities(&self) -> Vec<Value> {
        let server = self.0.lock().unwrap();
        server
            .frames
            .iter()
            .filter(|(opcode, body)| *opcode == OPCODE_FRAME && body["cmd"] == "SET_ACTIVITY")
            .map(|(_, body)| body["args"]["activity"].clone())
            .collect()
    }

    fn close_connections(&self) {
        self.0.lock().unwrap().generation += 1;
    }
}

struct FakePipe {
    server: Arc<Mutex<Server>>,
    generation: u32,
    inbox: VecDeque<u8>,
}

impl FakePipe {
    fn answer(&mut self, body: Value) {
        let mut reply = crate::protocol::memory::MemoryPipe::default();
        write_frame(&mut reply, OPCODE_FRAME, body.to_string().as_bytes()).unwrap();
        self.inbox.extend(reply.outgoing);
    }
}

impl Connector for FakeDiscord {
    fn connect(&self) -> io::Result<Box<dyn Pipe>> {
        let mut server = self.0.lock().unwrap();
        if !server.accepting {
            return Err(io::ErrorKind::NotFound.into());
        }
        server.connects += 1;
        let generation = server.generation;
        Ok(Box::new(FakePipe {
            server: Arc::clone(&self.0),
            generation,
            inbox: VecDeque::new(),
        }))
    }
}

impl Read for FakePipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = buffer.len().min(self.inbox.len());
        for slot in buffer.iter_mut().take(count) {
            *slot = self.inbox.pop_front().unwrap_or(0);
        }
        Ok(count)
    }
}

impl Write for FakePipe {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let opcode = u32::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]);
        let body: Value = serde_json::from_slice(&buffer[8..]).unwrap();
        self.server
            .lock()
            .unwrap()
            .frames
            .push((opcode, body.clone()));
        if opcode == OPCODE_HANDSHAKE {
            self.answer(json!({ "cmd": "DISPATCH", "evt": "READY", "data": {} }));
        } else {
            self.answer(json!({ "cmd": "SET_ACTIVITY", "evt": null, "data": {} }));
        }
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Pipe for FakePipe {
    fn available(&mut self) -> io::Result<usize> {
        if self.server.lock().unwrap().generation != self.generation {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Ok(self.inbox.len())
    }
}

fn wait_until(condition: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn presence_with(fake: &FakeDiscord) -> Presence {
    Presence::start_with(Box::new(fake.clone()), TIMING)
}

#[test]
fn disabled_makes_no_connection_attempt() {
    let fake = FakeDiscord::new(true);
    let presence = presence_with(&fake);
    presence.set_work(Work::Loom);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(fake.connects(), 0);
    assert_eq!(presence.status(), Status::Disabled);
}

#[test]
fn connects_and_sends_the_activity() {
    let fake = FakeDiscord::new(true);
    let presence = presence_with(&fake);
    presence.set_work(Work::BrickStitch);
    presence.set_enabled(true);
    assert!(wait_until(|| fake.activities().len() == 1));
    assert_eq!(presence.status(), Status::Connected);
    let activity = &fake.activities()[0];
    assert_eq!(activity["state"], "Designing a Brick Stitch pattern");
    assert_eq!(activity["assets"]["small_image"], "brick-stitch");
}

#[test]
fn rapid_changes_are_coalesced_and_end_with_latest() {
    let fake = FakeDiscord::new(true);
    let presence = presence_with(&fake);
    presence.set_enabled(true);
    assert!(wait_until(|| fake.activities().len() == 1));
    let started = Instant::now();
    for work in [
        Work::PreparingPicture,
        Work::BrickStitch,
        Work::Idle,
        Work::Loom,
    ] {
        presence.set_work(work);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(wait_until(|| fake.activities().len() == 2));
    std::thread::sleep(Duration::from_millis(400));
    let activities = fake.activities();
    assert_eq!(activities.len(), 2);
    assert_eq!(activities[1]["state"], "Designing a bead loom pattern");
    assert!(started.elapsed() >= TIMING.min_gap);
}

#[test]
fn disabling_clears_activity() {
    let fake = FakeDiscord::new(true);
    let presence = presence_with(&fake);
    presence.set_enabled(true);
    assert!(wait_until(|| fake.activities().len() == 1));
    presence.set_enabled(false);
    assert!(wait_until(|| fake.activities().len() == 2));
    assert!(fake.activities()[1].is_null());
    assert!(wait_until(|| presence.status() == Status::Disabled));
}

#[test]
fn reconnects_after_server_closes_and_resends() {
    let fake = FakeDiscord::new(true);
    let presence = presence_with(&fake);
    presence.set_work(Work::Loom);
    presence.set_enabled(true);
    assert!(wait_until(|| fake.activities().len() == 1));
    fake.close_connections();
    assert!(wait_until(
        || fake.connects() == 2 && fake.activities().len() == 2
    ));
    assert_eq!(
        fake.activities()[1]["state"],
        "Designing a bead loom pattern"
    );
    assert_eq!(presence.status(), Status::Connected);
}

#[test]
fn late_discord_is_found_by_retrying() {
    let fake = FakeDiscord::new(false);
    let presence = presence_with(&fake);
    presence.set_enabled(true);
    assert!(wait_until(|| presence.status() == Status::Searching));
    fake.0.lock().unwrap().accepting = true;
    assert!(wait_until(|| presence.status() == Status::Connected));
}

#[test]
fn dropping_while_discord_is_absent_is_fast() {
    let fake = FakeDiscord::new(false);
    let presence = presence_with(&fake);
    presence.set_enabled(true);
    std::thread::sleep(Duration::from_millis(50));
    let started = Instant::now();
    drop(presence);
    assert!(started.elapsed() < Duration::from_millis(300));
}

#[test]
fn only_known_keys_reach_discord() {
    let fake = FakeDiscord::new(true);
    let presence = presence_with(&fake);
    presence.set_enabled(true);
    assert!(wait_until(|| fake.activities().len() == 1));
    let server = fake.0.lock().unwrap();
    let (_, handshake) = &server.frames[0];
    assert_eq!(handshake["client_id"], crate::worker::APPLICATION_ID);
    let (_, command) = &server.frames[1];
    let mut keys: Vec<&String> = command.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["args", "cmd", "nonce"]);
    let mut args: Vec<&String> = command["args"].as_object().unwrap().keys().collect();
    args.sort();
    assert_eq!(args, ["activity", "pid"]);
}
