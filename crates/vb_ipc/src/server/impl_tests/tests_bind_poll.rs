#[test]
fn bind_creates_server_at_new_socket_path() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("bind_new");
    let _cleanup = CleanupPath(&path);
    let result = IpcServer::bind(&path);

    let Ok(_server) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "bind to fresh path should succeed",
        ));
    };
    proptest::prop_assert!(path.exists(), "socket file should exist after bind");
    Ok(())
}

#[test]
fn bind_preserves_existing_regular_file() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("bind_preserves_file");
    let _cleanup = CleanupPath(&path);
    std::fs::write(&path, b"owned contents")?;
    proptest::prop_assert!(
        matches!(
            IpcServer::bind(&path),
            Err(IpcServerError::BindFailed { .. })
        ),
        "expected BindFailed"
    );
    proptest::prop_assert_eq!(std::fs::read(&path)?, b"owned contents");
    Ok(())
}

#[test]
fn bind_to_nested_directory_fails() -> proptest::test_runner::TestCaseResult {
    let path = std::env::temp_dir()
        .join("vb_ipc_nonexistent_dir_test")
        .join("sock");
    let result = IpcServer::bind(&path);

    let Err(_) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "bind to nonexistent directory should fail",
        ));
    };
    Ok(())
}

#[test]
fn poll_once_returns_ok_when_no_events() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("poll_no_events");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let result = server.poll_once(&mut runtime, Some(Duration::ZERO));

    let Ok(continuing) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "poll_once with zero timeout should succeed",
        ));
    };
    proptest::prop_assert!(continuing, "server should indicate continue (not shutdown)");
    Ok(())
}

#[test]
fn poll_once_accepts_client_connection() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("poll_accept");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let _client = make_client(&path)?;

    let result = server.poll_once(&mut runtime, Some(Duration::from_millis(100)));

    proptest::prop_assert!(
        result.is_ok(),
        "poll_once should succeed after client connects"
    );
    Ok(())
}

#[test]
fn poll_once_with_resolver_returns_ok_without_resolver() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("poll_resolver_none");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let result = server.poll_once_with_resolver(&mut runtime, Some(Duration::ZERO), None);

    proptest::prop_assert!(
        result.is_ok(),
        "poll_once_with_resolver with None resolver should succeed"
    );
    Ok(())
}

#[test]
fn bind_sets_owner_only_socket_permissions() -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    let path = temp_socket_path("bind_perms");
    let _cleanup = CleanupPath(&path);
    let server = IpcServer::bind(&path);
    check_condition!(server.is_ok(), "bind to fresh path should succeed");
    let Ok(_server) = server else {
        return Err("the test could not be set up".to_owned());
    };
    let metadata = std::fs::symlink_metadata(&path);
    check_condition!(metadata.is_ok(), "socket metadata should be readable");
    let Ok(metadata) = metadata else {
        return Err("the test could not be set up".to_owned());
    };
    check_assert_eq!(
        metadata.permissions().mode() & 0o777,
        0o600,
        "bound socket must have owner-only 0600 permissions"
    );
    Ok(())
}

#[test]
fn bind_rejects_world_writable_parent_without_sticky_bit() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_socket_path("ww_parent_dir");
    let _cleanup_dir = CleanupDir(&dir);
    assert!(
        std::fs::create_dir(&dir).is_ok(),
        "creating test parent directory should succeed"
    );
    assert!(
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).is_ok(),
        "setting 0777 mode on test parent directory should succeed"
    );
    let sock_path = dir.join("ipc.sock");
    let result = IpcServer::bind(&sock_path);
    assert!(
        matches!(
            result,
            Err(IpcServerError::BindFailed { ref source })
                if source.kind() == std::io::ErrorKind::PermissionDenied
        ),
        "bind must reject a world-writable parent directory without the sticky bit"
    );
}

#[test]
fn bind_rejects_symlink_at_socket_path() {
    let target = temp_socket_path("sym_target");
    let link = temp_socket_path("sym_link");
    let _cleanup_target = CleanupPath(&target);
    let _cleanup_link = CleanupPath(&link);
    assert!(std::fs::write(&target, b"protected").is_ok());
    assert!(std::os::unix::fs::symlink(&target, &link).is_ok());

    let result = IpcServer::bind(&link);
    assert!(
        matches!(result, Err(IpcServerError::BindFailed { .. })),
        "bind must fail when socket path is a symlink"
    );
    assert_eq!(
        std::fs::read(&target).ok().as_deref(),
        Some(b"protected".as_slice()),
        "symlink target file must remain untouched"
    );
}
