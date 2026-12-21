//! Check the simple wallet demo output using rust-bitcoin.

use bitcoin::{
    psbt::Psbt,
    secp256k1::{Message, Secp256k1},
    sighash::SighashCache,
    EcdsaSighashType, ScriptBuf,
};
use std::{env, error::Error, fs};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args_os().collect();
    let [_, before, after] = args.as_slice() else {
        return Err("Usage: verify_fixture <unsigned.psbt> <signed.psbt>".into());
    };

    let unsigned = Psbt::deserialize(&fs::read(before)?)?;
    let mut signed = Psbt::deserialize(&fs::read(after)?)?;
    let ([txin], [original], [input]) = (
        unsigned.unsigned_tx.input.as_slice(),
        unsigned.inputs.as_slice(),
        signed.inputs.as_mut_slice(),
    ) else {
        return Err("Expected the single-input test fixture".into());
    };
    let previous = original
        .non_witness_utxo
        .as_ref()
        .ok_or("Missing source transaction")?;
    let outpoint = txin.previous_output;
    let coin = previous
        .output
        .get(outpoint.vout as usize)
        .ok_or("Missing source output")?;
    if previous.compute_txid() != outpoint.txid {
        return Err("Wrong source transaction".into());
    }

    let signatures = std::mem::take(&mut input.partial_sigs);
    if signatures.len() != 1 || signed != unsigned {
        return Err("Expected exactly one signature and no other PSBT change".into());
    }
    let (key, signature) = signatures.into_iter().next().ok_or("Missing signature")?;
    if signature.sighash_type != EcdsaSighashType::All
        || ScriptBuf::new_p2wpkh(&key.wpubkey_hash()?) != coin.script_pubkey
    {
        return Err("Signature does not apply to the expected source output".into());
    }
    let digest = SighashCache::new(&unsigned.unsigned_tx).p2wpkh_signature_hash(
        0,
        &coin.script_pubkey,
        coin.value,
        EcdsaSighashType::All,
    )?;
    Secp256k1::verification_only().verify_ecdsa(
        &Message::from(digest),
        &signature.signature,
        &key.inner,
    )?;
    println!("PASS valid signature for the fixture and unchanged review");
    Ok(())
}
