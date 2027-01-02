//! Bounded execution of one prepared command.
//!
//! Child exit, stream collection, and stream-cap failures all share one
//! start-referenced deadline. Reader threads report through a channel while
//! the parent polls, so a cap breach is observed immediately instead of
//! waiting for the child to exit; a failure kills the child's process group
//! before the failure is returned.

use std::{
    io::Read,
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

use super::{CommandFailure, CommandOutcome, POLL_INTERVAL, read_capped, terminate};

/// A stream reader reports its capped bytes, tagged by slot, to the parent.
type StreamResult = (usize, Result<Vec<u8>, CommandFailure>);

/// The shared deadline and stream cap for one command run.
#[derive(Clone, Copy)]
struct Bounds {
    /// When the overall run started.
    started: Instant,
    /// How long the whole run, including stream draining, may take.
    deadline: Duration,
}

/// The identity of one stream reader, grouped so the spawn stays short.
#[derive(Clone, Copy)]
struct StreamSpec {
    /// The stream's name, as it appears in a cap diagnostic.
    stream: &'static str,
    /// Which slot the reader fills in [`Streams`].
    slot: usize,
    /// The cap applied to the stream.
    cap: usize,
}

/// Collected stream results, filled as readers report.
#[derive(Default)]
struct Streams {
    /// Standard output, once its reader reported.
    stdout: Option<Vec<u8>>,
    /// Standard error, once its reader reported.
    stderr: Option<Vec<u8>>,
}

impl Streams {
    /// Return whether both streams have reported.
    const fn is_complete(&self) -> bool { self.stdout.is_some() && self.stderr.is_some() }

    /// Store one finished stream in its slot.
    fn store(&mut self, slot: usize, bytes: Vec<u8>) {
        if slot == 0 {
            self.stdout = Some(bytes);
        } else {
            self.stderr = Some(bytes);
        }
    }

    /// Consume the collected streams.
    fn into_pair(self) -> (Vec<u8>, Vec<u8>) {
        (
            self.stdout.unwrap_or_default(),
            self.stderr.unwrap_or_default(),
        )
    }
}

/// The receiver and accumulated streams for one command run.
struct Collector<'a> {
    /// Results reported by the reader threads.
    receiver: &'a Receiver<StreamResult>,
    /// The bytes collected so far.
    streams: Streams,
}

impl Collector<'_> {
    /// Drain already-delivered reader results, returning a stream failure if any.
    fn drain_delivered(&mut self) -> Result<(), CommandFailure> {
        loop {
            match self.receiver.try_recv() {
                Ok((slot, Ok(bytes))) => self.streams.store(slot, bytes),
                Ok((_, Err(failure))) => return Err(failure),
                Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected) => return Ok(()),
            }
        }
    }
}

/// Run a prepared command, bounding its runtime, streams, and process tree.
///
/// The deadline is measured from before the child is spawned and also covers
/// draining its streams after the direct child exits.
pub(crate) fn run_command(
    command: Command,
    deadline: Duration,
    stream_cap: usize,
) -> Result<CommandOutcome, CommandFailure> {
    run_command_from(command, Instant::now(), deadline, stream_cap)
}

/// Run `command`, measuring `deadline` from `started`.
pub(super) fn run_command_from(
    mut command: Command,
    started: Instant,
    deadline: Duration,
    stream_cap: usize,
) -> Result<CommandOutcome, CommandFailure> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    terminate::configure_process_group(&mut command);
    let mut child = command.spawn().map_err(|error| CommandFailure::Spawn {
        message: error.to_string(),
    })?;
    let bounds = Bounds { started, deadline };
    let (sender, receiver) = mpsc::channel();
    spawn_reader(
        StreamSpec {
            stream: "stdout",
            slot: 0,
            cap: stream_cap,
        },
        child.stdout.take(),
        sender.clone(),
    );
    spawn_reader(
        StreamSpec {
            stream: "stderr",
            slot: 1,
            cap: stream_cap,
        },
        child.stderr.take(),
        sender,
    );
    let mut collector = Collector {
        receiver: &receiver,
        streams: Streams::default(),
    };
    let exit_status = wait_with_streams(&mut child, &mut collector, bounds)?;
    collect_streams(&mut collector, bounds, child.id())?;
    let (stdout, stderr) = collector.streams.into_pair();
    Ok(CommandOutcome {
        stdout,
        stderr,
        exit_status,
    })
}

