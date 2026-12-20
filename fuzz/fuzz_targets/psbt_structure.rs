#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let _ = pico_ledger_core::psbt::check_structure(bytes);
});
