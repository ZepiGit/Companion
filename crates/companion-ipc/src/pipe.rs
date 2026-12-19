//! The user-bound named pipe the overlay session travels over.
//! Windows only: the pipe name carries the current user's SID and the security
//! descriptor grants that SID alone, the same derivation the native overlay
//! bridge uses. A client whose process id is not the one `accept` was told to
//! expect is disconnected, so a foreign process that guessed the name still
//! gets no session; the other way round, `connect` keeps a pipe only when the
//! host it was told about is the process serving it.
//!
//! The SID, SDDL and client-PID helpers are the single copy both pipes use:
//! this one and the native overlay bridge's snapshot pipe.

use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows::Win32::System::Pipes::{
    DisconnectNamedPipe, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId, PeekNamedPipe,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// How often `connect` retries while the server is not up yet, and how long it
/// waits between attempts. Twenty tries cover five seconds, which is what the
/// overlay process gets before it reports the pipe as unreachable.
const CONNECT_ATTEMPTS: u32 = 20;
const CONNECT_INTERVAL: Duration = Duration::from_millis(250);

/// ERROR_PIPE_BUSY: the pipe exists, but its one instance is taken. Worth
/// another attempt; a missing pipe or a refused ACL is not.
const ERROR_PIPE_BUSY: i32 = 231;
/// ERROR_ACCESS_DENIED: what `CreateNamedPipe` answers when this name already
/// has an instance and `FILE_FLAG_FIRST_PIPE_INSTANCE` was asked for, i.e. a
/// client we turned away still holds the one instance.
const ERROR_ACCESS_DENIED: i32 = 5;
/// The client-side spellings of "this connection is spent": the client closed
/// it (`ERROR_BROKEN_PIPE`, `ERROR_NO_DATA`, `ERROR_PIPE_NOT_CONNECTED`) or the
/// request itself was cancelled (`ERROR_OPERATION_ABORTED`).
const ERROR_BROKEN_PIPE: i32 = 109;
const ERROR_NO_DATA: i32 = 232;
const ERROR_PIPE_NOT_CONNECTED: i32 = 233;
const ERROR_OPERATION_ABORTED: i32 = 995;

/// How many clients `accept` turns away before it gives up. A process that
/// guessed the pipe name must not keep the overlay from ever connecting, and a
/// bounded stop makes the next failure name itself instead of hanging.
const MAX_REJECTIONS: u32 = 16;

/// How many times a client that vanishes mid-connect may cost a fresh
/// instance before `accept` reports it.
const MAX_CONNECT_FAILURES: u32 = 16;

/// How often creating the instance is retried while the name is still held,
/// and how long it waits between attempts. With one instance the name outlives
/// our handle until the client we turned away closes its end, so a create can
/// answer `ERROR_ACCESS_DENIED` for a moment; two seconds cover that window.
const CREATE_ATTEMPTS: u32 = 20;
const CREATE_INTERVAL: Duration = Duration::from_millis(100);

/// How long a disconnect may take before `accept` abandons the instance.
/// `DisconnectNamedPipe` flushes what the server wrote and waits for the
/// client, so it is not bounded by anything the server controls.
const DISCONNECT_BUDGET: Duration = Duration::from_secs(5);

/// How long the reject path may spend emptying what the transport already read
/// from the client it turned away, and how many reads that may take. The
/// transport reads ahead as soon as a client connects, so a rejected client's
/// bytes can be buffered before the process id is checked.
const DRAIN_BUDGET: Duration = Duration::from_millis(200);
const DRAIN_READS: u32 = 4;

/// The listening end. Holds the single pipe instance while it is listening and
/// hands it to the session once a client's process id matches. The instance
/// lives here rather than in the `accept` future, so a caller that drops the
/// wait — the host cancels it when the overlay process dies — leaves the
/// listening handle behind instead of closing it under a client's feet.
pub struct PipeServer {
    name: String,
    sid: String,
    /// Only the first instance of a pipe may set `FILE_FLAG_FIRST_PIPE_INSTANCE`.
    /// Setting it again, after our own first instance has come and gone, makes
    /// Windows reject the next one — so the flag is spent on the first instance.
    first_instance: bool,
    /// `None` before the first `accept` and after the instance has been handed
    /// to a session; the wait fills it again.
    instance: Option<NamedPipeServer>,
}

/// One connected pipe end, server or client side. Both are the byte transport
/// the session drives, so the session never has to know which end it holds.
#[derive(Debug)]
pub struct PipeClient {
    inner: PipeEnd,
}

#[derive(Debug)]
enum PipeEnd {
    Server(NamedPipeServer),
    Client(NamedPipeClient),
}

/// The prefix every form of this pipe's name starts with, the logged form
/// included; the user SID is the only variable part.
const PIPE_PREFIX: &str = r"\\.\pipe\LoLCompanion.Overlay.";

/// `\\.\pipe\LoLCompanion.Overlay.<SID>` for the current user. Fails when the
/// process token has no readable SID.
pub fn pipe_name() -> Result<String, &'static str> {
    let sid = current_user_sid()?;
    Ok(format!("{PIPE_PREFIX}{sid}"))
}

