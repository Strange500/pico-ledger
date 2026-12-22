use crate::signals::{Effects, Message, SignerMessage};
use crate::ui::{
    screens::{
        init_screen::InitScreen,
        loading_screen::{LoadingReason, LoadingScreen},
        pin_screen::PinScreen,
        seed_phrase_screen::SeedPhraseScreen,
    },
    state::AppModel,
};
use crate::wallet::*;
use alloc::{vec, vec::Vec};

const PASSWORD: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];
const WRONG: [&str; 8] = ["8"; 8];

#[test]
fn wallet_creation_failure_leaves_the_waiting_screen_and_offers_retry() {
    let mut effects = Recorder::default();
    let mut app = AppModel::Loading(LoadingScreen::new(LoadingReason::GeneratingSeedPhrase));
    app.update(Message::SeedPhraseFailed, &mut effects);
    assert_eq!(app.screen().controls, "R: Restart setup");
    app.update(Message::Next, &mut effects);
    assert!(matches!(app, AppModel::PasswordCreation(_)));
}

#[derive(Default)]
struct Recorder {
    commands: Vec<SignerMessage>,
    full: bool,
}
impl Effects for Recorder {
    fn send(&mut self, command: SignerMessage) -> Result<(), crate::signals::CommandQueueFull> {
        if self.full {
            return Err(crate::signals::CommandQueueFull);
        }
        self.commands.push(command);
        Ok(())
    }
}

#[test]
fn bip39_known_entropy_and_seed_vector() {
    let mnemonic = bip39::Mnemonic::from_entropy(&[0; 32]).unwrap();
    let words: Vec<_> = mnemonic.words().collect();
    assert_eq!(&words[..23], &["abandon"; 23]);
    assert_eq!(words[23], "art");
    // BIP-39 published 128-bit entropy / TREZOR passphrase vector.
    let mnemonic = bip39::Mnemonic::from_entropy(&[0; 16]).unwrap();
    assert_eq!(mnemonic.to_seed_normalized("TREZOR"), hex::<64>("c55257c360c07c72029aebc1b53c05ed0362ada38ead3e3e9efa3708e53495531f09a6987599d18264c1e1c92f2cf141630c7a3c4ab7c81b2f001698e7463b04"));
}
fn hex<const N: usize>(text: &str) -> [u8; N] {
    let mut result = [0; N];
    for (out, pair) in result
        .iter_mut()
        .zip(text.as_bytes().as_chunks::<2>().0.iter())
    {
        *out = u8::from_str_radix(core::str::from_utf8(pair).unwrap(), 16).unwrap();
    }
    result
}
#[test]
fn pbkdf2_matches_independent_vector() {
    assert_eq!(
        derive_encryption_key(&PASSWORD, b"pico-ledger-salt"),
        hex::<32>("a4ae140c8d00062c4405d7b437a1e380d6a7b85eff9dd488c4fef325f65e6b1c")
    );
}
#[test]
fn encryption_rejects_wrong_password_tampering_and_nonce() {
    let (mut encrypted, nonce) = encrypt_entropy(&[42; 32], &PASSWORD, [7; 12]).unwrap();
    assert_eq!(decrypt_entropy(&encrypted, &PASSWORD, &nonce), Ok([42; 32]));
    assert!(decrypt_entropy(&encrypted, &WRONG, &nonce).is_err());
    assert!(decrypt_entropy(&encrypted, &PASSWORD, &[8; 12]).is_err());
    encrypted[0] ^= 1;
    assert!(decrypt_entropy(&encrypted, &PASSWORD, &nonce).is_err());
    assert!(decrypt_entropy(&[], &PASSWORD, &nonce).is_err());
}
#[test]
fn authenticated_wrong_length_is_an_error() {
    use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, KeyInit, Nonce};
    let cipher = ChaCha20Poly1305::new(&derive_encryption_key(&PASSWORD, &[0; 12]).into());
    let ciphertext = cipher
        .encrypt(&Nonce::from([0; 12]), &[1u8; 31][..])
        .unwrap();
    assert_eq!(
        decrypt_entropy(&ciphertext, &PASSWORD, &[0; 12]),
        Err("Invalid entropy length")
    );
}
#[test]
fn wallet_lock_unlock() {
    let mut wallet = Wallet::default();
    assert_eq!(wallet.review_psbt(&mut [42; 32], &[]), Err("Wallet locked"));
    assert!(wallet.unlock(&PASSWORD).is_err());
    wallet.generate(&mut [0; 32], &PASSWORD, [1; 12]).unwrap();
    assert!(wallet.generate(&mut [2; 32], &PASSWORD, [2; 12]).is_err());
    assert_ne!(wallet.review_psbt(&mut [42; 32], &[]), Err("Wallet locked"));
    wallet.lock();
    assert_eq!(wallet.review_psbt(&mut [42; 32], &[]), Err("Wallet locked"));
    assert!(wallet.unlock(&WRONG).is_err());
    assert_eq!(wallet.review_psbt(&mut [42; 32], &[]), Err("Wallet locked"));
    wallet.unlock(&PASSWORD).unwrap();
    assert_ne!(wallet.review_psbt(&mut [42; 32], &[]), Err("Wallet locked"));
}

