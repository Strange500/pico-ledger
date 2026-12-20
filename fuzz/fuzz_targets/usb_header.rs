#![no_main]

use libfuzzer_sys::fuzz_target;
use pico_ledger_core::transport::{Header, Kind, HEADER_LEN, MAGIC, VERSION};

fuzz_target!(|bytes: &[u8]| {
    let mut header = [0; HEADER_LEN];
    let copied = bytes.len().min(header.len());
    header[..copied].copy_from_slice(&bytes[..copied]);
    let decoded = Header::decode(&header);
    let has_valid_prefix =
        header.starts_with(&MAGIC) && header[4] == VERSION && Kind::try_from(header[5]).is_ok();
    assert_eq!(decoded.is_ok(), has_valid_prefix);
    if let Ok(decoded) = decoded {
        assert_eq!(decoded.encode(), header);
    }
});
