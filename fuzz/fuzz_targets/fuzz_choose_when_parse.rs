#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;

fn fuzz_choose_when(when_strings: &[String]) {
    let mut yaml =
        String::from("version: velvet-ballistics/v1\nname: fuzz\nwhen:\n  manual: {}\nsteps:\n");
    yaml.push_str("  - id: pick\n    choose:\n      branches:\n");

    let count = when_strings.len().min(64);
    for (i, when) in when_strings.iter().take(count).enumerate() {
        let safe_when = when.replace('\"', "\\\"");
        yaml.push_str(&format!(
            "        - when: \"{}\"\n          steps:\n",
            safe_when
        ));
        yaml.push_str(&format!(
            "            - id: b{i}\n              set:\n                output: out_{i}\n                value: \"1\"\n"
        ));
    }
    yaml.push_str("      otherwise: done\n");
    yaml.push_str("  - id: done\n    finish:\n      result: \"ok\"\n");

    let result = vb_compile::compile_workflow(yaml.as_bytes());
    match result {
        Ok(workflow) => {
            assert!(
                workflow.node_count() > 0,
                "compile_workflow Ok returned 0 nodes (validator bypassed)"
            );
        }
        Err(errors) => {
            assert!(
                !errors.is_empty(),
                "compile_workflow Err with empty errors vec"
            );
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let mut when_strings: Vec<String> = Vec::new();
    let mut current = String::new();
    for &byte in data.iter().take(1024) {
        if byte == 0 {
            if !current.is_empty() {
                when_strings.push(std::mem::take(&mut current));
            }
        } else {
            current.push(char::from(byte));
        }
    }
    if !current.is_empty() {
        when_strings.push(current);
    }
    if when_strings.is_empty() {
        when_strings.push("0".to_string());
    }
    fuzz_choose_when(&when_strings);
});
