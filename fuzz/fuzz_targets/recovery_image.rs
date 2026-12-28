#![no_main]

//! Bytes from a disk that claim to be a stored recovery: taken as they are, and as the body
//! of an image with a good digest, so that the reader behind the digest is reached too.

use libfuzzer_sys::fuzz_target;
use vb_runtime::recovery::image;
use vb_runtime::runtime::RunImage;

fn reads_back(bytes: &[u8]) {
    let Ok(read) = RunImage::load(bytes) else {
        return;
    };
    let again = read.store().and_then(|bytes| RunImage::load(&bytes));
    assert_eq!(again, Ok(read));
}

fuzz_target!(|data: &[u8]| {
    reads_back(data);
    if let Ok(sealed) = image::seal(data) {
        assert_eq!(image::open(&sealed), Ok(data));
        reads_back(&sealed);
    }
});