#[test]
fn descriptor_export_is_watch_only_and_requires_unlock() {
    let mut wallet = Wallet::default();
    wallet.generate(&mut [0; 32], &PASSWORD, [1; 12]).unwrap();
    let mut randomness = [9; 32];
    let descriptor = wallet.account_descriptor(&mut randomness).unwrap();
    assert_eq!(randomness, [0; 32]);
    assert!(descriptor.starts_with("wpkh(["));
    assert!(descriptor.contains("/84h/1h/0h]tpub"));
    assert!(descriptor.ends_with("/<0;1>/*)"));
    assert!(!descriptor.contains("tprv"));

    wallet.lock();
    assert_eq!(
        wallet.account_descriptor(&mut [9; 32]),
        Err("Wallet locked")
    );
}
#[test]
fn persisted_wallet_reopens_locked_and_recovers_the_same_account() {
    let mut wallet = Wallet::default();
    assert!(wallet.encrypted_record().is_none());
    wallet.generate(&mut [42; 32], &PASSWORD, [7; 12]).unwrap();
    let before = wallet.account_descriptor(&mut [1; 32]).unwrap();
    let record = wallet.encrypted_record().unwrap();
    drop(wallet);

    let mut reopened = Wallet::from_encrypted_record(&record).unwrap();
    assert!(reopened.is_initialized());
    assert_eq!(
        reopened.account_descriptor(&mut [2; 32]),
        Err("Wallet locked")
    );
    assert!(reopened.unlock(&WRONG).is_err());
    reopened.unlock(&PASSWORD).unwrap();
    assert_eq!(reopened.account_descriptor(&mut [3; 32]).unwrap(), before);

    let mut corrupt = record;
    corrupt[20] ^= 1;
    assert!(matches!(
        Wallet::from_encrypted_record(&corrupt),
        Err("Corrupt wallet record")
    ));
}

#[test]
fn wallet_backup_recovers_first_receive_address() {
    use bip39::{Language, Mnemonic};
    use bitcoin::{
        bip32::{DerivationPath, Xpriv, Xpub},
        secp256k1::Secp256k1,
        Address, CompressedPublicKey, Network,
    };

    let mut wallet = Wallet::default();
    let words = wallet.generate(&mut [42; 32], &PASSWORD, [7; 12]).unwrap();
    let descriptor = wallet.account_descriptor(&mut [9; 32]).unwrap();
    let (_, account) = descriptor.split_once(']').unwrap();
    let account: Xpub = account.strip_suffix("/<0;1>/*)").unwrap().parse().unwrap();
    let secp = Secp256k1::new();
    let receive_path: DerivationPath = "m/0/0".parse().unwrap();
    let first_receive_key = account.derive_pub(&secp, &receive_path).unwrap().public_key;
    let original = Address::p2wpkh(&CompressedPublicKey(first_receive_key), Network::Testnet);

    // Re-create the key from the written backup after dropping the original wallet.
    drop(wallet);
    let mnemonic = Mnemonic::parse_in_normalized(Language::English, &words.join(" ")).unwrap();
    let path: DerivationPath = "m/84'/1'/0'/0/0".parse().unwrap();
    let restored_address = |code: &str| {
        let seed = mnemonic.to_seed_normalized(code);
        let master = Xpriv::new_master(Network::Testnet, &seed).unwrap();
        let receive_key = master
            .derive_priv(&secp, &path)
            .unwrap()
            .private_key
            .public_key(&secp);
        Address::p2wpkh(&CompressedPublicKey(receive_key), Network::Testnet)
    };
    assert_eq!(restored_address(&PASSWORD.join("")), original);
    assert_ne!(restored_address(&WRONG.join("")), original);
}