/// Binds the listener for the current user. The pipe instance itself is
/// created inside `accept`, not here: creating it here would make a client's
/// `connect` succeed before anyone is waiting for it.
pub fn listen() -> io::Result<PipeServer> {
    let sid = current_user_sid().map_err(io::Error::other)?;
    let name = format!("{PIPE_PREFIX}{sid}");
    Ok(PipeServer {
        name,
        sid,
        first_instance: true,
        instance: None,
    })
}

/// The pipe name with the user SID redacted. Diagnostics keep the prefix that
/// identifies the pipe family; the account identifier stays out of the logs.
fn log_name() -> String {
    format!("{PIPE_PREFIX}<sid>")
}

impl PipeServer {
    /// The instance this wait holds. `accept` creates it before waiting and
    /// refills it after every reset, so it is `Some` at every read here.
    fn held_instance(&self) -> &NamedPipeServer {
        match self.instance.as_ref() {
            Some(pipe) => pipe,
            None => unreachable!("the accept wait always holds an instance"),
        }
    }

    /// Takes the held instance out for handover or reset; see
    /// [`held_instance`](Self::held_instance) for why it is always there.
    fn take_instance(&mut self) -> NamedPipeServer {
        match self.instance.take() {
            Some(pipe) => pipe,
            None => unreachable!("the accept wait always holds an instance"),
        }
    }

