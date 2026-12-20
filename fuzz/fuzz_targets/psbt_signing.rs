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
    let wallet = wallet();
    let review = wallet.review_psbt(&mut [1; 32], bytes);
    let mut approval_requested = false;
    let result = wallet.sign_psbt(&mut [2; 32], bytes, |candidate| {
        approval_requested = true;
        assert_eq!(review.as_ref(), Ok(candidate));
        false
    });
    assert!(result.is_err());
    assert_eq!(approval_requested, review.is_ok());

    if let Ok(review) = review {
        let signed = wallet
            .sign_psbt(&mut [3; 32], bytes, |candidate| {
                assert_eq!(&review, candidate);
                true
            })
            .expect("an accepted, approved fixture must sign");
        assert_eq!(wallet.review_psbt(&mut [4; 32], &signed), Ok(review));
    }
});
