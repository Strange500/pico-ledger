#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let mut record = [0; pico_ledger_core::wallet::WALLET_RECORD_LEN];
    let copied = bytes.len().min(record.len());
    record[..copied].copy_from_slice(&bytes[..copied]);
    let _ = pico_ledger_core::wallet::Wallet::from_encrypted_record(&record);
});