    /// Waits until a client connects whose process id is `expected_pid`, and
    /// returns that connection. Any other client is disconnected and the wait
    /// continues, so a guessed pipe name never becomes a session.
    ///
    /// Nothing in here blocks the async runtime. `NamedPipeServer::connect`
    /// is async and issues `ConnectNamedPipe` over the overlapped handle tokio
    /// always creates (`ServerOptions::create_with_security_attributes_raw`
    /// sets `FILE_FLAG_OVERLAPPED`, and mio passes an `OVERLAPPED` pointer), so
    /// the wait parks on the IOCP instead of the calling thread;
    /// `GetNamedPipeClientProcessId` is a query and returns at once. The one
    /// genuinely blocking step, `DisconnectNamedPipe`, runs in
    /// [`disconnect`] on a blocking thread.
    ///
    /// The wait never spins: every rejection and every broken connect counts
    /// against a bound, and the errors below name which bound was reached.
    /// Waiting for the expected client itself is unbounded by design — the
    /// caller decides how long the overlay may take to connect, and dropping
    /// this future keeps the listening instance in `self`.
    pub async fn accept(&mut self, expected_pid: u32) -> io::Result<PipeClient> {
        // One instance at a time, created for this wait and then reused for
        // every client it turns away: the name exists as long as a server or
        // client handle is open to it, so with `max_instances(1)` a fresh
        // instance cannot be created while a rejected client still holds its
        // handle. Disconnecting returns this handle to listening; the drain
        // after it empties what the transport already read from that client,
        // so the next connection starts on clean state.
        if self.instance.is_none() {
            self.instance = Some(self.create_instance().await?);
        }
        // One line per wait: a stall that never reaches a rejection or a bound
        // still names itself in the next log, and its absence says the stall
        // happened before the wait began.
        eprintln!(
            "companion-ipc: listening on {} for pid {expected_pid}",
            log_name()
        );
        let mut rejected = 0_u32;
        let mut failed_connects = 0_u32;
        loop {
            // Arm the wait. Its result is deliberately not the decision: mio
            // reports `ERROR_PIPE_CONNECTED` (a client is attached) and
            // `ERROR_NO_DATA` (a client attached and left before the wait was
            // armed) both as a completed connect, and an armed wait can also
            // fail late with an op error that says nothing about the peer. The
            // client process id is the state that counts, so it is read on
            // every path and decides on its own.
            let waited = self.held_instance().connect().await;
            // A client counts only when the instance is connected *and*
            // Windows names a live process for it. `PeekNamedPipe` is the
            // connection test: it succeeds on a connected instance and fails
            // once the client end is gone. Without it, mio's `ERROR_NO_DATA`
            // answer — "a client attached and left" — would look exactly like
            // a connect, and the dead instance would be handed to a session.
            let observed = if peer_attached(self.held_instance()) {
                client_pid(self.held_instance())
            } else {
                None
            };
            if observed == Some(expected_pid) {
                // A matching pid wins over the wait's result: the peer Windows
                // reports is the peer the session will talk to, and it is
                // alive right now. Handing it out on an `Err` is what keeps a
                // late op error from cutting off the client we were waiting
                // for; the pid check is the security gate either way.
                let pipe = self.take_instance();
                return Ok(PipeClient {
                    inner: PipeEnd::Server(pipe),
                });
            }
            if let Err(error) = &waited {
                // Anything that will not change by waiting (the pipe name
                // rejected, access to create the instance denied) is the
                // caller's to see at once.
                if !is_transient_connect(error) {
                    return Err(io::Error::new(
                        error.kind(),
                        format!("connecting a client to {} failed: {error}", log_name()),
                    ));
                }
                failed_connects += 1;
                if failed_connects >= MAX_CONNECT_FAILURES {
                    eprintln!(
                        "companion-ipc: stopping the wait on {} after {failed_connects} connects failed in a row, last error: {error}",
                        log_name()
                    );
                    return Err(io::Error::new(
                        error.kind(),
                        format!(
                            "{} connects failed {failed_connects} times in a row, last error: {error}",
                            log_name()
                        ),
                    ));
                }
            }
            // No client, or one whose process id is not the expected one. The
            // instance is not ours to keep in this state, but it is also not
            // ours to close: a client may have attached to it, and closing the
            // handle here would cut that client off mid-handshake while this
            // wait keeps listening on a fresh instance — a half connection
            // nobody ever sees. Return the same handle to listening instead
            // and wait again; only a failed reset replaces it, and that
            // replacement is logged.
            if let Some(pid) = observed {
                rejected += 1;
                eprintln!(
                    "companion-ipc: rejecting a client on {}: its process id is {pid} (expected pid {expected_pid})",
                    log_name()
                );
                if rejected >= MAX_REJECTIONS {
                    eprintln!(
                        "companion-ipc: stopping the wait on {} after {rejected} rejected clients; the expected pid {expected_pid} never connected",
                        log_name()
                    );
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        format!(
                            "{} turned away {rejected} clients without seeing pid {expected_pid}",
                            log_name()
                        ),
                    ));
                }
            } else {
                // A wait that completed without a live peer: the instance held
                // a connection that is already gone (the `ERROR_NO_DATA` case
                // above) or the op failed. Either way it is spent, and it must
                // not be handed out.
                failed_connects += 1;
                eprintln!(
                    "companion-ipc: resetting the listener on {}: no client is attached after the wait ({waited:?})",
                    log_name()
                );
                if failed_connects >= MAX_CONNECT_FAILURES {
                    eprintln!(
                        "companion-ipc: stopping the wait on {} after {failed_connects} spent instances in a row",
                        log_name()
                    );
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!(
                            "{} spent {failed_connects} instances in a row without a client that stayed",
                            log_name()
                        ),
                    ));
                }
            }
            if let Err(error) = self.reset_instance().await {
                eprintln!(
                    "companion-ipc: replacing the listener on {}: {error}",
                    log_name()
                );
                self.instance = Some(self.create_instance().await?);
            }
        }
    }

    /// Returns this wait's instance to the listening state without closing its
    /// handle, and empties what the transport read ahead for the client that
    /// is being turned away. `DisconnectNamedPipe` answers
    /// `ERROR_PIPE_NOT_CONNECTED` when nothing is attached — that is the state
    /// wanted here, not a failure. A disconnect that fails leaves the instance
    /// in `self`, so the caller decides whether to replace it.
    ///
    /// The instance stays in `self` across both awaits: the blocking
    /// disconnect works on a duplicate of its handle and the drain borrows it.
    /// `accept` may be dropped at either await (the host cancels it when the
    /// overlay process ends), and the listening instance must survive that,
    /// as `accept` promises.
    async fn reset_instance(&mut self) -> io::Result<()> {
        let disconnected = match disconnect(self.held_instance()).await {
            Ok(result) => result,
            Err(error) => {
                // The disconnect is still blocked on its duplicate handle, so
                // the instance stays attached to the rejected client until it
                // returns. Close our handle too: the caller creates the
                // replacement, and with one instance that can only succeed
                // once every handle to this one is closed.
                drop(self.take_instance());
                return Err(error);
            }
        };
        match disconnected {
            Ok(()) => {}
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_NOT_CONNECTED) => {}
            Err(error) => {
                return Err(io::Error::new(
                    error.kind(),
                    format!("disconnecting a client on {} failed: {error}", log_name()),
                ));
            }
        }
        if let Some(pipe) = self.instance.as_mut() {
            drain(pipe).await;
        }
        Ok(())
    }

    /// Creates the single instance of this user's pipe, retrying while the
    /// name is still held by a client that was turned away. Any other failure
    /// is the caller's at once.
    async fn create_instance(&mut self) -> io::Result<NamedPipeServer> {
        let first = self.first_instance;
        let mut last = io::Error::new(io::ErrorKind::WouldBlock, "no attempt was made");
        for attempt in 1..=CREATE_ATTEMPTS {
            match create_server(&self.name, &self.sid, first) {
                Ok(pipe) => {
                    // `FILE_FLAG_FIRST_PIPE_INSTANCE` is accepted once per name.
                    self.first_instance = false;
                    return Ok(pipe);
                }
                Err(error) if is_name_taken(&error) => {
                    last = error;
                    if attempt < CREATE_ATTEMPTS {
                        tokio::time::sleep(CREATE_INTERVAL).await;
                    }
                }
                Err(error) => {
                    return Err(io::Error::new(
                        error.kind(),
                        format!("creating {} failed: {error}", log_name()),
                    ));
                }
            }
        }
        eprintln!(
            "companion-ipc: creating {} failed {CREATE_ATTEMPTS} times, the name is still held: {last}",
            log_name()
        );
        Err(io::Error::new(
            last.kind(),
            format!(
                "creating {} failed after {CREATE_ATTEMPTS} attempts, the name is still held: {last}",
                log_name()
            ),
        ))
    }
}

