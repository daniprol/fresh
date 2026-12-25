//! Where the output and the errors of commands go: the terminal, a file, or a
//! variable.
//!
//! The shell has one stream for each (`shell.output` and `shell.errors`). To run
//! `ls > files.txt`, it changes the first one while `ls` runs.

use std::fs::File;
use std::io::{PipeReader, PipeWriter, Read, Result, Write};
use std::process::Stdio;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long to wait for the last errors of a program that has already ended.
const LAST_ERRORS: Duration = Duration::from_millis(200);

/// A clone writes to the same place.
#[derive(Debug, Clone)]
pub enum Stream {
    /// The normal output of the shell itself, usually the terminal.
    Output,
    /// The error output of the shell itself, usually the terminal too.
    Errors,
    /// `> file`
    File(Arc<File>),
    /// To the shell, as in `$(command)`. See [`Capture`].
    Pipe(Arc<PipeWriter>),
}

impl Stream {
    pub fn write(&self, bytes: &[u8]) -> Result<()> {
        match self {
            // Not `print!`, which would crash the shell if the output is closed.
            Stream::Output => std::io::stdout().write_all(bytes),
            Stream::Errors => std::io::stderr().write_all(bytes),
            // `&` because writing to a shared file needs no exclusive access to it.
            Stream::File(file) => (&mut file.as_ref()).write_all(bytes),
            Stream::Pipe(pipe) => (&mut pipe.as_ref()).write_all(bytes),
        }
    }

    /// The stream in the form that a program we start needs.
    pub fn to_stdio(&self) -> Result<Stdio> {
        Ok(match self {
            // The program writes where the shell does.
            Stream::Output | Stream::Errors => Stdio::inherit(),
            Stream::File(file) => file.try_clone()?.into(),
            Stream::Pipe(pipe) => pipe.try_clone()?.into(),
        })
    }
}

/// Collects what is written to a stream.
///
/// A pipe holds little data, and a program that writes more waits until someone
/// reads it. So a thread reads all the time.
pub struct Capture {
    collected: Arc<Mutex<Vec<u8>>>,
    /// Gets a message when nobody can write to the stream any more.
    ended: Receiver<()>,
}

impl Capture {
    /// Creates a stream and collects what is written to it. With `also_to`, the
    /// text is shown there at the same time.
    pub fn start(also_to: Option<Stream>) -> Result<(Stream, Capture)> {
        let (reader, writer) = std::io::pipe()?;
        let collected = Arc::new(Mutex::new(Vec::new()));
        let (sender, ended) = channel();
        let shared = collected.clone();
        std::thread::spawn(move || {
            collect(reader, &shared, also_to);
            let _ = sender.send(());
        });
        Ok((Stream::Pipe(Arc::new(writer)), Capture { collected, ended }))
    }

    /// Everything that was written, without the newlines at the end. It waits
    /// until all the copies of the stream are gone.
    pub fn finish(self) -> String {
        let _ = self.ended.recv();
        self.text()
    }

    /// Like [`Capture::finish`], but doesn't wait for long. A program can leave
    /// another one running that keeps the stream, like a server.
    pub fn finish_soon(self) -> String {
        let _ = self.ended.recv_timeout(LAST_ERRORS);
        self.text()
    }

    fn text(&self) -> String {
        let bytes = self.collected.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let text = String::from_utf8_lossy(&bytes);
        text.trim_end_matches(['\r', '\n']).to_string()
    }
}

fn collect(mut reader: PipeReader, collected: &Mutex<Vec<u8>>, also_to: Option<Stream>) {
    let mut buffer = [0; 8192];
    loop {
        match reader.read(&mut buffer) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Ok(0) | Err(_) => return,
            Ok(count) => {
                let bytes = &buffer[..count];
                if let Some(stream) = &also_to {
                    let _ = stream.write(bytes);
                }
                if let Ok(mut collected) = collected.lock() {
                    collected.extend_from_slice(bytes);
                }
            }
        }
    }
}