#[test]
fn setup_generates_only_after_matching_codes() {
    let mut app = AppModel::Init(InitScreen::new());
    let mut effects = Recorder::default();
    app.update(Message::Next, &mut effects);
    for _ in 0..8 {
        app.update(Message::Select, &mut effects);
    }
    assert!(matches!(app, AppModel::PasswordCreation(_)));
    assert!(effects.commands.is_empty());

    app.update(Message::Next, &mut effects);
    for _ in 0..8 {
        app.update(Message::Select, &mut effects);
    }
    assert!(matches!(app, AppModel::PasswordCreation(_)));
    assert!(effects.commands.is_empty());

    for _ in 0..15 {
        app.update(Message::Select, &mut effects);
    }
    assert!(effects.commands.is_empty());
    app.update(Message::Select, &mut effects);
    assert!(matches!(app, AppModel::Loading(_)));
    assert_eq!(
        effects.commands,
        [SignerMessage::GenerateSeed { password: ["0"; 8] }]
    );
}

#[cfg(feature = "test-mode")]
#[test]
fn test_mode_setup_requires_the_unlock_code() {
    let mut app = AppModel::Init(InitScreen::new());
    let mut effects = Recorder::default();
    app.update(Message::Next, &mut effects);
    for _ in 0..2 {
        app.update(Message::Next, &mut effects);
        for _ in 0..8 {
            app.update(Message::Select, &mut effects);
        }
    }
    assert!(matches!(app, AppModel::PasswordCreation(_)));
    assert!(effects.commands.is_empty());

    for _ in 0..16 {
        app.update(Message::Select, &mut effects);
    }
    assert_eq!(
        effects.commands,
        [SignerMessage::GenerateSeed {
            password: crate::wallet::TEST_MODE_PASSWORD
        }]
    );
}

#[test]
fn pin_entry_can_erase_a_committed_digit() {
    let mut app = AppModel::Init(InitScreen::new());
    let mut effects = Recorder::default();
    app.update(Message::Next, &mut effects);
    app.update(Message::Back, &mut effects);
    app.update(Message::Select, &mut effects);
    app.update(Message::Next, &mut effects);
    app.update(Message::Select, &mut effects);
    for _ in 0..16 {
        app.update(Message::Select, &mut effects);
    }
    assert_eq!(
        effects.commands,
        [SignerMessage::GenerateSeed { password: ["0"; 8] }]
    );
}

#[test]
fn full_queue_keeps_confirmed_code_for_retry() {
    let mut app = AppModel::Init(InitScreen::new());
    let mut effects = Recorder {
        full: true,
        ..Recorder::default()
    };
    app.update(Message::Next, &mut effects);
    for _ in 0..16 {
        app.update(Message::Select, &mut effects);
    }
    assert!(matches!(app, AppModel::PasswordCreation(_)));
    effects.full = false;
    app.update(Message::Select, &mut effects);
    assert!(matches!(app, AppModel::Loading(_)));
    assert_eq!(effects.commands.len(), 1);
}
#[test]
fn loading_ignores_unrelated_responses() {
    let mut app = AppModel::Loading(LoadingScreen::new(LoadingReason::GeneratingSeedPhrase));
    let mut effects = Recorder::default();
    app.update(Message::PasswordChecked(true), &mut effects);
    assert!(matches!(app, AppModel::Loading(_)));
    app.update(Message::SeedPhraseGenerated(["abandon"; 24]), &mut effects);
    assert!(matches!(app, AppModel::SeedPhrase(_)));
}
#[test]
fn seed_backup_waits_for_a_successful_flash_save() {
    let mut app = AppModel::SeedPhrase(SeedPhraseScreen::new(["abandon"; 24]));
    let mut effects = Recorder::default();
    for step in 1..=7 {
        app.update(Message::Next, &mut effects);
        if let AppModel::SeedPhrase(screen) = &app {
            assert_eq!(screen.step, step);
        } else {
            panic!();
        }
    }
    app.update(Message::Back, &mut effects);
    if let AppModel::SeedPhrase(screen) = &app {
        assert_eq!(screen.step, 6);
    }
    app.update(Message::Next, &mut effects);
    app.update(Message::Next, &mut effects);
    assert!(effects.commands.is_empty());
    for event in crate::ui::screens::word_picker::enter_word("ability", false) {
        app.update(event, &mut effects);
    }
    assert!(effects.commands.is_empty());
    app.update(Message::Next, &mut effects);
    for _ in 0..3 {
        for event in crate::ui::screens::word_picker::enter_word("abandon", false) {
            app.update(event, &mut effects);
        }
    }
    assert!(effects.commands.is_empty());
    app.update(Message::Next, &mut effects);
    assert_eq!(effects.commands, [SignerMessage::SaveWallet]);
    assert!(matches!(app, AppModel::SeedPhrase(_)));
    app.update(Message::Next, &mut effects);
    assert_eq!(effects.commands.len(), 1);
    app.update(Message::WalletSaved(false), &mut effects);
    assert!(matches!(app, AppModel::SeedPhrase(_)));
    app.update(Message::Next, &mut effects);
    assert_eq!(
        effects.commands,
        [SignerMessage::SaveWallet, SignerMessage::SaveWallet]
    );
    app.update(Message::WalletSaved(true), &mut effects);
    assert!(matches!(app, AppModel::Home(_)));
    app = AppModel::SeedPhrase(SeedPhraseScreen::new(["abandon"; 24]));
    app.update(Message::Back, &mut effects);
    assert!(matches!(app, AppModel::SeedPhrase(_)));
}