/// Disconnects `pipe` from the client just turned away and returns the call's
/// own result. `DisconnectNamedPipe` is a synchronous Win32 call that waits
/// for the client to take what the server wrote, so it runs on a blocking
/// thread: on the runtime thread it would stall every task and timer of the
/// process, this wait's own deadline included. The blocking thread gets a
/// duplicate of the handle, not the instance, so the instance never leaves
/// its owner: if the caller is cancelled, only the duplicate is closed, once
/// the call returns. Only the wait itself is an error here (the handle could
/// not be duplicated, the blocking task died or ran past its budget).
async fn disconnect(pipe: &NamedPipeServer) -> io::Result<io::Result<()>> {
    let handle = pipe.as_handle().try_clone_to_owned()?;
    let task = tokio::task::spawn_blocking(move || {
        // SAFETY: `handle` is an owned duplicate of the server end of the
        // pipe instance, open until this closure returns and drops it;
        // DisconnectNamedPipe acts on the instance through any server handle.
        unsafe { DisconnectNamedPipe(HANDLE(handle.as_raw_handle())) }.map_err(win32_io_error)
    });
    let waited = tokio::time::timeout(DISCONNECT_BUDGET, task)
        .await
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "disconnecting a client that is not the expected process did not return within {DISCONNECT_BUDGET:?}; the instance is abandoned"
                ),
            )
        })?;
    waited.map_err(|error| {
        io::Error::other(format!(
            "the task that disconnects a rejected client failed: {error}"
        ))
    })
}

/// The Win32 code an HRESULT carries, if it is one made by
/// `HRESULT_FROM_WIN32`: severity bit set, `FACILITY_WIN32` (7), the code in
/// the low 16 bits.
fn win32_error_code(hresult: i32) -> Option<i32> {
    let bits = hresult as u32;
    (bits & 0xFFFF_0000 == 0x8007_0000).then_some((bits & 0xFFFF) as i32)
}

