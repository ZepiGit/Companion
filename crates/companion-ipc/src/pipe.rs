//! The user-bound named pipe the overlay session (ticket 22) travels over.
//! Windows only: the pipe name carries the current user's SID and the security
//! descriptor grants that SID alone, the same derivation the native overlay
//! bridge uses. A client whose process id is not the one `accept` was told to
//! expect is disconnected, so a foreign process that guessed the name still
//! gets no session.
//!
//! The SID, SDDL and client-PID helpers are the single copy both pipes use:
//! this one and the native overlay bridge's snapshot pipe.

use std::io;
use std::os::windows::io::AsRawHandle;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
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
use windows::Win32::System::Pipes::GetNamedPipeClientProcessId;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// How often `connect` retries while the server is not up yet, and how long it
/// waits between attempts. Twenty tries cover five seconds, which is what the
/// overlay process gets before it reports the pipe as unreachable.
const CONNECT_ATTEMPTS: u32 = 20;
const CONNECT_INTERVAL: Duration = Duration::from_millis(250);

/// ERROR_PIPE_BUSY: the pipe exists, but its one instance is taken. Worth
/// another attempt; a missing pipe or a refused ACL is not.
const ERROR_PIPE_BUSY: i32 = 231;

/// The listening end. Holds no connection of its own: `accept` creates the
/// single pipe instance, checks each client against the expected process id,
/// and hands the instance to the session once it matches. Dropping it stops
/// the next `accept` from listening.
pub struct PipeServer {
    name: String,
    sid: String,
    /// Only the first instance of a pipe may set `FILE_FLAG_FIRST_PIPE_INSTANCE`.
    /// Setting it again, after our own first instance has come and gone, makes
    /// Windows reject the next one — so the flag is spent on the first accept.
    first_instance: bool,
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

/// `\\.\pipe\LoLCompanion.Overlay.<SID>` for the current user. Fails when the
/// process token has no readable SID.
pub fn pipe_name() -> Result<String, &'static str> {
    let sid = current_user_sid()?;
    Ok(format!(r"\\.\pipe\LoLCompanion.Overlay.{sid}"))
}

/// Binds the listener for the current user. The pipe instance itself is
/// created inside `accept`, not here: creating it here would make a client's
/// `connect` succeed before anyone is waiting for it.
pub fn listen() -> io::Result<PipeServer> {
    let sid = current_user_sid().map_err(io::Error::other)?;
    let name = format!(r"\\.\pipe\LoLCompanion.Overlay.{sid}");
    Ok(PipeServer {
        name,
        sid,
        first_instance: true,
    })
}

impl PipeServer {
    /// Waits until a client connects whose process id is `expected_pid`, and
    /// returns that connection. Any other client is disconnected and the wait
    /// continues, so a guessed pipe name never becomes a session.
    ///
    /// One instance at a time: the pipe is created for this wait and moved
    /// into the returned client, which is why a second `accept` only starts
    /// listening once the previous connection has been dropped.
    pub async fn accept(&mut self, expected_pid: u32) -> io::Result<PipeClient> {
        // The instance is created once for this wait and then reused for every
        // client it turns away: the pipe exists as long as a server or client
        // process holds an open handle to it, so with `max_instances(1)` no
        // second instance of this name can be created while a rejected client
        // still holds the handle it connected with. That failed create would
        // end the wait for the process we do expect. Disconnecting returns this
        // handle to listening, and Windows discards the unread data of the
        // client it dropped, so nothing of a rejected client reaches the next.
        let mut pipe = self.next_instance()?;
        loop {
            if let Err(error) = pipe.connect().await {
                // The instance is spent either way. A client that vanished
                // mid-connect must not end the wait: drop it and listen again
                // on a fresh instance. Only a failure that will not change by
                // waiting (the pipe name rejected, access to create it denied)
                // is the caller's to see.
                drop(pipe);
                if !is_retryable(&error) {
                    return Err(error);
                }
                pipe = self.next_instance()?;
                continue;
            }
            if client_pid(&pipe) == Some(expected_pid) {
                return Ok(PipeClient {
                    inner: PipeEnd::Server(pipe),
                });
            }
            // Wrong process, or the PID could not be read at all. Either way
            // this is not the overlay process we expect. Disconnect before
            // anything else, so the client observes a closed pipe instead of
            // one that vanishes underneath it, and keep this instance for the
            // next client.
            let _ = pipe.disconnect();
        }
    }

    /// Creates the next instance of this user's pipe. `first_instance` is only
    /// spent once: Windows accepts `FILE_FLAG_FIRST_PIPE_INSTANCE` on the very
    /// first instance of a name alone.
    fn next_instance(&mut self) -> io::Result<NamedPipeServer> {
        let first = self.first_instance;
        self.first_instance = false;
        create_server(&self.name, &self.sid, first)
    }
}

/// Opens the current user's pipe, retrying up to [`CONNECT_ATTEMPTS`] times
/// while it does not exist yet or is busy between clients.
pub async fn connect() -> io::Result<PipeClient> {
    let name = pipe_name().map_err(io::Error::other)?;
    let pipe = open_with_retry(&name).await?;
    Ok(PipeClient {
        inner: PipeEnd::Client(pipe),
    })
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
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct LocalAllocation(HLOCAL);
impl Drop for LocalAllocation {
    fn drop(&mut self) {
        let _ = unsafe { LocalFree(Some(self.0)) };
    }
}

/// The current user's SID as a string (`S-1-5-21-…`), read from the process
/// token.
pub fn current_user_sid() -> Result<String, &'static str> {
    let mut handle = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut handle) }
        .map_err(|_| "identity_unavailable")?;
    let token = ProcessToken(handle);
    let mut length = 0;
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut length) };
    if length < std::mem::size_of::<TOKEN_USER>() as u32 || length > 65536 {
        return Err("identity_unavailable");
    }
    let mut buffer = vec![0_usize; (length as usize).div_ceil(std::mem::size_of::<usize>())];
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
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) }
        .map_err(|_| "identity_unavailable")?;
    let _allocation = LocalAllocation(HLOCAL(text.0.cast()));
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
    unsafe {
        options.create_with_security_attributes_raw(
            name,
            (&mut attributes as *mut SECURITY_ATTRIBUTES).cast(),
        )
    }
}

/// Process id of the client connected to `pipe`; `None` when Windows cannot
/// tell or reports 0.
pub fn client_pid(pipe: &NamedPipeServer) -> Option<u32> {
    let mut pid = 0;
    // `AsRawHandle` yields `*mut c_void`; the windows crate wraps it in `HANDLE`.
    unsafe { GetNamedPipeClientProcessId(HANDLE(pipe.as_raw_handle().cast()), &mut pid) }.ok()?;
    (pid > 0).then_some(pid)
}
