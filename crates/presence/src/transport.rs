use crate::protocol::Pipe;
use std::io;

pub trait Connector: Send + 'static {
    fn connect(&self) -> io::Result<Box<dyn Pipe>>;
}

pub struct DiscordConnector;

#[cfg(windows)]
mod native {
    use super::*;
    use std::fs::{File, OpenOptions};
    use std::io::{Read, Write};
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;

    const PIPE_COUNT: u32 = 10;

    pub struct NamedPipe(File);

    impl Read for NamedPipe {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.0.read(buffer)
        }
    }

    impl Write for NamedPipe {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            self.0.write(buffer)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }

    impl Pipe for NamedPipe {
        fn available(&mut self) -> io::Result<usize> {
            let mut bytes: u32 = 0;
            let handle = self.0.as_raw_handle();
            let succeeded = unsafe {
                PeekNamedPipe(
                    handle as _,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut bytes,
                    std::ptr::null_mut(),
                )
            };
            if succeeded == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(bytes as usize)
        }
    }

    impl Connector for DiscordConnector {
        fn connect(&self) -> io::Result<Box<dyn Pipe>> {
            let mut last_error = io::Error::from(io::ErrorKind::NotFound);
            for index in 0..PIPE_COUNT {
                let path = format!(r"\\.\pipe\discord-ipc-{index}");
                match OpenOptions::new().read(true).write(true).open(path) {
                    Ok(file) => return Ok(Box::new(NamedPipe(file))),
                    Err(error) => last_error = error,
                }
            }
            Err(last_error)
        }
    }
}

#[cfg(not(windows))]
impl Connector for DiscordConnector {
    fn connect(&self) -> io::Result<Box<dyn Pipe>> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}