/// Spawn one reader thread, when the pipe exists.
fn spawn_reader<R: Read + Send + 'static>(
    spec: StreamSpec,
    reader: Option<R>,
    sender: Sender<StreamResult>,
) {
    let Some(pipe) = reader else {
        return;
    };
    drop(thread::spawn(move || {
        let result = read_capped(spec.stream, pipe, spec.cap);
        drop(sender.send((spec.slot, result)));
    }));
}

/// Wait for the direct child while watching for deadline and stream failures.
fn wait_with_streams(
    child: &mut Child,
    collector: &mut Collector<'_>,
    bounds: Bounds,
) -> Result<ExitStatus, CommandFailure> {
    loop {
        match poll_child(child, collector, bounds) {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(failure) => {
                let cleanup = terminate::terminate(child);
                return Err(with_cleanup(failure, cleanup));
            }
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Perform one poll: check delivered streams, then the child, then the deadline.
fn poll_child(
    child: &mut Child,
    collector: &mut Collector<'_>,
    bounds: Bounds,
) -> Result<Option<ExitStatus>, CommandFailure> {
    collector.drain_delivered()?;
    match child.try_wait() {
        Ok(Some(status)) => Ok(Some(status)),
        Ok(None) if bounds.started.elapsed() >= bounds.deadline => {
            Err(deadline_failure(bounds.deadline))
        }
        Ok(None) => Ok(None),
        Err(error) => Err(CommandFailure::Spawn {
            message: error.to_string(),
        }),
    }
}

/// Collect both stream results under the shared deadline.
fn collect_streams(
    collector: &mut Collector<'_>,
    bounds: Bounds,
    pid: u32,
) -> Result<(), CommandFailure> {
    loop {
        if let Err(failure) = collector.drain_delivered() {
            return Err(fail_after_group_kill(failure, pid));
        }
        if collector.streams.is_complete() {
            return Ok(());
        }
        let remaining = bounds.deadline.saturating_sub(bounds.started.elapsed());
        if remaining.is_zero() {
            return Err(fail_after_group_kill(
                deadline_failure(bounds.deadline),
                pid,
            ));
        }
        match collector.receiver.recv_timeout(remaining) {
            Ok((slot, Ok(bytes))) => collector.streams.store(slot, bytes),
            Ok((_, Err(failure))) => return Err(fail_after_group_kill(failure, pid)),
            Err(RecvTimeoutError::Timeout) => {
                return Err(fail_after_group_kill(
                    deadline_failure(bounds.deadline),
                    pid,
                ));
            }
            Err(RecvTimeoutError::Disconnected) => {
                let failure = CommandFailure::Reader {
                    message: String::from("a stream reader ended without reporting"),
                };
                return Err(fail_after_group_kill(failure, pid));
            }
        }
    }
}

/// Kill the process group after a failure and wrap any cleanup diagnostic.
fn fail_after_group_kill(failure: CommandFailure, pid: u32) -> CommandFailure {
    with_cleanup(failure, terminate::kill_group(pid))
}

/// Attach process-group cleanup failure detail to the original failure.
fn with_cleanup(failure: CommandFailure, cleanup: Option<String>) -> CommandFailure {
    match cleanup {
        None => failure,
        Some(detail) => {
            let cause = failure.cause();
            CommandFailure::Cleanup {
                message: format!("{cause}; {detail}"),
            }
        }
    }
}

/// Construct the shared deadline failure.
fn deadline_failure(deadline: Duration) -> CommandFailure {
    CommandFailure::Deadline {
        seconds: deadline.as_secs().max(1),
    }
}

/// Join a helper thread without letting it outlive the shared deadline.
///
/// Returns `Ok(None)` when the deadline expired first; the thread is detached.
pub(super) fn join_thread<T: Send + 'static>(
    handle: thread::JoinHandle<T>,
    started: Instant,
    deadline: Duration,
) -> Result<Option<T>, String> {
    while !handle.is_finished() {
        if started.elapsed() >= deadline {
            return Ok(None);
        }
        thread::sleep(POLL_INTERVAL);
    }
    handle
        .join()
        .map(Some)
        .map_err(|_| String::from("the helper thread panicked"))
}
