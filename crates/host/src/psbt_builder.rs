use bitcoin::{
    absolute::LockTime,
    address::NetworkUnchecked,
    bip32::{ChildNumber, DerivationPath, Fingerprint, KeySource, Xpub},
    consensus::encode::deserialize_hex,
    key::Secp256k1,
    psbt::Psbt,
    transaction::Version,
    Address, Amount, EcdsaSighashType, Network, NetworkKind, OutPoint, PublicKey, ScriptBuf,
    Sequence, Transaction, TxIn, TxOut, Witness,
};
use std::{error::Error, str::FromStr};

pub struct TestFixture {
    pub descriptor: String,
    pub previous_transaction_hex: String,
    pub funding_address: String,
    pub recipient_address: String,
    pub psbt: Vec<u8>,
}

pub struct BuildRequest<'a> {
    pub network: Network,
    pub descriptor: &'a str,
    pub previous_transaction_hex: &'a str,
    pub vout: u32,
    pub input_index: u32,
    pub recipient: &'a str,
    pub amount_sat: u64,
    pub fee_sat: u64,
    pub change_index: u32,
}

struct AccountDescriptor {
    fingerprint: Fingerprint,
    account: Xpub,
}

fn parse_descriptor(descriptor: &str) -> Result<AccountDescriptor, Box<dyn Error>> {
    let descriptor = descriptor.trim();
    let key = descriptor
        .strip_prefix("wpkh([")
        .and_then(|value| value.strip_suffix("/<0;1>/*)"))
        .ok_or("Unsupported descriptor format")?;
    let (origin, account) = key.split_once(']').ok_or("Missing key origin")?;
    let (fingerprint, path) = origin.split_once('/').ok_or("Missing origin path")?;
    if path != "84h/1h/0h" {
        return Err("Only testnet BIP84 account zero is supported".into());
    }
    let fingerprint = Fingerprint::from_str(fingerprint)?;
    let account = Xpub::from_str(account)?;
    if account.network != NetworkKind::Test || account.depth != 3 {
        return Err("Descriptor does not contain a testnet account xpub".into());
    }
    Ok(AccountDescriptor {
        fingerprint,
        account,
    })
}

fn full_path(chain: u32, index: u32) -> Result<DerivationPath, Box<dyn Error>> {
    Ok(DerivationPath::from(vec![
        ChildNumber::from_hardened_idx(84)?,
        ChildNumber::from_hardened_idx(1)?,
        ChildNumber::from_hardened_idx(0)?,
        ChildNumber::from_normal_idx(chain)?,
        ChildNumber::from_normal_idx(index)?,
    ]))
}

fn derived_key(
    descriptor: &AccountDescriptor,
    chain: u32,
    index: u32,
) -> Result<(bitcoin::secp256k1::PublicKey, ScriptBuf, KeySource), Box<dyn Error>> {
    let secp = Secp256k1::verification_only();
    let relative_path = DerivationPath::from(vec![
        ChildNumber::from_normal_idx(chain)?,
        ChildNumber::from_normal_idx(index)?,
    ]);
    let public_key = descriptor
        .account
        .derive_pub(&secp, &relative_path)?
        .public_key;
    let script = ScriptBuf::new_p2wpkh(&PublicKey::new(public_key).wpubkey_hash()?);
    Ok((
        public_key,
        script,
        (descriptor.fingerprint, full_path(chain, index)?),
    ))
}

pub fn address(
    descriptor: &str,
    chain: u32,
    index: u32,
    network: Network,
) -> Result<String, Box<dyn Error>> {
    if chain > 1 {
        return Err("Chain must be 0 for receive or 1 for change".into());
    }
    let descriptor = parse_descriptor(descriptor)?;
    let (_, script, _) = derived_key(&descriptor, chain, index)?;
    Ok(Address::from_script(&script, network)?.to_string())
}

