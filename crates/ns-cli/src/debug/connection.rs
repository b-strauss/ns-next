//! The agent's socket, in either direction (`docs/design/debugger.md`,
//! "Launching, the start and the end"): `--debug` listens on 127.0.0.1 at
//! a port the system chooses and guards it with a token, `--debug-connect`
//! connects to a client that listens. Each connection is read on a thread
//! of its own, which hands the agent every message it reads.

use std::io::{BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::agent::Input;
use super::wire;

/// The token's length: 128 bits from the operating system's random source.
const TOKEN_BYTES: usize = 16;

/// The secret a client presents in `attach` to the listening socket, which
/// any user of the machine can reach.
pub(crate) struct Token {
    bytes: [u8; TOKEN_BYTES],
}

impl Token {
    pub(crate) fn generate() -> Result<Token, ns_memory::RandomError> {
        let mut bytes = [0; TOKEN_BYTES];
        ns_memory::fill_random(&mut bytes)?;
        Ok(Token { bytes })
    }

    /// The token as the listening line prints it: 32 lowercase hex digits.
    pub(crate) fn hex(&self) -> String {
        self.bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// Whether `presented` is the token. Compared in constant time, so that
    /// how long a refusal takes says nothing of how much of a guess was
    /// right; only the length, which is no secret, decides at once.
    pub(crate) fn is_presented_by(&self, presented: &str) -> bool {
        let expected = self.hex();
        if presented.len() != expected.len() {
            return false;
        }
        let difference = expected
            .bytes()
            .zip(presented.bytes())
            .fold(0_u8, |difference, (expected, presented)| {
                difference | (expected ^ presented)
            });
        std::hint::black_box(difference) == 0
    }
}

/// How long the acceptor waits after a failed `accept`.
const ACCEPT_RETRY: std::time::Duration = std::time::Duration::from_millis(100);

/// The listening socket on 127.0.0.1, at a port the system chooses.
pub(crate) fn listen() -> std::io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
}

/// Accepts one connection at a time: each is handed to the agent, and the
/// next is accepted only once the agent says the session ended. A client
/// that connects meanwhile waits in the listening socket's backlog.
pub(crate) fn spawn_acceptor(listener: TcpListener, inputs: Sender<Input>, next: Receiver<()>) {
    std::thread::Builder::new()
        .name("ns-next debugger acceptor".to_string())
        .spawn(move || {
            loop {
                let Ok((stream, _)) = listener.accept() else {
                    // A connection that failed before it was accepted: the
                    // next one is awaited, after a pause, so that an error
                    // that persists costs no processor.
                    std::thread::sleep(ACCEPT_RETRY);
                    continue;
                };
                if inputs.send(Input::Connected(stream)).is_err() || next.recv().is_err() {
                    return;
                }
            }
        })
        .expect("spawn the debugger's acceptor");
}

/// Reads the connection numbered `connection` until it ends, handing the
/// agent each message; a frame that is no DAP message ends it too, since
/// nothing after it can be framed, and so does one longer than the
/// connection is read: with `attached`, the listening mode's flag of its
/// `attach`, a peer that has not attached is read short frames only
/// (`wire::UNATTACHED_MAXIMUM_LENGTH`). Fails when no thread can be
/// started for it.
pub(crate) fn spawn_reader(
    stream: TcpStream,
    connection: u64,
    inputs: Sender<Input>,
    attached: Option<Arc<AtomicBool>>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("ns-next debugger reader".to_string())
        .spawn(move || {
            let mut reader = BufReader::new(stream);
            let maximum_length = || match &attached {
                Some(attached) if !attached.load(Ordering::SeqCst) => {
                    wire::UNATTACHED_MAXIMUM_LENGTH
                }
                _ => wire::MAXIMUM_LENGTH,
            };
            while let Ok(Some(message)) = wire::read_message(&mut reader, maximum_length) {
                if inputs
                    .send(Input::Request {
                        connection,
                        message,
                    })
                    .is_err()
                {
                    return;
                }
            }
            let _ = inputs.send(Input::Closed { connection });
        })
        .map(drop)
}

/// How many messages may wait for a client to read them before the agent
/// gives the client up: far more than a session's burst of events and
/// answers, so that only a client that stopped reading fills it.
const WRITE_QUEUE: usize = 1024;

/// How many messages may wait before a droppable one -- a logpoint's
/// line -- is dropped rather than queued: the rest of the queue stays for
/// the responses and the events that carry the session's state, so that a
/// logpoint in a hot loop never fills the queue and ends the session of a
/// client that reads, only more slowly than the program logs.
const DROPPABLE_LIMIT: usize = WRITE_QUEUE * 3 / 4;

/// The agent's end of a connection's writer thread, which writes every
/// message the agent queues, in order, so that the agent never waits on
/// the socket. Each message's whole write is bounded: by the attach
/// deadline while the client has not attached, by the write bound from
/// the message's start once it has, so that a client that reads a few
/// bytes at a time cannot stretch one message's write without end. A
/// write that runs out of its bound, or fails, ends the connection and
/// tells the agent the client left. `let_go` lets the thread write what is
/// queued and then shut the connection down without anyone waiting;
/// `finish` bounds that wait as a whole.
pub(crate) struct Writer {
    queue: SyncSender<serde_json::Value>,
    /// How many messages wait in `queue`, shared with the thread, which
    /// counts each off as it takes it.
    queued: Arc<AtomicUsize>,
    attached: Arc<AtomicBool>,
    departing: Departing,
}

/// A writer thread nothing queues for any more, which writes what is
/// queued and then shuts its connection down. The process's end waits for
/// it (`finish`): a thread the process's end tears down mid-queue loses
/// the messages the agent sent last -- the response to the `disconnect`
/// that ended the session among them.
pub(crate) struct Departing {
    /// The deadline `finish` set, which every write meets as well.
    finish_by: Arc<Mutex<Option<Instant>>>,
    /// Ends the connection, which ends a write that is waiting.
    close: Arc<dyn Fn() + Send + Sync>,
    /// Answers once the thread is done.
    done: Receiver<()>,
    thread: std::thread::JoinHandle<()>,
}

impl Writer {
    /// Queues `message`; `false` when the queue is full -- the client has
    /// not read for that long -- or the writer gave up.
    pub(crate) fn send(&self, message: serde_json::Value) -> bool {
        self.queued.fetch_add(1, Ordering::SeqCst);
        let sent = self.queue.try_send(message).is_ok();
        if !sent {
            self.queued.fetch_sub(1, Ordering::SeqCst);
        }
        sent
    }

    /// Whether a droppable message would be queued now: fewer than
    /// `DROPPABLE_LIMIT` wait.
    pub(crate) fn has_room_for_droppable(&self) -> bool {
        self.queued.load(Ordering::SeqCst) < DROPPABLE_LIMIT
    }

    /// The client attached: its writes are bounded by the write bound from
    /// here on, not by the attach deadline, and its reader reads frames as
    /// long as an attached client's.
    pub(crate) fn mark_attached(&self) {
        self.attached.store(true, Ordering::SeqCst);
    }

    /// Ends the queue: the thread writes what is in it, each message
    /// within its own bound, then shuts the connection down, and nobody
    /// waits for it until the process's end does (`finish`).
    pub(crate) fn let_go(self) -> Departing {
        drop(self.queue);
        self.departing
    }
}

impl Departing {
    /// Whether the thread is done, its connection shut down: nothing is
    /// left to wait for.
    pub(crate) fn is_done(&self) -> bool {
        !matches!(self.done.try_recv(), Err(TryRecvError::Empty))
    }
}

/// Writes what is queued for every one of `writers` within `total` from
/// now, then shuts their connections down; what is left when `total`
/// passed is dropped. One deadline for the whole rest rather than each
/// message's own, since the process's end waits for this: a client that
/// reads a little now and then would otherwise hold it for as many write
/// bounds as messages are queued, and one deadline for every writer
/// rather than one each, so that writers let go by earlier sessions add
/// nothing to that wait.
pub(crate) fn finish(writers: Vec<Departing>, total: Duration) {
    let deadline = Instant::now() + total;
    for writer in &writers {
        *writer
            .finish_by
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(deadline);
    }
    for writer in writers {
        if let Err(RecvTimeoutError::Timeout) = writer
            .done
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        {
            (writer.close)();
        }
        let _ = writer.thread.join();
    }
}

/// Starts the writer of the connection numbered `connection`; `attached`
/// is the flag `Writer::mark_attached` sets, shared with the reader.
pub(crate) fn spawn_writer(
    stream: TcpStream,
    connection: u64,
    inputs: Sender<Input>,
    attach_by: Option<Instant>,
    bound: Duration,
    delay: Duration,
    attached: Arc<AtomicBool>,
) -> std::io::Result<Writer> {
    let closing = stream.try_clone()?;
    let close = move || {
        let _ = closing.shutdown(std::net::Shutdown::Both);
    };
    start_writer(
        stream,
        Arc::new(close),
        WriterBounds {
            connection,
            attach_by,
            bound,
            delay,
        },
        inputs,
        attached,
    )
}

/// What bounds a writer's writes, and the connection it writes.
struct WriterBounds {
    connection: u64,
    attach_by: Option<Instant>,
    bound: Duration,
    /// How long the thread waits before each message's write: zero but
    /// in a debug build's test, which holds every message back so that
    /// whatever ends the process before the writer wrote shows at once.
    delay: Duration,
}

/// The writer thread over `sink`, which `close` ends.
fn start_writer(
    mut sink: impl Sink + Send + 'static,
    close: Arc<dyn Fn() + Send + Sync>,
    bounds: WriterBounds,
    inputs: Sender<Input>,
    attached: Arc<AtomicBool>,
) -> std::io::Result<Writer> {
    let (queue, taken) = std::sync::mpsc::sync_channel::<serde_json::Value>(WRITE_QUEUE);
    let queued = Arc::new(AtomicUsize::new(0));
    let queued_here = Arc::clone(&queued);
    let (finished, done) = std::sync::mpsc::channel();
    let finish_by = Arc::new(Mutex::new(None::<Instant>));
    let attached_here = Arc::clone(&attached);
    let finish_by_here = Arc::clone(&finish_by);
    let close_here = Arc::clone(&close);
    let thread = std::thread::Builder::new()
        .name("ns-next debugger writer".to_string())
        .spawn(move || {
            let mut failed = false;
            for message in taken {
                queued_here.fetch_sub(1, Ordering::SeqCst);
                if !bounds.delay.is_zero() {
                    std::thread::sleep(bounds.delay);
                }
                let own = match bounds.attach_by {
                    Some(attach_by) if !attached_here.load(Ordering::SeqCst) => attach_by,
                    _ => Instant::now() + bounds.bound,
                };
                let finish = *finish_by_here
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let deadline = finish.map_or(own, |finish| finish.min(own));
                let written =
                    wire::frame(&message).and_then(|frame| write_by(&mut sink, &frame, deadline));
                if written.is_err() {
                    failed = true;
                    break;
                }
            }
            close_here();
            if failed {
                let _ = inputs.send(Input::Closed {
                    connection: bounds.connection,
                });
            }
            let _ = finished.send(());
        })?;
    Ok(Writer {
        queue,
        queued,
        attached,
        departing: Departing {
            finish_by,
            close,
            done,
            thread,
        },
    })
}

/// What a writer writes to: the socket, or a test's stand-in for one.
trait Sink {
    /// Bounds the next write's wait for the peer to read.
    fn set_timeout(&mut self, timeout: Duration) -> std::io::Result<()>;
    /// Writes some of `bytes`, answering how many.
    fn write_some(&mut self, bytes: &[u8]) -> std::io::Result<usize>;
}

impl Sink for TcpStream {
    fn set_timeout(&mut self, timeout: Duration) -> std::io::Result<()> {
        self.set_write_timeout(Some(timeout))
    }

    fn write_some(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.write(bytes)
    }
}

/// Writes all of `bytes` by `deadline`. Each write waits only for what is
/// left of it, since a socket's timeout bounds one write, and a peer that
/// reads a little now and then lets every write go on.
fn write_by(sink: &mut impl Sink, bytes: &[u8], deadline: Instant) -> std::io::Result<()> {
    let mut written = 0;
    while written < bytes.len() {
        // A zero timeout is refused by the socket, and would mean none.
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        sink.set_timeout(left)?;
        match sink.write_some(&bytes[written..]) {
            Ok(0) => return Err(std::io::ErrorKind::WriteZero.into()),
            Ok(count) => written += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A peer that reads one byte at a time, each after `pause`, and the
    /// timeouts it was given.
    struct Trickle {
        pause: Duration,
        timeouts: Vec<Duration>,
        /// Set once the connection is closed, which fails every write.
        closed: Arc<AtomicBool>,
    }

    impl Sink for Trickle {
        fn set_timeout(&mut self, timeout: Duration) -> std::io::Result<()> {
            self.timeouts.push(timeout);
            Ok(())
        }

        fn write_some(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if self.closed.load(Ordering::SeqCst) {
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            std::thread::sleep(self.pause);
            Ok(bytes.len().min(1))
        }
    }

    /// `finish` ends within its one deadline however much is queued for a
    /// client that reads a byte at a time: each of the queued messages
    /// would take the trickle far longer than the deadline, all of them
    /// about half a minute, though each stays within its own bound.
    ///
    /// What `finish` takes is held against what writing the queue would
    /// take, not against the deadline plus a margin: past the deadline it
    /// waits for the writer to see the close and for the thread to end,
    /// which on a loaded machine -- the stress gate runs eighteen suites at
    /// once -- took a second for a deadline of 100 ms. The queue cannot be
    /// written faster than a pause per byte, so a `finish` that waited for
    /// it, or for each message's own bound, would take at least that; one
    /// that ends sooner did not wait for the queue, however slowly the
    /// machine schedules its threads.
    #[test]
    fn finish_ends_within_its_deadline_whatever_is_queued() {
        let closed = Arc::new(AtomicBool::new(false));
        let closing = Arc::clone(&closed);
        let pause = Duration::from_millis(5);
        let trickle = Trickle {
            pause,
            timeouts: Vec::new(),
            closed: Arc::clone(&closed),
        };
        let (inputs, _received) = std::sync::mpsc::channel();
        let writer = start_writer(
            trickle,
            Arc::new(move || closing.store(true, Ordering::SeqCst)),
            WriterBounds {
                connection: 1,
                attach_by: None,
                bound: Duration::from_secs(10),
                delay: Duration::ZERO,
            },
            inputs,
            Arc::new(AtomicBool::new(true)),
        )
        .expect("a writer thread");
        let mut queued_bytes = 0;
        for index in 0..200 {
            let message = serde_json::json!({ "index": index });
            queued_bytes += wire::frame(&message).expect("a frame").len();
            assert!(writer.send(message));
        }
        let writing_the_queue = pause * u32::try_from(queued_bytes).expect("a few kilobytes");
        let started = Instant::now();
        finish(vec![writer.let_go()], Duration::from_millis(100));
        let elapsed = started.elapsed();
        assert!(
            elapsed < writing_the_queue,
            "finish took {elapsed:?}, as long as writing the queue, {writing_the_queue:?}"
        );
        assert!(closed.load(Ordering::SeqCst), "the connection is closed");
    }

    /// A writer whose peer reads nothing until `release` is set, then
    /// everything.
    struct Held {
        release: Arc<AtomicBool>,
    }

    impl Sink for Held {
        fn set_timeout(&mut self, _: Duration) -> std::io::Result<()> {
            Ok(())
        }

        fn write_some(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            while !self.release.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(bytes.len())
        }
    }

    /// Droppable messages stop being taken at `DROPPABLE_LIMIT`, while
    /// the rest of the queue still takes every other message; once the
    /// peer reads, there is room again.
    #[test]
    fn a_queue_near_full_refuses_only_droppable_messages() {
        let release = Arc::new(AtomicBool::new(false));
        let (inputs, _received) = std::sync::mpsc::channel();
        let writer = start_writer(
            Held {
                release: Arc::clone(&release),
            },
            Arc::new(|| {}),
            WriterBounds {
                connection: 1,
                attach_by: None,
                bound: Duration::from_secs(60),
                delay: Duration::ZERO,
            },
            inputs,
            Arc::new(AtomicBool::new(true)),
        )
        .expect("a writer thread");
        let mut droppable = 0;
        while writer.has_room_for_droppable() {
            assert!(writer.send(serde_json::json!({ "line": droppable })));
            droppable += 1;
            assert!(droppable <= WRITE_QUEUE, "the limit never came");
        }
        // The writer thread holds one message in its write.
        assert!((DROPPABLE_LIMIT..=DROPPABLE_LIMIT + 1).contains(&droppable));
        for response in 0..WRITE_QUEUE - DROPPABLE_LIMIT - 1 {
            assert!(writer.send(serde_json::json!({ "response": response })));
        }
        release.store(true, Ordering::SeqCst);
        let started = Instant::now();
        while !writer.has_room_for_droppable() {
            assert!(started.elapsed() < Duration::from_secs(30), "never drained");
            std::thread::sleep(Duration::from_millis(1));
        }
        finish(vec![writer.let_go()], Duration::from_secs(30));
    }

    #[test]
    fn a_message_s_whole_write_is_bounded_however_the_peer_reads() {
        let mut trickle = Trickle {
            pause: Duration::from_millis(2),
            timeouts: Vec::new(),
            closed: Arc::new(AtomicBool::new(false)),
        };
        let bound = Duration::from_millis(50);
        // 200 bytes take the trickle 400 ms at least, each write a byte.
        let written = write_by(&mut trickle, &[0; 200], Instant::now() + bound);
        assert!(
            matches!(&written, Err(error) if error.kind() == std::io::ErrorKind::TimedOut),
            "{written:?}"
        );
        assert!(trickle.timeouts.len() < 200, "{}", trickle.timeouts.len());
        assert!(trickle.timeouts.iter().all(|timeout| *timeout <= bound));
        assert!(
            trickle.timeouts.windows(2).all(|pair| pair[1] <= pair[0]),
            "each write waits for what is left: {:?}",
            trickle.timeouts
        );
    }

    #[test]
    fn a_token_is_32_lowercase_hex_digits_and_only_itself_matches() {
        let token = Token {
            bytes: [
                0x00, 0x01, 0xab, 0xcd, 0xef, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0x90,
                0xa0, 0xff,
            ],
        };
        let hex = token.hex();
        assert_eq!(hex, "0001abcdef102030405060708090a0ff");
        assert!(token.is_presented_by(&hex));
        assert!(!token.is_presented_by(&hex.to_uppercase()));
        assert!(!token.is_presented_by(&hex[1..]));
        assert!(!token.is_presented_by(""));
        let mut wrong = hex.into_bytes();
        wrong[31] = b'e';
        assert!(!token.is_presented_by(&String::from_utf8(wrong).expect("hex digits")));
    }
}
