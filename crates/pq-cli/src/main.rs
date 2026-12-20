// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.
//
// pq-cli: drive a live `pq-node` dev chain over JSON-RPC. Holds keys and talks
// RPC; all SCALE/extrinsic assembly is delegated to `pq_runtime::cli_support`.
use clap::{Parser, Subcommand};
use codec::Encode;
use pq_runtime::cli_support as cs;
use pq_runtime::pallet_pq_guard;
use slh_dsa::{
	signature::{Keypair, Signer},
	Shake128s, SigningKey,
};
use sp_core::{crypto::Ss58Codec, sr25519, Pair, H256};
use sp_crypto_hashing::{blake2_128, twox_128};
use sp_runtime::{traits::IdentifyAccount, AccountId32, MultiSigner};
use std::{thread, time::Duration};

const SCHEME: u8 = 1; // SLH-DSA-SHAKE-128s

#[derive(Parser)]
#[command(name = "pq-cli", about = "Live pq-node dev-chain CLI (EXPERIMENTAL, TESTNET-ONLY)")]
struct Cli {
	#[command(subcommand)]
	cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
	/// Run the full end-to-end demo against a running pq-node.
	Demo {
		#[arg(long, default_value = "http://127.0.0.1:9944")]
		url: String,
	},
}

// ---------------------------------------------------------------- RPC helpers

fn rpc(url: &str, method: &str, params: serde_json::Value) -> serde_json::Value {
	let body = serde_json::json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
	let resp: serde_json::Value = ureq::post(url)
		.send_json(body)
		.unwrap_or_else(|e| panic!("rpc {method} transport error: {e}"))
		.into_json()
		.expect("rpc json");
	resp
}

fn rpc_result(url: &str, method: &str, params: serde_json::Value) -> serde_json::Value {
	let r = rpc(url, method, params);
	if let Some(err) = r.get("error") {
		panic!("rpc {method} error: {err}");
	}
	r.get("result").cloned().unwrap_or(serde_json::Value::Null)
}

fn genesis_hash(url: &str) -> H256 {
	let h = rpc_result(url, "chain_getBlockHash", serde_json::json!([0]));
	let s = h.as_str().expect("genesis hash string");
	H256::from_slice(&hex::decode(s.trim_start_matches("0x")).unwrap())
}

fn runtime_version(url: &str) -> (u32, u32) {
	let v = rpc_result(url, "state_getRuntimeVersion", serde_json::json!([]));
	let spec = v["specVersion"].as_u64().expect("specVersion") as u32;
	let tx = v["transactionVersion"].as_u64().expect("transactionVersion") as u32;
	(spec, tx)
}

fn next_nonce(url: &str, who: &AccountId32) -> u32 {
	let ss58 = who.to_ss58check();
	rpc_result(url, "system_accountNextIndex", serde_json::json!([ss58])).as_u64().unwrap_or(0)
		as u32
}

/// Submit a SCALE-encoded extrinsic. Returns Ok(hash) or Err(rpc error message).
fn submit(url: &str, xt: &[u8]) -> Result<String, String> {
	let hexed = format!("0x{}", hex::encode(xt));
	let r = rpc(url, "author_submitExtrinsic", serde_json::json!([hexed]));
	if let Some(err) = r.get("error") {
		let msg = err["message"].as_str().unwrap_or("unknown");
		let data = err.get("data").and_then(|d| d.as_str()).unwrap_or("");
		return Err(format!("{msg} {data}").trim().to_string());
	}
	Ok(r["result"].as_str().unwrap_or("").to_string())
}

/// Free balance (u64) of an account via `state_getStorage(System::Account)` + offset decode.
fn free_balance(url: &str, who: &AccountId32) -> u64 {
	let mut key = Vec::new();
	key.extend(twox_128(b"System"));
	key.extend(twox_128(b"Account"));
	let enc = who.encode();
	key.extend(blake2_128(&enc));
	key.extend(&enc);
	let r =
		rpc_result(url, "state_getStorage", serde_json::json!([format!("0x{}", hex::encode(key))]));
	let Some(s) = r.as_str() else { return 0 };
	let bytes = hex::decode(s.trim_start_matches("0x")).unwrap();
	// AccountInfo: nonce u32, consumers u32, providers u32, sufficients u32 (=16B),
	// then AccountData { free: Balance (u64 here), .. }. free is the next 8 bytes, LE.
	if bytes.len() < 24 {
		return 0;
	}
	let mut f = [0u8; 8];
	f.copy_from_slice(&bytes[16..24]);
	u64::from_le_bytes(f)
}

// ------------------------------------------------------------- key helpers

fn sr25519_from(suri: &str) -> (sr25519::Pair, AccountId32) {
	let pair = sr25519::Pair::from_string(suri, None).expect("valid sr25519 suri");
	let account = MultiSigner::Sr25519(pair.public()).into_account();
	(pair, account)
}

fn slh_from_seed(seed: &[u8; 48]) -> (SigningKey<Shake128s>, Vec<u8>) {
	let sk =
		SigningKey::<Shake128s>::slh_keygen_internal(&seed[0..16], &seed[16..32], &seed[32..48]);
	let pk = sk.verifying_key().to_bytes().as_slice().to_vec();
	(sk, pk)
}
fn slh_sign(sk: &SigningKey<Shake128s>, msg: &[u8]) -> Vec<u8> {
	sk.sign(msg).to_bytes().as_slice().to_vec()
}

fn wait_block() {
	thread::sleep(Duration::from_millis(2500));
}

// --------------------------------------------------------------------- demo

