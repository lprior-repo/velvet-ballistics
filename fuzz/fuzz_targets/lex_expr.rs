#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let result = vb_compile::lexer::lex_expr(text);
    if let Ok(tokens) = &result {
        assert!(tokens.len() < 65536, "lex_expr produced too many tokens");
    }
});
