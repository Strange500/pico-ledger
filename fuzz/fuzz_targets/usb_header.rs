#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let mut header = [0; pico_ledger_core::transport::HEADER_LEN];
    let copied = bytes.len().min(header.len());
    header[..copied].copy_from_slice(&bytes[..copied]);
    let _ = pico_ledger_core::transport::Header::decode(&header);
});