fn run_demo(url: &str) {
	let line = "────────────────────────────────────────────────────────";
	println!(
		"\n{line}\n pq-cli live demo against {url}\n EXPERIMENTAL, UNAUDITED, TESTNET-ONLY\n{line}"
	);

	let genesis = genesis_hash(url);
	let (spec, txv) = runtime_version(url);
	println!("genesis {:?}  specVersion {spec}  txVersion {txv}", genesis);

	let (alice, alice_acc) = sr25519_from("//Alice");
	let (user, user_acc) = sr25519_from("//PqUser");
	println!("Alice {}", alice_acc.to_ss58check());
	println!("user  {}", user_acc.to_ss58check());

	// [1] Fund the fresh user account from Alice (classic, signed by Alice).
	let fund = 1_000_000_000_000u64;
	let call = cs::balances_transfer(user_acc.clone(), fund);
	let nonce = next_nonce(url, &alice_acc);
	let payload = cs::classic_payload(&call, nonce, spec, txv, genesis);
	let sig = alice.sign(&payload).0;
	let xt = cs::assemble_signed_tx(call, alice_acc.clone(), sig, nonce);
	submit(url, &xt).expect("fund submit");
	wait_block();
	println!("\n[1] funded user with {fund}; user balance now {}", free_balance(url, &user_acc));

	// [2] attach an SLH-DSA key to the user (classic, signed by user).
	let (sk, pk) = slh_from_seed(&[7u8; 48]);
	let pop =
		slh_sign(&sk, &pallet_pq_guard::attach_pop_message(&genesis.0, user_acc.as_ref(), &pk));
	let call = cs::pq_attach(SCHEME, pk.clone(), pop);
	let nonce = next_nonce(url, &user_acc);
	let payload = cs::classic_payload(&call, nonce, spec, txv, genesis);
	let xt = cs::assemble_signed_tx(call, user_acc.clone(), user.sign(&payload).0, nonce);
	submit(url, &xt).expect("attach submit");
	wait_block();
	println!("[2] attach: bound SLH-DSA key to user (mode = Attached)");

	// [3] set_mode(PqOnly) (classic, signed by user — still allowed while Attached).
	let call = cs::pq_set_mode(true);
	let nonce = next_nonce(url, &user_acc);
	let payload = cs::classic_payload(&call, nonce, spec, txv, genesis);
	let xt = cs::assemble_signed_tx(call, user_acc.clone(), user.sign(&payload).0, nonce);
	submit(url, &xt).expect("set_mode submit");
	wait_block();
	println!("[3] set_mode(PqOnly): classic signing now disabled for user");

	// [4] a classic transfer from the (now PqOnly) user must be REJECTED.
	let dest = sr25519_from("//Dest").1;
	let call = cs::balances_transfer(dest.clone(), 100);
	let nonce = next_nonce(url, &user_acc);
	let payload = cs::classic_payload(&call, nonce, spec, txv, genesis);
	let xt = cs::assemble_signed_tx(call, user_acc.clone(), user.sign(&payload).0, nonce);
	match submit(url, &xt) {
		Err(e) => println!("[4] classic transfer → REJECTED by node ✔  ({e})"),
		Ok(h) => panic!("[4] classic transfer unexpectedly accepted: {h}"),
	}

	// [5] a PQ-signed general transaction from the user is ACCEPTED.
	let before = free_balance(url, &dest);
	let call = cs::balances_transfer(dest.clone(), 200);
	let nonce = next_nonce(url, &user_acc);
	let msg = cs::pq_tx_message(&call, SCHEME, nonce, spec, txv, genesis);
	let sig = slh_sign(&sk, &msg);
	let xt = cs::assemble_pq_tx(call, user_acc.clone(), SCHEME, None, sig, nonce);
	submit(url, &xt).expect("pq transfer submit");
	wait_block();
	let after = free_balance(url, &dest);
	assert_eq!(after, before + 200, "dest balance should rise by 200");
	println!("[5] PQ general-tx transfer → ACCEPTED ✔  (dest {before} → {after})");

	// [6] a pure-PQ account (no curve key): fund it, then it pays via PQ.
	let (psk, ppk) = slh_from_seed(&[9u8; 48]);
	let pure = AccountId32::new(pallet_pq_guard::derive_pure_pq_account(&ppk));
	println!("[6] pure-PQ account {} (id = blake2(domain||pk))", pure.to_ss58check());
	let call = cs::balances_transfer(pure.clone(), fund);
	let nonce = next_nonce(url, &alice_acc);
	let payload = cs::classic_payload(&call, nonce, spec, txv, genesis);
	let xt = cs::assemble_signed_tx(call, alice_acc.clone(), alice.sign(&payload).0, nonce);
	submit(url, &xt).expect("fund pure submit");
	wait_block();
	let d2 = sr25519_from("//Dest2").1;
	let before = free_balance(url, &d2);
	let call = cs::balances_transfer(d2.clone(), 300);
	let nonce = next_nonce(url, &pure);
	let msg = cs::pq_tx_message(&call, SCHEME, nonce, spec, txv, genesis);
	let sig = slh_sign(&psk, &msg);
	let xt = cs::assemble_pq_tx(call, pure.clone(), SCHEME, Some(ppk), sig, nonce);
	submit(url, &xt).expect("pure pq transfer submit");
	wait_block();
	let after = free_balance(url, &d2);
	assert_eq!(after, before + 300, "pure-PQ transfer should move 300");
	println!("    pure-PQ transfer → ACCEPTED ✔  (dest2 {before} → {after})");

	println!("\n{line}\n All steps passed against a LIVE chain.\n{line}\n");
}

fn main() {
	match Cli::parse().cmd {
		Cmd::Demo { url } => run_demo(&url),
	}
}
