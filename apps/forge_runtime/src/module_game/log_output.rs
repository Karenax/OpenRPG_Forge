//! Native module logs. Keep formatting and timestamps on the emitting thread.
use bevy::{
    log::BoxedFmtLayer,
    prelude::{App, Resource},
};
use std::{
    io::{self, Write},
    sync::{
        Arc, Mutex,
        mpsc::{self, SyncSender},
    },
    thread::{self, JoinHandle},
};

// Absorb short stalls. Sustained overload applies backpressure instead of
// silently discarding diagnostic evidence or growing the queue indefinitely.
const CAPACITY: usize = 4096;

enum Message {
    Record(Vec<u8>),
    Flush(SyncSender<io::Result<()>>),
}

#[derive(Clone)]
struct Output(Arc<Mutex<Option<SyncSender<Message>>>>);

impl Output {
    fn enqueue(&self, message: Message) -> bool {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .is_some_and(|tx| tx.send(message).is_ok())
    }
}

impl Write for Output {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.enqueue(Message::Record(buf.to_vec())) {
            Ok(buf.len())
        } else {
            // The global subscriber can outlive the app.
            io::stderr().write(buf)
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        let (done, reply) = mpsc::sync_channel(1);
        if self.enqueue(Message::Flush(done)) {
            return reply.recv().map_err(|_| io::ErrorKind::BrokenPipe)?;
        }
        io::stderr().flush()
    }
}

#[derive(Resource)]
pub(super) struct Drain {
    output: Output,
    worker: Option<JoinHandle<io::Result<()>>>,
}

impl Drain {
    fn start(mut sink: impl Write + Send + 'static) -> io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(CAPACITY);
        let worker = thread::Builder::new()
            .name("forge-log".into())
            .spawn(move || {
                for message in rx {
                    match message {
                        Message::Record(bytes) => sink.write_all(&bytes)?,
                        Message::Flush(reply) => {
                            let _ = reply.send(sink.flush());
                        }
                    }
                }
                sink.flush()
            })?;
        Ok(Self {
            output: Output(Arc::new(Mutex::new(Some(tx)))),
            worker: Some(worker),
        })
    }
}

impl Drop for Drain {
    fn drop(&mut self) {
        self.output
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(worker) = self.worker.take()
            && !matches!(worker.join(), Ok(Ok(())))
        {
            let _ = writeln!(
                io::stderr(),
                "Forge log writer failed, diagnostic output may be incomplete"
            );
        }
    }
}

pub(super) fn layer(app: &mut App) -> Option<BoxedFmtLayer> {
    let drain = Drain::start(io::stderr()).ok()?;
    let output = drain.output.clone();
    app.insert_resource(drain);
    Some(Box::new(
        tracing_subscriber::fmt::layer().with_writer(move || output.clone()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct PausedSink {
        resume: mpsc::Receiver<()>,
        received: Arc<Mutex<Vec<u8>>>,
    }

    impl Write for PausedSink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let mut received = self.received.lock().unwrap();
            if received.is_empty() {
                self.resume
                    .recv_timeout(Duration::from_secs(3))
                    .map_err(|_| io::ErrorKind::TimedOut)?;
            }
            received.extend(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn concurrent_producers_keep_each_stream_in_order() {
        let received = Arc::new(Mutex::new(Vec::new()));
        let (resume, gate) = mpsc::channel();
        resume.send(()).unwrap();
        let drain = Drain::start(PausedSink {
            resume: gate,
            received: received.clone(),
        })
        .unwrap();
        thread::scope(|scope| {
            for id in 0..4 {
                let mut output = drain.output.clone();
                scope.spawn(move || {
                    for seq in 0..=255 {
                        output.write_all(&[id, seq]).unwrap();
                    }
                });
            }
        });
        drop(drain);
        let bytes = received.lock().unwrap();
        assert_eq!(bytes.len(), 4 * 256 * 2);
        for id in 0..4 {
            assert!(
                bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .filter(|b| b[0] == id)
                    .map(|b| b[1])
                    .eq(0..=255)
            );
        }
    }

    #[test]
    fn slow_sink_does_not_hold_producer_and_shutdown_drains_in_order() {
        let received = Arc::new(Mutex::new(Vec::new()));
        let (resume, gate) = mpsc::channel();
        let drain = Drain::start(PausedSink {
            resume: gate,
            received: received.clone(),
        })
        .unwrap();
        let mut output = drain.output.clone();
        let expected = (0..=255).cycle().take(CAPACITY * 2).collect::<Vec<u8>>();
        for byte in &expected[..256] {
            output.write_all(&[*byte]).unwrap();
        }
        resume.send(()).unwrap();
        output.flush().unwrap();
        assert_eq!(*received.lock().unwrap(), expected[..256]);
        for byte in &expected[256..] {
            output.write_all(&[*byte]).unwrap();
        }
        drop(drain);
        assert_eq!(*received.lock().unwrap(), expected);
        assert!(!output.enqueue(Message::Record(Vec::new())));
    }
}