/// The `io::Error` for a failed Win32 call, with the Win32 code as its raw OS
/// error. `windows::core::Error` carries an HRESULT, and its own conversion
/// keeps that HRESULT as the raw code, so a `raw_os_error()` comparison with a
/// Win32 constant such as `ERROR_PIPE_NOT_CONNECTED` would never match.
fn win32_io_error(error: windows::core::Error) -> io::Error {
    match win32_error_code(error.code().0) {
        Some(code) => io::Error::from_raw_os_error(code),
        None => io::Error::other(error),
    }
}

/// Empties what the transport buffered for the client just turned away, so the
/// next connection is not served its bytes. The read itself is async; the
/// budget and the read count bound it, because a disconnected instance never
/// becomes readable again and would otherwise park this drain forever. Every
/// path ends with the transport's read state consumed: a buffer is drained
/// until it is empty, a stale error is delivered once, and a disconnect's
/// broken-pipe completion is the same one read.
async fn drain(pipe: &mut NamedPipeServer) {
    let mut scratch = [0_u8; 4096];
    for _ in 0..DRAIN_READS {
        match tokio::time::timeout(DRAIN_BUDGET, pipe.read(&mut scratch)).await {
            // Bytes of the client that was just turned away; discarded here.
            Ok(Ok(read)) if read > 0 => continue,
            // EOF, the disconnect's broken pipe, or nothing left to deliver.
            Ok(_) | Err(_) => return,
        }
    }
}

/// Opens the current user's pipe, retrying up to [`CONNECT_ATTEMPTS`] times
/// while it does not exist yet or is busy between clients, and keeps it only
/// when the process serving it is `host_pid`, the host that started this one.
///
/// The name is derived from a SID, which is no secret, and pipe names are
/// machine-wide: another account's process can create it first, under an
/// ACL of its own, while the host is not listening (before it starts, or
/// between two overlay runs). A client that took whoever answers would hand
/// that process its storage writes and take window placements and events
/// from it. Nothing is written before this check, so a refused server learns
/// nothing but the connect.
pub async fn connect(host_pid: u32) -> io::Result<PipeClient> {
    let name = pipe_name().map_err(io::Error::other)?;
    let pipe = open_with_retry(&name).await?;
    match server_pid(&pipe) {
        Some(pid) if pid == host_pid => Ok(PipeClient {
            inner: PipeEnd::Client(pipe),
        }),
        served_by => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{} is served by {}, not by the host (pid {host_pid}); the connection is refused",
                log_name(),
                served_by.map_or_else(
                    || "a process Windows does not name".to_owned(),
                    |pid| format!("pid {pid}")
                )
            ),
        )),
    }
}

/// Retries `ClientOptions::open` while the server is not listening yet. A
/// missing pipe and a busy pipe are both transient here; any other error is
/// the caller's to see.
async fn open_with_retry(name: &str) -> io::Result<NamedPipeClient> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "pipe not found");
    for attempt in 0..CONNECT_ATTEMPTS {
        match ClientOptions::new().open(name) {
            Ok(pipe) => return Ok(pipe),
            Err(error) if is_retryable(&error) => {
                last = error;
                if attempt + 1 == CONNECT_ATTEMPTS {
                    break;
                }
                tokio::time::sleep(CONNECT_INTERVAL).await;
            }
            Err(error) => return Err(error),
        }
    }
    Err(last)
}

/// A pipe that is not there yet, and a pipe whose one instance is taken, are
/// both worth another attempt. Anything else (access denied, a bad name) will
/// not change by waiting.
fn is_retryable(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(ERROR_PIPE_BUSY)
}

/// The two answers that mean the name still has our one instance: a client we
/// turned away has not closed its handle yet, so `CreateNamedPipe` with
/// `FILE_FLAG_FIRST_PIPE_INSTANCE` is refused, or the instance is busy.
fn is_name_taken(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(ERROR_ACCESS_DENIED | ERROR_PIPE_BUSY)
    )
}

/// A client that connects and then closes before the server sees it leaves one
/// of these. They spend the instance but must not end the wait for the process
/// we do expect.
fn is_transient_connect(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(
            ERROR_BROKEN_PIPE | ERROR_NO_DATA | ERROR_PIPE_NOT_CONNECTED | ERROR_OPERATION_ABORTED
        )
    )
}