#[test]
fn restored_wallet_reopens_locked_and_matches_the_original() {
    let mut original = Wallet::default();
    let words = original.generate(&mut [3; 32], &PASSWORD, [9; 12]).unwrap();
    let phrase = RecoveryPhrase::from_words(&words).unwrap();
    let expected = original.account_descriptor(&mut [1; 32]).unwrap();
    let mut restored = Wallet::default();
    restored.restore(&phrase, &PASSWORD, [7; 12]).unwrap();
    assert_eq!(
        restored.account_descriptor(&mut [2; 32]),
        Err("Wallet locked")
    );
    let record = restored.encrypted_record().unwrap();
    assert_eq!(
        restored.restore(&phrase, &WRONG, [5; 12]),
        Err("Wallet already initialized")
    );
    assert_eq!(restored.encrypted_record().unwrap(), record);
    let mut reopened = Wallet::from_encrypted_record(&record).unwrap();
    assert!(reopened.unlock(&WRONG).is_err());
    reopened.unlock(&PASSWORD).unwrap();
    assert_eq!(reopened.account_descriptor(&mut [3; 32]).unwrap(), expected);
}

#[test]
#[cfg(not(feature = "test-mode"))]
fn restore_requires_valid_words_and_two_matching_codes_then_waits_for_flash() {
    use crate::ui::screens::word_picker::enter_word;

    let mut app = AppModel::Init(InitScreen::new());
    let mut effects = Recorder::default();
    app.update(Message::Back, &mut effects);
    for step in 0..24 {
        for event in enter_word("abandon", step != 0) {
            app.update(event, &mut effects);
        }
    }
    // All 24 "abandon" words fail the BIP39 checksum. Re-enter the last word.
    for event in enter_word("art", true) {
        app.update(event, &mut effects);
    }
    app.update(Message::Next, &mut effects);
    assert!(matches!(app, AppModel::PasswordCreation(_)));
    for _ in 0..8 {
        app.update(Message::Select, &mut effects);
    }
    assert!(effects.commands.is_empty());
    app.update(Message::Next, &mut effects);
    for _ in 0..8 {
        app.update(Message::Select, &mut effects);
    }
    assert!(
        effects.commands.is_empty(),
        "mismatched code must not initialize"
    );
    for _ in 0..16 {
        app.update(Message::Select, &mut effects);
    }
    assert!(matches!(app, AppModel::Loading(_)));
    assert!(matches!(
        effects.commands.as_slice(),
        [SignerMessage::RestoreWallet {
            password: ["0", "0", "0", "0", "0", "0", "0", "0"],
            ..
        }]
    ));
    app.update(Message::WalletSaved(false), &mut effects);
    assert!(matches!(app, AppModel::Loading(_)));
    app.update(Message::Next, &mut effects);
    assert_eq!(effects.commands.last(), Some(&SignerMessage::SaveWallet));
    app.update(Message::WalletSaved(true), &mut effects);
    assert!(matches!(app, AppModel::Lock(_)));
}

