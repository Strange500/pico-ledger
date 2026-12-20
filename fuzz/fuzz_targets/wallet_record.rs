#![no_main]

use libfuzzer_sys::fuzz_target;
use pico_ledger_core::wallet::{Wallet, TEST_MODE_ENTROPY, TEST_MODE_PASSWORD, WALLET_RECORD_LEN};
use std::sync::OnceLock;

fn synthetic_record() -> [u8; WALLET_RECORD_LEN] {
    static RECORD: OnceLock<[u8; WALLET_RECORD_LEN]> = OnceLock::new();
    *RECORD.get_or_init(|| {
        let mut wallet = Wallet::default();
        let mut entropy = TEST_MODE_ENTROPY;
        wallet
            .generate(&mut entropy, &TEST_MODE_PASSWORD, [0; 12])
            .expect("fixed test wallet setup must succeed");
        wallet
            .encrypted_record()
            .expect("wallet must have a record")
    })
}

fuzz_target!(|bytes: &[u8]| {
    let mut record = synthetic_record();
    let copied = bytes.len().min(record.len());
    record[..copied].copy_from_slice(&bytes[..copied]);
    let decoded = Wallet::from_encrypted_record(&record);
    if bytes.is_empty() {
        assert!(decoded.is_ok());
    }
    if let Ok(wallet) = decoded {
        assert_eq!(wallet.encrypted_record(), Some(record));
        assert_eq!(
            wallet.account_descriptor(&mut [1; 32]),
            Err("Wallet locked")
        );
    }
});
