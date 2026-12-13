#![no_main]
use libfuzzer_sys::fuzz_target;

fn utf8_prefix(input: &str, max_bytes: usize) -> &str {
    if input.len() <= max_bytes {
        return input;
    }
    let mut end = 0usize;
    for (idx, ch) in input.char_indices() {
        let Some(next) = idx.checked_add(ch.len_utf8()) else {
            break;
        };
        if next > max_bytes {
            break;
        }
        end = next;
    }
    input.get(..end).unwrap_or("")
}

fuzz_target!(|data: &[u8]| {
    let input = match std::str::from_utf8(data) {
        Ok(s) => s,
        Err(_) => return,
    };

    let input = utf8_prefix(input, 4096);

    let args: Vec<&str> = input.split_whitespace().take(10).collect();
    if args.is_empty() {
        return;
    }

    let Some(capacity) = args.len().checked_add(1) else {
        return;
    };
    let mut argv = Vec::with_capacity(capacity);
    argv.push("scripts/kani-list.sh");
    argv.extend(args);
    fuzz_lib::bounded_cmd::run_smoke_bounded("bash", &argv, &[]);
});