#[test]
fn restore_menu_is_hidden_in_test_mode_or_can_be_cancelled() {
    let mut app = AppModel::Init(InitScreen::new());
    let mut effects = Recorder::default();
    app.update(Message::Back, &mut effects);
    if cfg!(feature = "test-mode") {
        assert!(matches!(app, AppModel::Init(_)));
    } else {
        assert!(matches!(app, AppModel::Restore(_)));
        app.update(Message::Back, &mut effects);
        app.update(Message::Select, &mut effects);
        assert!(matches!(app, AppModel::Init(_)));
    }
    assert!(effects.commands.is_empty());
}
#[test]
fn lock_and_password_responses_drive_navigation() {
    let mut app = AppModel::Home(crate::ui::screens::home_screen::HomeScreen::new());
    let mut effects = Recorder::default();
    app.update(Message::Next, &mut effects);
    assert_eq!(
        effects.commands.pop(),
        Some(SignerMessage::DeriveReceiveAddress { index: 0 })
    );
    app.update(Message::Lock, &mut effects);
    assert!(matches!(app, AppModel::Lock(_)));
    assert_eq!(effects.commands.pop(), Some(SignerMessage::Lock));
    app.update(
        Message::ReceiveAddress {
            index: 0,
            result: Ok("tb1qexample".into()),
        },
        &mut effects,
    );
    assert!(matches!(app, AppModel::Lock(_)));
    for _ in 0..8 {
        app.update(Message::Select, &mut effects);
    }
    assert_eq!(
        effects.commands.pop(),
        Some(SignerMessage::CheckPassword { password: ["0"; 8] })
    );
    app.update(Message::PasswordChecked(false), &mut effects);
    assert!(matches!(app, AppModel::Lock(_)));
    for _ in 0..8 {
        app.update(Message::Select, &mut effects);
    }
    app.update(Message::PasswordChecked(true), &mut effects);
    assert!(matches!(app, AppModel::Home(_)));
}

#[test]
fn psbt_review_requires_a_completed_hold_on_the_final_page() {
    use bitcoin::hashes::Hash;

    let review = crate::psbt::TransactionReview {
        txid: bitcoin::Txid::all_zeros(),
        version: 2,
        lock_time: 0,
        input_count: 1,
        sequences: vec![u32::MAX],
        total_input_sat: 100_000,
        total_output_sat: 99_000,
        fee_sat: 1_000,
        outputs: vec![
            crate::psbt::ReviewedOutput {
                address: "tb1qwnf2mr9y246q5ttkjyy5y302era3frexsn7s26".into(),
                amount_sat: 90_000,
                is_change: false,
            },
            crate::psbt::ReviewedOutput {
                address: "tb1qmkeqzr4mxnhpzayzwgxllg6jjs5w5ej0kyhwnp".into(),
                amount_sat: 9_000,
                is_change: true,
            },
        ],
    };
    let mut app = AppModel::Home(crate::ui::screens::home_screen::HomeScreen::new());
    let mut effects = Recorder::default();
    app.update(
        Message::PsbtReview {
            request_id: 7,
            review,
        },
        &mut effects,
    );
    assert_eq!(app.inactivity_timeout().unwrap().as_secs(), 120);
    for title in [
        "Recipient 1/2 Amount",
        "Recipient 1/2 Addr",
        "Change 2/2 Amount",
        "Change 2/2 Addr",
        "Transaction fee",
    ] {
        assert_eq!(app.screen().title, title);
        assert!(!app.screen().hold_to_sign);
        app.update(Message::ConfirmSignHold, &mut effects);
        app.update(Message::Select, &mut effects);
        assert!(effects.commands.is_empty());
        app.update(Message::Next, &mut effects);
    }
    app.update(Message::Select, &mut effects);
    assert!(app.screen().hold_to_sign);
    assert!(effects.commands.is_empty());
    app.update(Message::ConfirmSignHold, &mut effects);
    assert_eq!(
        effects.commands,
        [SignerMessage::ApprovePsbt { request_id: 7 }]
    );
}

