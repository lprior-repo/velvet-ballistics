#![forbid(unsafe_code)]
use super::{IpcServer, IpcServerError, WorkflowResolver};
use mio::unix::SourceFd;
use mio::{Events, Interest, Poll, Token};
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::time::Duration;
use vb_runtime::runtime::Runtime;

pub(crate) const SERVER_TOKEN: Token = Token(0);
pub(crate) const MAX_CLIENTS: usize = 256;

fn remove_socket_file(socket_path: &Path) {
    let Ok(metadata) = std::fs::symlink_metadata(socket_path) else {
        return;
    };
    if !metadata.file_type().is_socket() {
        return;
    }
    remove_socket_file_checked(socket_path);
}

fn remove_owned_socket_file(socket_path: &Path, owned: (u64, u64)) {
    let Ok(metadata) = std::fs::symlink_metadata(socket_path) else {
        return;
    };
    if metadata.file_type().is_socket() && (metadata.dev(), metadata.ino()) == owned {
        remove_socket_file_checked(socket_path);
    }
}

fn remove_socket_file_checked(socket_path: &Path) {
    if let Err(error) = std::fs::remove_file(socket_path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        drop(error);
    }
}

fn validate_socket_parent(socket_path: &Path) -> Result<(), IpcServerError> {
    if socket_path.file_name().is_none() {
        return Err(IpcServerError::BindFailed {
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "socket path must include a file name",
            ),
        });
    }
    let Some(parent) = socket_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
    else {
        return Ok(());
    };
    let metadata =
        std::fs::metadata(parent).map_err(|source| IpcServerError::BindFailed { source })?;
    if !metadata.is_dir() {
        return Err(IpcServerError::BindFailed {
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "socket parent path is not a directory",
            ),
        });
    }
    let mode = metadata.permissions().mode();
    let world_writable = (mode & 0o002) != 0;
    let sticky = (mode & 0o1000) != 0;
    if world_writable && !sticky {
        return Err(IpcServerError::BindFailed {
            source: std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "socket parent directory is world-writable without sticky bit",
            ),
        });
    }
    Ok(())
}

fn tighten_socket_permissions(socket_path: &Path) -> Result<(), std::io::Error> {
    let before = std::fs::symlink_metadata(socket_path)?;
    if !before.file_type().is_socket() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "bound path is not a Unix domain socket",
        ));
    }
    std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))?;
    let after = std::fs::symlink_metadata(socket_path)?;
    if !after.file_type().is_socket() || (after.permissions().mode() & 0o777) != 0o600 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "failed to verify 0600 permissions on Unix domain socket",
        ));
    }
    Ok(())
}

fn try_remove_stale_socket(socket_path: &Path) -> bool {
    let Ok(metadata) = std::fs::symlink_metadata(socket_path) else {
        return false;
    };
    if !metadata.file_type().is_socket() {
        return false;
    }
    if matches!(
        std::os::unix::net::UnixStream::connect(socket_path),
        Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused
    ) {
        remove_socket_file(socket_path);
        return true;
    }
    false
}

fn bind_listener(socket_path: &Path) -> Result<(UnixListener, Poll), IpcServerError> {
    validate_socket_parent(socket_path)?;
    let listener = match UnixListener::bind(socket_path) {
        Ok(listener) => listener,
        Err(source)
            if source.kind() == std::io::ErrorKind::AddrInUse
                && try_remove_stale_socket(socket_path) =>
        {
            UnixListener::bind(socket_path).map_err(|retry_source| IpcServerError::BindFailed {
                source: retry_source,
            })?
        }
        Err(source) => return Err(IpcServerError::BindFailed { source }),
    };
    if let Err(source) =
        tighten_socket_permissions(socket_path).and_then(|()| listener.set_nonblocking(true))
    {
        drop(listener);
        remove_socket_file(socket_path);
        return Err(IpcServerError::BindFailed { source });
    }
    let poll = match Poll::new() {
        Ok(poll) => poll,
        Err(source) => {
            drop(listener);
            remove_socket_file(socket_path);
            return Err(IpcServerError::PollFailed { source });
        }
    };
    if let Err(source) = poll.registry().register(
        &mut SourceFd(&listener.as_raw_fd()),
        SERVER_TOKEN,
        Interest::READABLE,
    ) {
        drop(listener);
        remove_socket_file(socket_path);
        return Err(IpcServerError::PollFailed { source });
    }
    Ok((listener, poll))
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        remove_owned_socket_file(&self.socket_path, self.socket_identity);
    }
}

impl IpcServer {
    pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

    pub fn bind(socket_path: &Path) -> Result<Self, IpcServerError> {
        let (listener, poll) = bind_listener(socket_path)?;
        let bound = std::fs::symlink_metadata(socket_path)
            .map_err(|source| IpcServerError::BindFailed { source })?;
        let events = Events::with_capacity(MAX_CLIENTS);

        Ok(Self {
            socket_path: socket_path.to_path_buf(),
            socket_identity: (bound.dev(), bound.ino()),
            poll,
            listener,
            events,
            clients: HashMap::new(),
            next_token: 1,
            accept_ready: false,
            accept_deferred: false,
            shutdown_requested: false,
            idle_timeout: Self::DEFAULT_IDLE_TIMEOUT,
            rejected_clients: 0,
            displaced_clients: 0,
            last_client_error: None,
            #[cfg(test)]
            test_poll_result: None,
        })
    }

    pub fn with_idle_timeout(mut self, idle_timeout: Duration) -> Self {
        self.idle_timeout = idle_timeout;
        self
    }

    pub fn set_idle_timeout(&mut self, idle_timeout: Duration) {
        self.idle_timeout = idle_timeout;
    }

    #[must_use]
    pub const fn idle_timeout(&self) -> Duration {
        self.idle_timeout
    }

    pub fn poll_once(
        &mut self,
        runtime: &mut Runtime,
        timeout: Option<Duration>,
    ) -> Result<bool, IpcServerError> {
        self.poll_once_with_resolver(runtime, timeout, None)
    }

    /// Whether a client was told that the shutdown finished every accepted command.
    #[must_use]
    pub const fn shutdown_acknowledged(&self) -> bool {
        self.shutdown_requested
    }

    pub fn poll_once_with_resolver(
        &mut self,
        runtime: &mut Runtime,
        timeout: Option<Duration>,
        resolver: Option<&mut dyn WorkflowResolver>,
    ) -> Result<bool, IpcServerError> {
        self.poll_turn(runtime, timeout, resolver)?;
        #[cfg(test)]
        if let Some(result) = self.test_poll_result.take() {
            return result;
        }
        Ok(!self.shutdown_requested || self.has_pending_responses())
    }
}