pub fn build(request: &BuildRequest<'_>) -> Result<Vec<u8>, Box<dyn Error>> {
    let descriptor = parse_descriptor(request.descriptor)?;
    let previous: Transaction = deserialize_hex(request.previous_transaction_hex.trim())?;
    let previous_output = previous
        .output
        .get(usize::try_from(request.vout)?)
        .ok_or("Previous output index is out of bounds")?
        .clone();
    let (input_key, input_script, input_source) = derived_key(&descriptor, 0, request.input_index)?;
    if previous_output.script_pubkey != input_script {
        return Err("Previous output does not belong to the descriptor index".into());
    }

    let recipient = Address::<NetworkUnchecked>::from_str(request.recipient)?
        .require_network(request.network)?;
    if !recipient.script_pubkey().is_p2wpkh() {
        return Err("Recipient must be a P2WPKH address for the selected network".into());
    }
    if Amount::from_sat(request.amount_sat) < recipient.script_pubkey().minimal_non_dust() {
        return Err("Recipient amount would be dust".into());
    }
    let spend = request
        .amount_sat
        .checked_add(request.fee_sat)
        .ok_or("Amount overflow")?;
    let change_sat = previous_output
        .value
        .to_sat()
        .checked_sub(spend)
        .ok_or("Amount and fee exceed the input")?;

    let mut outputs = vec![TxOut {
        value: Amount::from_sat(request.amount_sat),
        script_pubkey: recipient.script_pubkey(),
    }];
    let change = if change_sat == 0 {
        None
    } else {
        let (key, script, source) = derived_key(&descriptor, 1, request.change_index)?;
        if Amount::from_sat(change_sat) < script.minimal_non_dust() {
            return Err("Change would be dust".into());
        }
        outputs.push(TxOut {
            value: Amount::from_sat(change_sat),
            script_pubkey: script,
        });
        Some((key, source))
    };

    let unsigned = Transaction {
        version: Version::TWO,
        lock_time: LockTime::ZERO,
        input: vec![TxIn {
            previous_output: OutPoint {
                txid: previous.compute_txid(),
                vout: request.vout,
            },
            script_sig: ScriptBuf::new(),
            sequence: Sequence::ENABLE_RBF_NO_LOCKTIME,
            witness: Witness::new(),
        }],
        output: outputs,
    };
    let mut psbt = Psbt::from_unsigned_tx(unsigned)?;
    psbt.inputs[0].non_witness_utxo = Some(previous);
    psbt.inputs[0].witness_utxo = Some(previous_output);
    psbt.inputs[0].sighash_type = Some(EcdsaSighashType::All.into());
    psbt.inputs[0]
        .bip32_derivation
        .insert(input_key, input_source);
    if let Some((key, source)) = change {
        psbt.outputs[1].bip32_derivation.insert(key, source);
    }
    let bytes = psbt.serialize();
    pico_ledger_core::psbt::check_structure(&bytes)?;
    Ok(bytes)
}

/// Builds a synthetic, non-broadcastable transaction for exercising the complete
/// deterministic test-mode firmware flow without obtaining testnet coins first.
pub fn test_fixture() -> Result<TestFixture, Box<dyn Error>> {
    let descriptor = test_descriptor()?;
    let parsed = parse_descriptor(&descriptor)?;
    let (_, funding_script, _) = derived_key(&parsed, 0, 0)?;
    let funding_address = Address::from_script(&funding_script, Network::Testnet)?.to_string();
    let (_, recipient_script, _) = derived_key(&parsed, 0, 1)?;
    let recipient_address = Address::from_script(&recipient_script, Network::Testnet)?.to_string();
    let previous = test_previous_transaction(vec![TxOut {
        value: Amount::from_sat(100_000),
        script_pubkey: funding_script,
    }]);
    let previous_transaction_hex = bitcoin::consensus::encode::serialize_hex(&previous);
    let psbt = build(&BuildRequest {
        network: Network::Testnet,
        descriptor: &descriptor,
        previous_transaction_hex: &previous_transaction_hex,
        vout: 0,
        input_index: 0,
        recipient: &recipient_address,
        amount_sat: 90_000,
        fee_sat: 1_000,
        change_index: 0,
    })?;
    Ok(TestFixture {
        descriptor,
        previous_transaction_hex,
        funding_address,
        recipient_address,
        psbt,
    })
}

fn test_descriptor() -> Result<String, Box<dyn Error>> {
    use pico_ledger_core::wallet::{Wallet, TEST_MODE_ENTROPY, TEST_MODE_PASSWORD};

    let mut wallet = Wallet::default();
    let mut entropy = TEST_MODE_ENTROPY;
    wallet.generate(&mut entropy, &TEST_MODE_PASSWORD, [0; 12])?;
    Ok(wallet.account_descriptor(&mut [1; 32])?)
}