#[test]
fn psbt_received_off_home_is_rejected() {
    use bitcoin::hashes::Hash;

    let mut app = AppModel::Lock(PinScreen::new());
    let mut effects = Recorder::default();
    app.update(
        Message::PsbtReview {
            request_id: 9,
            review: crate::psbt::TransactionReview {
                txid: bitcoin::Txid::all_zeros(),
                version: 2,
                lock_time: 0,
                input_count: 0,
                sequences: Vec::new(),
                total_input_sat: 0,
                total_output_sat: 0,
                fee_sat: 0,
                outputs: Vec::new(),
            },
        },
        &mut effects,
    );
    assert_eq!(
        effects.commands,
        [SignerMessage::RejectPsbt { request_id: 9 }]
    );
}

#[test]
fn descriptor_export_requires_physical_confirmation() {
    let mut app = AppModel::Home(crate::ui::screens::home_screen::HomeScreen::new());
    let mut effects = Recorder::default();
    app.update(Message::DescriptorReview { request_id: 11 }, &mut effects);
    assert!(effects.commands.is_empty());
    app.update(Message::Select, &mut effects);
    assert_eq!(
        effects.commands,
        [SignerMessage::ApproveDescriptor { request_id: 11 }]
    );

    let mut locked = AppModel::Lock(PinScreen::new());
    let mut locked_effects = Recorder::default();
    locked.update(
        Message::DescriptorReview { request_id: 12 },
        &mut locked_effects,
    );
    assert_eq!(
        locked_effects.commands,
        [SignerMessage::RejectDescriptor { request_id: 12 }]
    );
}
#[test]
fn inactivity_does_not_interrupt_setup_or_seed_backup() {
    let mut app = AppModel::Init(InitScreen::new());
    let mut effects = Recorder::default();
    app.update(Message::Lock, &mut effects);
    assert!(matches!(app, AppModel::Init(_)));
    app.update(Message::Next, &mut effects);
    app.update(Message::Lock, &mut effects);
    assert!(matches!(app, AppModel::PasswordCreation(_)));
    app = AppModel::SeedPhrase(SeedPhraseScreen::new(["abandon"; 24]));
    app.update(Message::Lock, &mut effects);
    assert!(matches!(app, AppModel::SeedPhrase(_)));
    assert!(effects.commands.is_empty());
}

#[test]
fn bip32_master_matches_published_vector_one() {
    use bitcoin::{bip32::Xpriv, Network};
    let key = Xpriv::new_master(
        Network::Testnet,
        &hex::<16>("000102030405060708090a0b0c0d0e0f"),
    )
    .unwrap();
    assert_eq!(
        key.private_key.secret_bytes(),
        hex::<32>("e8f32e723decf4051aefac8e2c93c9c5b214313817cdb01a1494b917c8436b35")
    );
    assert_eq!(
        key.chain_code.as_bytes(),
        &hex::<32>("873dff81c02f525623fd1fe5167eac3a55a049de3d314bb42ee227ffed37d508")
    );
}

#[test]
fn generation_clears_callers_entropy_on_success_and_rejection() {
    let mut wallet = Wallet::default();
    let mut entropy = [42; 32];
    wallet.generate(&mut entropy, &PASSWORD, [1; 12]).unwrap();
    assert_eq!(entropy, [0; 32]);
    entropy.fill(42);
    assert!(wallet.generate(&mut entropy, &PASSWORD, [2; 12]).is_err());
    assert_eq!(entropy, [0; 32]);
}

#[test]
fn cancelled_usb_approval_does_not_affect_the_next_request() {
    let mut app = AppModel::Home(crate::ui::screens::home_screen::HomeScreen::new());
    let mut effects = Recorder::default();
    app.update(Message::DescriptorReview { request_id: 1 }, &mut effects);
    app.update(Message::UsbCancelled { request_id: 1 }, &mut effects);
    assert_eq!(app.inactivity_timeout().unwrap().as_secs(), 60);
    app.update(Message::Select, &mut effects);
    assert!(effects.commands.is_empty());

    app.update(Message::DescriptorReview { request_id: 2 }, &mut effects);
    app.update(Message::UsbCancelled { request_id: 1 }, &mut effects);
    app.update(Message::Select, &mut effects);
    assert_eq!(
        effects.commands,
        [SignerMessage::ApproveDescriptor { request_id: 2 }]
    );
}
