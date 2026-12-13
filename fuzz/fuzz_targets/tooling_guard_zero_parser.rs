#![no_main]
use libfuzzer_sys::fuzz_target;
use std::io::Write;

fuzz_target!(|data: &[u8]| {
    let mut tmp = match tempfile::NamedTempFile::new() {
        Ok(f) => f,
        Err(_) => return,
    };

    if tmp.write_all(data).is_err() {
        return;
    }
    if tmp.flush().is_err() {
        return;
    }

    let fake_test_path = {
        let tmp_path = tmp.path().to_string_lossy().to_string();
        let mut fake_test = match tempfile::NamedTempFile::new() {
            Ok(f) => f,
            Err(_) => return,
        };
        let script = format!("#!/usr/bin/env bash\ncat '{}'\nexit 0\n", tmp_path);
        if fake_test.write_all(script.as_bytes()).is_err() {
            return;
        }
        if fake_test.flush().is_err() {
            return;
        }
        let path = fake_test.path().to_string_lossy().to_string();
        match std::process::Command::new("chmod")
            .arg("+x")
            .arg(&path)
            .output()
        {
            Ok(_) | Err(_) => {}
        }
        path
    };

    let script_args = ["scripts/guard-zero-tests.sh", "--", fake_test_path.as_str()];
    fuzz_lib::bounded_cmd::run_smoke_bounded("bash", &script_args, &[]);
});