fn test_previous_transaction(output: Vec<TxOut>) -> Transaction {
    Transaction {
        version: Version::ONE,
        lock_time: LockTime::ZERO,
        input: vec![TxIn {
            previous_output: OutPoint::null(),
            script_sig: ScriptBuf::new(),
            sequence: Sequence::MAX,
            witness: Witness::new(),
        }],
        output,
    }
}

/// Exercises the largest input and output counts and a near-limit payload.
/// The previous transaction is synthetic and cannot be broadcast.
pub fn stress_fixture() -> Result<TestFixture, Box<dyn Error>> {
    use pico_ledger_core::psbt::{check_structure, MAX_INPUTS, MAX_OUTPUTS, MAX_PSBT_BYTES};

    let descriptor = test_descriptor()?;
    let parsed = parse_descriptor(&descriptor)?;
    let (funding_key, funding_script, funding_source) = derived_key(&parsed, 0, 0)?;
    let funding_address = Address::from_script(&funding_script, Network::Testnet)?.to_string();
    let funding_output = TxOut {
        value: Amount::from_sat(100_000),
        script_pubkey: funding_script,
    };
    let mut previous = test_previous_transaction(vec![funding_output.clone(); 32]);
    previous.input[0].witness = Witness::from_slice(&[[0u8]; 32]);

    let recipient_count = MAX_OUTPUTS - 1;
    let mut outputs = Vec::with_capacity(MAX_OUTPUTS);
    for index in 1..=recipient_count {
        let (_, script_pubkey, _) = derived_key(&parsed, 0, u32::try_from(index)?)?;
        outputs.push(TxOut {
            value: Amount::from_sat(100_000),
            script_pubkey,
        });
    }
    let recipient_address =
        Address::from_script(&outputs[0].script_pubkey, Network::Testnet)?.to_string();
    let (change_key, change_script, change_source) = derived_key(&parsed, 1, 0)?;
    outputs.push(TxOut {
        value: Amount::from_sat(99_000),
        script_pubkey: change_script,
    });

    let previous_txid = previous.compute_txid();
    let unsigned = Transaction {
        version: Version::TWO,
        lock_time: LockTime::ZERO,
        input: (0..u32::try_from(MAX_INPUTS)?)
            .map(|vout| TxIn {
                previous_output: OutPoint {
                    txid: previous_txid,
                    vout,
                },
                sequence: Sequence::ENABLE_RBF_NO_LOCKTIME,
                ..TxIn::default()
            })
            .collect(),
        output: outputs,
    };
    let mut psbt = Psbt::from_unsigned_tx(unsigned)?;
    for input in &mut psbt.inputs {
        input.non_witness_utxo = Some(previous.clone());
        input.witness_utxo = Some(funding_output.clone());
        input
            .bip32_derivation
            .insert(funding_key, funding_source.clone());
    }
    psbt.outputs[recipient_count]
        .bip32_derivation
        .insert(change_key, change_source);

    // The parser reserves 109 bytes per unsigned input. This script grows the
    // same previous transaction in all eight input maps. Its length prefix
    // grows by two bytes. The enclosing transaction already exceeds 252 bytes.
    let unsigned_budget = MAX_PSBT_BYTES - MAX_INPUTS * 109;
    let available = unsigned_budget
        .checked_sub(psbt.serialize().len())
        .ok_or("Stress fixture exceeds the PSBT size budget")?;
    let padding = (available / MAX_INPUTS)
        .checked_sub(2)
        .ok_or("Stress fixture has no room for padding")?;
    previous.input[0].script_sig = ScriptBuf::from_bytes(vec![0; padding]);
    let txid = previous.compute_txid();
    for (txin, input) in psbt.unsigned_tx.input.iter_mut().zip(&mut psbt.inputs) {
        txin.previous_output.txid = txid;
        input.non_witness_utxo = Some(previous.clone());
    }
    let psbt = psbt.serialize();
    check_structure(&psbt)?;
    Ok(TestFixture {
        descriptor,
        previous_transaction_hex: bitcoin::consensus::encode::serialize_hex(&previous),
        funding_address,
        recipient_address,
        psbt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stress_fixture_signs_at_the_count_and_size_limits() {
        use pico_ledger_core::{
            psbt::{MAX_INPUTS, MAX_OUTPUTS, MAX_PSBT_BYTES},
            wallet::{Wallet, TEST_MODE_ENTROPY, TEST_MODE_PASSWORD},
        };

        let fixture = stress_fixture().unwrap();
        let psbt = Psbt::deserialize(&fixture.psbt).unwrap();
        let remaining = MAX_PSBT_BYTES - MAX_INPUTS * 109 - fixture.psbt.len();
        assert!(remaining < MAX_INPUTS);
        assert_eq!(psbt.inputs.len(), MAX_INPUTS);
        assert_eq!(psbt.outputs.len(), MAX_OUTPUTS);
        assert!(psbt.inputs.iter().all(|input| {
            let previous = input.non_witness_utxo.as_ref().unwrap();
            previous.output.len() == 32 && previous.input[0].witness.len() == 32
        }));

        let mut wallet = Wallet::default();
        let mut entropy = TEST_MODE_ENTROPY;
        wallet
            .generate(&mut entropy, &TEST_MODE_PASSWORD, [0; 12])
            .unwrap();
        let signed = wallet
            .sign_psbt(&mut [3; 32], &fixture.psbt, |review| {
                assert_eq!(review.fee_sat, 1_000);
                assert_eq!(review.total_input_sat, 800_000);
                assert_eq!(review.total_output_sat, 799_000);
                assert!(review.outputs[..7]
                    .iter()
                    .all(|output| !output.is_change && output.amount_sat == 100_000));
                assert!(review.outputs[7].is_change);
                assert_eq!(review.outputs[7].amount_sat, 99_000);
                true
            })
            .unwrap();
        assert!(signed.len() <= MAX_PSBT_BYTES);
        let signed = Psbt::deserialize(&signed).unwrap();
        assert_eq!(psbt.unsigned_tx, signed.unsigned_tx);
        assert!(signed
            .inputs
            .iter()
            .all(|input| input.partial_sigs.len() == 1));
    }

    #[test]
    fn builds_policy_compatible_psbt() {
        let password = ["1", "2", "3", "4", "5", "6", "7", "8"];
        let mut wallet = pico_ledger_core::wallet::Wallet::default();
        wallet.generate(&mut [0; 32], &password, [1; 12]).unwrap();
        let descriptor = wallet.account_descriptor(&mut [9; 32]).unwrap();
        let parsed_descriptor = parse_descriptor(&descriptor).unwrap();
        let (_, input_script, _) = derived_key(&parsed_descriptor, 0, 0).unwrap();
        let previous = Transaction {
            version: Version::ONE,
            lock_time: LockTime::ZERO,
            input: vec![TxIn {
                previous_output: OutPoint::null(),
                script_sig: ScriptBuf::new(),
                sequence: Sequence::MAX,
                witness: Witness::new(),
            }],
            output: vec![TxOut {
                value: Amount::from_sat(100_000),
                script_pubkey: input_script.clone(),
            }],
        };
        let (_, recipient_script, _) = derived_key(&parsed_descriptor, 0, 9).unwrap();
        let recipient = Address::from_script(&recipient_script, Network::Testnet).unwrap();
        let previous_hex = bitcoin::consensus::encode::serialize_hex(&previous);
        let bytes = build(&BuildRequest {
            network: Network::Testnet,
            descriptor: &descriptor,
            previous_transaction_hex: &previous_hex,
            vout: 0,
            input_index: 0,
            recipient: &recipient.to_string(),
            amount_sat: 90_000,
            fee_sat: 1_000,
            change_index: 0,
        })
        .unwrap();
        let psbt = Psbt::deserialize(&bytes).unwrap();
        assert_eq!(psbt.inputs[0].non_witness_utxo, Some(previous));
        assert_eq!(psbt.unsigned_tx.output[0].value, Amount::from_sat(90_000));
        assert_eq!(psbt.unsigned_tx.output[1].value, Amount::from_sat(9_000));
        assert_eq!(psbt.inputs[0].bip32_derivation.len(), 1);
        assert_eq!(psbt.outputs[1].bip32_derivation.len(), 1);

        let review = wallet.review_psbt(&mut [2; 32], &bytes).unwrap();
        assert_eq!(review.fee_sat, 1_000);
        assert_eq!(review.outputs.len(), 2);
        assert!(review.outputs[1].is_change);
        assert!(wallet.sign_psbt(&mut [3; 32], &bytes, |_| true).is_ok());
        assert_eq!(
            address(&descriptor, 0, 0, Network::Testnet).unwrap(),
            Address::from_script(&input_script, Network::Testnet)
                .unwrap()
                .to_string()
        );
    }

    #[test]
    fn regtest_addresses_and_psbt_match_the_same_scripts() {
        let fixture = test_fixture().unwrap();
        let tb = address(&fixture.descriptor, 0, 1, Network::Testnet).unwrap();
        let bcrt = address(&fixture.descriptor, 0, 1, Network::Regtest).unwrap();
        assert!(tb.starts_with("tb1"));
        assert!(bcrt.starts_with("bcrt1"));
        let build_for = |network, recipient: &str| {
            build(&BuildRequest {
                network,
                descriptor: &fixture.descriptor,
                previous_transaction_hex: &fixture.previous_transaction_hex,
                vout: 0,
                input_index: 0,
                recipient,
                amount_sat: 90_000,
                fee_sat: 1_000,
                change_index: 0,
            })
        };
        assert_eq!(build_for(Network::Regtest, &bcrt).unwrap(), fixture.psbt);
        assert!(build_for(Network::Regtest, &tb).is_err());
        assert!(build_for(Network::Testnet, &bcrt).is_err());
    }

    #[test]
    fn builder_enforces_firmware_previous_transaction_limit() {
        let fixture = test_fixture().unwrap();
        let mut previous: Transaction = deserialize_hex(&fixture.previous_transaction_hex).unwrap();
        let build_for = |previous: &Transaction| {
            build(&BuildRequest {
                network: Network::Testnet,
                descriptor: &fixture.descriptor,
                previous_transaction_hex: &bitcoin::consensus::encode::serialize_hex(previous),
                vout: 0,
                input_index: 0,
                recipient: &fixture.recipient_address,
                amount_sat: 90_000,
                fee_sat: 1_000,
                change_index: 0,
            })
        };
        let output = previous.output[0].clone();
        previous.output.resize(32, output.clone());
        assert!(build_for(&previous).is_ok());
        previous.output.push(output);
        assert_eq!(
            build_for(&previous).unwrap_err().to_string(),
            "Output limit exceeded"
        );
    }

    #[test]
    fn deterministic_test_fixture_is_signable() {
        let fixture = test_fixture().unwrap();
        let mut wallet = pico_ledger_core::wallet::Wallet::default();
        let mut entropy = pico_ledger_core::wallet::TEST_MODE_ENTROPY;
        wallet
            .generate(
                &mut entropy,
                &pico_ledger_core::wallet::TEST_MODE_PASSWORD,
                [0; 12],
            )
            .unwrap();

        assert_eq!(
            address(&fixture.descriptor, 0, 0, Network::Testnet).unwrap(),
            fixture.funding_address
        );
        assert_eq!(
            fixture.funding_address,
            "tb1qmkeqzr4mxnhpzayzwgxllg6jjs5w5ej0kyhwnp"
        );
        assert_eq!(
            address(&fixture.descriptor, 0, 1, Network::Testnet).unwrap(),
            fixture.recipient_address
        );
        assert_eq!(
            fixture.recipient_address,
            "tb1qwnf2mr9y246q5ttkjyy5y302era3frexsn7s26"
        );
        let mut randomness = [9; 32];
        for index in [0, 1, 17, u32::MAX >> 1] {
            assert_eq!(
                wallet.receive_address(&mut randomness, index).unwrap(),
                address(&fixture.descriptor, 0, index, Network::Testnet).unwrap()
            );
            assert_eq!(randomness, [0; 32]);
            randomness = [9; 32];
        }
        assert_eq!(
            wallet.receive_address(&mut randomness, 1 << 31),
            Err("Invalid receive index")
        );
        assert_eq!(randomness, [0; 32]);
        let review = wallet.review_psbt(&mut [2; 32], &fixture.psbt).unwrap();
        assert_eq!(review.total_input_sat, 100_000);
        assert_eq!(review.fee_sat, 1_000);
        assert!(wallet
            .sign_psbt(&mut [3; 32], &fixture.psbt, |_| true)
            .is_ok());
        wallet.lock();
        assert_eq!(
            wallet.receive_address(&mut [9; 32], 0),
            Err("Wallet locked")
        );
    }
}
