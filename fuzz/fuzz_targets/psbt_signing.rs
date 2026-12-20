#![no_main]

use libfuzzer_sys::fuzz_target;
use pico_ledger_core::wallet::{Wallet, TEST_MODE_PASSWORD};
use std::sync::OnceLock;

fn wallet() -> &'static Wallet {
    static WALLET: OnceLock<Wallet> = OnceLock::new();
    WALLET.get_or_init(|| {
        let mut wallet = Wallet::default();
        wallet
            .generate(&mut [0; 32], &TEST_MODE_PASSWORD, [0; 12])
            .expect("fixed test wallet setup must succeed");
        wallet
    })
}

fuzz_target!(|bytes: &[u8]| {
    let _ = wallet().sign_psbt(&mut [1; 32], bytes, |_| true);
});
