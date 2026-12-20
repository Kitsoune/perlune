use std::io::{self, Read, Write};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const MAX_PAYLOAD: usize = 64 * 1024;
const HEADER_SIZE: usize = 8;
pub const OPCODE_HANDSHAKE: u32 = 0;
pub const OPCODE_FRAME: u32 = 1;
pub const OPCODE_CLOSE: u32 = 2;
pub const OPCODE_PING: u32 = 3;
pub const OPCODE_PONG: u32 = 4;

pub trait Pipe: Read + Write + Send {
    fn available(&mut self) -> io::Result<usize>;
}

pub struct Frame {
    pub opcode: u32,
    pub payload: Vec<u8>,
}

pub fn write_frame(pipe: &mut dyn Pipe, opcode: u32, payload: &[u8]) -> io::Result<()> {
    if payload.len() > MAX_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "payload too large",
        ));
    }
    let mut buffer = Vec::with_capacity(HEADER_SIZE + payload.len());
    buffer.extend_from_slice(&opcode.to_le_bytes());
    buffer.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    buffer.extend_from_slice(payload);
    pipe.write_all(&buffer)?;
    pipe.flush()
}

fn wait_for_bytes(
    pipe: &mut dyn Pipe,
    wanted: usize,
    deadline: Instant,
    poll: Duration,
) -> io::Result<()> {
    while pipe.available()? < wanted {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "no answer from Discord",
            ));
        }
        sleep(poll);
    }
    Ok(())
}

pub fn read_frame(pipe: &mut dyn Pipe, timeout: Duration, poll: Duration) -> io::Result<Frame> {
    let deadline = Instant::now() + timeout;
    wait_for_bytes(pipe, HEADER_SIZE, deadline, poll)?;
    let mut header = [0u8; HEADER_SIZE];
    pipe.read_exact(&mut header)?;
    let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if length > MAX_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    wait_for_bytes(pipe, length, deadline, poll)?;
    let mut payload = vec![0u8; length];
    pipe.read_exact(&mut payload)?;
    Ok(Frame { opcode, payload })
}

pub fn parse_json(frame: &Frame) -> io::Result<serde_json::Value> {
    serde_json::from_slice(&frame.payload)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

#[cfg(test)]
pub mod memory {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    pub struct MemoryPipe {
        pub incoming: VecDeque<u8>,
        pub outgoing: Vec<u8>,
    }

    impl Read for MemoryPipe {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let count = buffer.len().min(self.incoming.len());
            for slot in buffer.iter_mut().take(count) {
                *slot = self.incoming.pop_front().unwrap_or(0);
            }
            Ok(count)
        }
    }

    impl Write for MemoryPipe {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            self.outgoing.extend_from_slice(buffer);
            Ok(buffer.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Pipe for MemoryPipe {
        fn available(&mut self) -> io::Result<usize> {
            Ok(self.incoming.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::memory::MemoryPipe;
    use super::*;

    const SHORT: Duration = Duration::from_millis(30);
    const POLL: Duration = Duration::from_millis(1);

    #[test]
    fn writes_little_endian_header() {
        let mut pipe = MemoryPipe::default();
        write_frame(&mut pipe, OPCODE_FRAME, b"{}").unwrap();
        assert_eq!(pipe.outgoing, [1, 0, 0, 0, 2, 0, 0, 0, b'{', b'}']);
    }

    #[test]
    fn reads_what_was_written() {
        let mut writer = MemoryPipe::default();
        write_frame(&mut writer, OPCODE_PING, b"{\"a\":1}").unwrap();
        let mut reader = MemoryPipe::default();
        reader.incoming.extend(writer.outgoing);
        let frame = read_frame(&mut reader, SHORT, POLL).unwrap();
        assert_eq!(frame.opcode, OPCODE_PING);
        assert_eq!(parse_json(&frame).unwrap()["a"], 1);
    }

    #[test]
    fn oversized_frame_is_rejected() {
        let mut pipe = MemoryPipe::default();
        pipe.incoming.extend(1u32.to_le_bytes());
        pipe.incoming
            .extend(((MAX_PAYLOAD + 1) as u32).to_le_bytes());
        let error = read_frame(&mut pipe, SHORT, POLL).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        let mut sink = MemoryPipe::default();
        let too_big = vec![0u8; MAX_PAYLOAD + 1];
        assert!(write_frame(&mut sink, 1, &too_big).is_err());
    }

    #[test]
    fn truncated_frame_times_out() {
        let mut pipe = MemoryPipe::default();
        pipe.incoming.extend(1u32.to_le_bytes());
        pipe.incoming.extend(10u32.to_le_bytes());
        pipe.incoming.extend(b"abc".iter().copied());
        let error = read_frame(&mut pipe, SHORT, POLL).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn malformed_json_is_invalid_data() {
        let frame = Frame {
            opcode: 1,
            payload: b"nope".to_vec(),
        };
        assert_eq!(
            parse_json(&frame).err().unwrap().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