impl AsyncRead for PipeClient {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        match &mut self.get_mut().inner {
            PipeEnd::Server(pipe) => std::pin::Pin::new(pipe).poll_read(cx, buf),
            PipeEnd::Client(pipe) => std::pin::Pin::new(pipe).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for PipeClient {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<io::Result<usize>> {
        match &mut self.get_mut().inner {
            PipeEnd::Server(pipe) => std::pin::Pin::new(pipe).poll_write(cx, buf),
            PipeEnd::Client(pipe) => std::pin::Pin::new(pipe).poll_write(cx, buf),
        }
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        match &mut self.get_mut().inner {
            PipeEnd::Server(pipe) => std::pin::Pin::new(pipe).poll_flush(cx),
            PipeEnd::Client(pipe) => std::pin::Pin::new(pipe).poll_flush(cx),
        }
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        match &mut self.get_mut().inner {
            PipeEnd::Server(pipe) => std::pin::Pin::new(pipe).poll_shutdown(cx),
            PipeEnd::Client(pipe) => std::pin::Pin::new(pipe).poll_shutdown(cx),
        }
    }
}

struct ProcessToken(HANDLE);
impl Drop for ProcessToken {
    fn drop(&mut self) {
        // SAFETY: `self.0` is the token handle `OpenProcessToken` returned in
        // `current_user_sid`; this guard is its only owner and closes it once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct LocalAllocation(HLOCAL);
impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // SAFETY: `self.0` is memory a Win32 call allocated with `LocalAlloc`
        // on our behalf (the SID string, the security descriptor); this guard
        // is its only owner, frees it once, and nothing reads it afterwards.
        let _ = unsafe { LocalFree(Some(self.0)) };
    }
}

/// The current user's SID as a string (`S-1-5-21-…`), read from the process
/// token.
pub fn current_user_sid() -> Result<String, &'static str> {
    let mut handle = HANDLE::default();
    // SAFETY: `GetCurrentProcess` returns the pseudo handle, valid for the
    // whole process lifetime; `handle` is a live local the call writes once.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut handle) }
        .map_err(|_| "identity_unavailable")?;
    let token = ProcessToken(handle);
    let mut length = 0;
    // SAFETY: `token.0` is an open token with TOKEN_QUERY; no buffer is passed
    // (size 0), so the call only writes the required size into `length`.
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut length) };
    if length < std::mem::size_of::<TOKEN_USER>() as u32 || length > 65536 {
        return Err("identity_unavailable");
    }
    // `usize` elements, not bytes: TOKEN_USER holds a pointer, so its buffer
    // must be pointer-aligned for the reinterpretation below.
    let mut buffer = vec![0_usize; (length as usize).div_ceil(std::mem::size_of::<usize>())];
    // SAFETY: `buffer` owns at least `length` bytes (`length` rounded up to
    // whole `usize`s) and the call is told exactly `length`, so it writes
    // inside the allocation.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            length,
            &mut length,
        )
    }
    .map_err(|_| "identity_unavailable")?;
    // SAFETY: the second query succeeded, so `buffer` holds a TOKEN_USER
    // written by Windows at its start. The buffer is `usize`-aligned, which
    // is TOKEN_USER's (pointer) alignment, and `length >= size_of::<TOKEN_USER>()`
    // was checked above, so the read stays inside it. The reference borrows
    // `buffer`, which outlives every use of `user` below.
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    // SAFETY: `user.User.Sid` points into `buffer` (Windows places the SID
    // after the struct in the same buffer), which is alive for this call;
    // `text` is a live local the call writes once.
    unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) }
        .map_err(|_| "identity_unavailable")?;
    let _allocation = LocalAllocation(HLOCAL(text.0.cast()));
    // SAFETY: on success `text` is a NUL-terminated wide string that
    // `ConvertSidToStringSidW` allocated; `_allocation` frees it only when
    // this function returns, after the copy into a `String`.
    unsafe { text.to_string() }.map_err(|_| "identity_unavailable")
}

/// The descriptor that grants `sid` alone read and write access. Anything but
/// a plain SID is refused, so no ACE can be smuggled in.
pub fn security_sddl(sid: &str) -> Result<String, &'static str> {
    if !sid.starts_with("S-1-")
        || sid.len() > 184
        || !sid[4..].bytes().all(|b| b.is_ascii_digit() || b == b'-')
    {
        return Err("identity_unavailable");
    }
    Ok(format!("D:P(A;;GRGW;;;{sid})"))
}

