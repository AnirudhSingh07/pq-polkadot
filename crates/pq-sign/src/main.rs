// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.
//
// pq-sign: minimal SLH-DSA-SHAKE-128s keygen / address / signing CLI for
// pq-polkadot. Raw 48-byte seed only for now; a BIP39 hard-derivation path is an
// open question for RFC 165 (see README / DECISIONS.md).
//
// Message formats mirror `pallet-pq-guard` exactly (kept in sync by hand):
//   attach PoP : b"pq-attach:v0" || genesis || who || public
//   tx message : pq_message(scheme, genesis, inherited_encoded || nonce_encoded)
//   pure addr  : blake2_256(b"pq:slh-dsa-shake-128s:v0" || public)
use clap::{Parser, Subcommand};
use codec::Encode;
use slh_dsa::{
	signature::{Keypair, Signer},
	Shake128s, SigningKey,
};
use sp_pq_verify::{blake2_256, pq_message, SlhDsaShake128s};

const SCHEME: u8 = SlhDsaShake128s::SCHEME_ID;
const PURE_PQ_ACCOUNT_DOMAIN: &[u8] = b"pq:slh-dsa-shake-128s:v0";
const PQ_ATTACH_DOMAIN: &[u8] = b"pq-attach:v0";

#[derive(Parser)]
#[command(
	name = "pq-sign",
	about = "SLH-DSA-SHAKE-128s keygen/sign/address (EXPERIMENTAL, TESTNET-ONLY)"
)]
struct Cli {
	#[command(subcommand)]
	cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
	/// Derive the keypair from a 48-byte hex seed and print pk/sk (hex).
	Keygen {
		#[arg(long)]
		seed: String,
	},
	/// Print the pure-PQ account id (32-byte blake2 of the public key).
	Address {
		#[arg(long)]
		seed: String,
	},
	/// Sign the attach proof-of-possession.
	SignAttach {
		#[arg(long)]
		seed: String,
		#[arg(long)]
		genesis: String,
		/// 32-byte hex account id of the (curve) account doing the attach.
		#[arg(long)]
		who: String,
	},
	/// Sign a transaction's PQ authorization message.
	SignTx {
		#[arg(long)]
		seed: String,
		#[arg(long)]
		genesis: String,
		/// Hex of the inherited implication encoding = `(ext_version, call).encode()`.
		#[arg(long)]
		payload: String,
		/// Account nonce (SCALE-encoded as u32, matching frame_system default).
		#[arg(long, default_value_t = 0)]
		nonce: u32,
	},
}

fn seed48(s: &str) -> [u8; 48] {
	let v = hex::decode(s.trim_start_matches("0x")).expect("valid hex seed");
	assert_eq!(v.len(), 48, "seed must be 48 bytes (96 hex chars)");
	let mut out = [0u8; 48];
	out.copy_from_slice(&v);
	out
}

fn hex32(s: &str, what: &str) -> [u8; 32] {
	let v = hex::decode(s.trim_start_matches("0x")).unwrap_or_else(|_| panic!("valid hex {what}"));
	assert_eq!(v.len(), 32, "{what} must be 32 bytes");
	let mut out = [0u8; 32];
	out.copy_from_slice(&v);
	out
}

fn keypair(seed: &[u8; 48]) -> (SigningKey<Shake128s>, [u8; 32]) {
	let sk =
		SigningKey::<Shake128s>::slh_keygen_internal(&seed[0..16], &seed[16..32], &seed[32..48]);
	let mut pk = [0u8; 32];
	pk.copy_from_slice(sk.verifying_key().to_bytes().as_slice());
	(sk, pk)
}

fn sign(sk: &SigningKey<Shake128s>, msg: &[u8]) -> Vec<u8> {
	sk.sign(msg).to_bytes().as_slice().to_vec()
}

fn main() {
	let cli = Cli::parse();
	match cli.cmd {
		Cmd::Keygen { seed } => {
			let s = seed48(&seed);
			let (sk, pk) = keypair(&s);
			println!("scheme: {SCHEME} (SLH-DSA-SHAKE-128s)");
			println!("public: 0x{}", hex::encode(pk));
			println!("secret: 0x{}", hex::encode(sk.to_bytes().as_slice()));
		}
		Cmd::Address { seed } => {
			let s = seed48(&seed);
			let (_sk, pk) = keypair(&s);
			let mut data = Vec::from(PURE_PQ_ACCOUNT_DOMAIN);
			data.extend_from_slice(&pk);
			let account = blake2_256(&data);
			println!("account (pure PQ, 32-byte): 0x{}", hex::encode(account));
			println!("(SS58 encoding is a follow-up; raw AccountId32 shown above)");
		}
		Cmd::SignAttach { seed, genesis, who } => {
			let s = seed48(&seed);
			let g = hex32(&genesis, "genesis");
			let w = hex32(&who, "who");
			let (sk, pk) = keypair(&s);
			let mut msg = Vec::from(PQ_ATTACH_DOMAIN);
			msg.extend_from_slice(&g);
			msg.extend_from_slice(&w);
			msg.extend_from_slice(&pk);
			println!("pop_sig: 0x{}", hex::encode(sign(&sk, &msg)));
		}
		Cmd::SignTx { seed, genesis, payload, nonce } => {
			let s = seed48(&seed);
			let g = hex32(&genesis, "genesis");
			let core = hex::decode(payload.trim_start_matches("0x")).expect("valid hex payload");
			let mut full = core;
			full.extend_from_slice(&nonce.encode());
			let msg = pq_message(SCHEME, &g, &full);
			println!("signature: 0x{}", hex::encode(sign(&sk_of(&s), &msg)));
		}
	}
}

fn sk_of(seed: &[u8; 48]) -> SigningKey<Shake128s> {
	keypair(seed).0
}