/// Duplex, one instance, remote clients refused, and only the current user's
/// SID may read or write. `first` sets `FILE_FLAG_FIRST_PIPE_INSTANCE`, which
/// Windows only accepts on the very first instance of the name.
fn create_server(name: &str, sid: &str, first: bool) -> io::Result<NamedPipeServer> {
    // The builder methods return `&mut Self`, so the chain needs a binding.
    // Duplex: the session sends both ways. One instance, remote clients
    // refused, and the SDDL is the only ACL.
    let mut options = ServerOptions::new();
    options
        .access_inbound(true)
        .access_outbound(true)
        .reject_remote_clients(true)
        .first_pipe_instance(first)
        .max_instances(1);
    create_with_user_acl(&options, name, sid)
}

/// Creates one instance of the pipe `name` with `options`, under the security
/// descriptor of [`security_sddl`] for `sid`.
pub fn create_with_user_acl(
    options: &ServerOptions,
    name: &str,
    sid: &str,
) -> io::Result<NamedPipeServer> {
    let sddl = security_sddl(sid).map_err(io::Error::other)?;
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the SDDL string is a temporary `HSTRING` alive for the whole
    // call; `descriptor` is a live local the call writes once; the size
    // output is not requested.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &HSTRING::from(sddl),
            1,
            &mut descriptor,
            None,
        )
    }
    .map_err(io::Error::other)?;
    let _allocation = LocalAllocation(HLOCAL(descriptor.0));
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    // SAFETY: `attributes` is a fully initialised SECURITY_ATTRIBUTES with
    // the right `nLength`; it and the descriptor it points to (owned by
    // `_allocation`) stay alive until this call returns, and CreateNamedPipe
    // copies the descriptor into the new object rather than keeping it.
    unsafe {
        options.create_with_security_attributes_raw(
            name,
            (&mut attributes as *mut SECURITY_ATTRIBUTES).cast(),
        )
    }
}

/// Whether `pipe` is connected to a client that is still there. The query has
/// no side effects and leaves buffered bytes in place, so the session that
/// receives the instance still sees every byte the client sent.
fn peer_attached(pipe: &NamedPipeServer) -> bool {
    let mut available = 0_u32;
    // SAFETY: the handle belongs to `pipe`, which the borrow keeps open for
    // the call; no data buffer is passed, and `available` is a live local.
    unsafe {
        PeekNamedPipe(
            HANDLE(pipe.as_raw_handle().cast()),
            None,
            0,
            None,
            Some(&mut available),
            None,
        )
    }
    .is_ok()
}

/// Process id of the client connected to `pipe`; `None` when Windows cannot
/// tell or reports 0.
pub fn client_pid(pipe: &NamedPipeServer) -> Option<u32> {
    pipe_pid(pipe.as_raw_handle(), false)
}

/// Process id of the server `pipe` is connected to; `None` when Windows
/// cannot tell or reports 0.
fn server_pid(pipe: &NamedPipeClient) -> Option<u32> {
    pipe_pid(pipe.as_raw_handle(), true)
}

/// The one PID query behind both ends; only the Win32 call differs.
/// `AsRawHandle` yields `*mut c_void`; the windows crate wraps it in `HANDLE`.
fn pipe_pid(handle: std::os::windows::io::RawHandle, server: bool) -> Option<u32> {
    let mut pid = 0;
    // SAFETY: `handle` is the raw handle of a pipe end the caller borrows for
    // this call, so it is open; `pid` is a live local the call writes once.
    let result = unsafe {
        if server {
            GetNamedPipeServerProcessId(HANDLE(handle.cast()), &mut pid)
        } else {
            GetNamedPipeClientProcessId(HANDLE(handle.cast()), &mut pid)
        }
    };
    result.ok()?;
    (pid > 0).then_some(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reset path compares the disconnect's error with the Win32 code
    /// `ERROR_PIPE_NOT_CONNECTED`, so the HRESULT the windows crate reports
    /// must come back as that bare code.
    #[test]
    fn a_win32_hresult_yields_its_win32_code() {
        let not_connected = windows::core::HRESULT::from_win32(ERROR_PIPE_NOT_CONNECTED as u32);
        assert_eq!(
            win32_error_code(not_connected.0),
            Some(ERROR_PIPE_NOT_CONNECTED)
        );
        let error = win32_io_error(windows::core::Error::from_hresult(not_connected));
        assert_eq!(error.raw_os_error(), Some(ERROR_PIPE_NOT_CONNECTED));
        // A non-Win32 HRESULT (E_FAIL) has no Win32 code to report.
        assert_eq!(win32_error_code(0x8000_4005_u32 as i32), None);
    }
}
