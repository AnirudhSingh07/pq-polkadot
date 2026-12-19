// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// Weights for pallet-pq-guard and the `PqAuthorize` transaction extension.
//
// These are **indicative** (derived on the mock runtime / from measured verify
// cost + logical storage reads), NOT produced by `frame-omni-bencher` against a
// benchmarking runtime wasm. See BENCHMARKS.md.
//
// proof_size is the real storage footprint, not a placeholder:
//  * `PqBindingInfo` max-encoded-len ≈ 76 B (scheme 1 + public ≤66 + mode 1 +
//    since ≤8); we add a conservative trie-node allowance per accessed item.
//  * `genesis_hash()` reads `frame_system::BlockHash(0)` (an `H256`, 32 B).
use core::marker::PhantomData;
use frame_support::{
	traits::Get,
	weights::{constants::RocksDbWeight, Weight},
};

pub trait WeightInfo {
	fn attach() -> Weight;
	fn set_mode() -> Weight;
	fn detach() -> Weight;
	/// Classic-signed passthrough cost: one `PqBinding` read (the `PqOnly` check).
	fn enforce_pq_mode() -> Weight;
	/// General-transaction authorization: one PQ verify + `PqBinding` + genesis read.
	fn pq_authorize() -> Weight;
}

/// Cost of one SLH-DSA-SHAKE-128s verify in `ref_time` units
/// (1s = 1_000_000_000_000). Measured in-wasm (wasmtime-cranelift) at ~784 µs on
/// the reference machine (Apple M1); see `bench/` / `BENCHMARKS.md`.
const PQ_VERIFY_REF_TIME: u64 = 784_000_000; // ~784 µs (wasm)

/// Trie-node allowance added per accessed storage item on top of the logical
/// value size (conservative; a real PoV measurement would refine this).
const TRIE_OVERHEAD: u64 = 128;
/// Logical read size of one `PqBinding` entry (value max-encoded-len + overhead).
const PQ_BINDING_PROOF: u64 = 76 + TRIE_OVERHEAD;
/// Logical read size of `frame_system::BlockHash(0)` (an `H256`).
const GENESIS_PROOF: u64 = 32 + TRIE_OVERHEAD;

pub struct SubstrateWeight<T>(PhantomData<T>);

impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
	fn attach() -> Weight {
		// Reads: BlockHash(0) (genesis) + PqBinding (contains_key). Writes: PqBinding.
		Weight::from_parts(
			PQ_VERIFY_REF_TIME.saturating_add(20_000_000),
			GENESIS_PROOF + PQ_BINDING_PROOF,
		)
		.saturating_add(T::DbWeight::get().reads(2))
		.saturating_add(T::DbWeight::get().writes(1))
	}
	fn set_mode() -> Weight {
		Weight::from_parts(15_000_000, PQ_BINDING_PROOF)
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().writes(1))
	}
	fn detach() -> Weight {
		Weight::from_parts(15_000_000, PQ_BINDING_PROOF)
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().writes(1))
	}
	fn enforce_pq_mode() -> Weight {
		Weight::from_parts(8_000_000, PQ_BINDING_PROOF).saturating_add(T::DbWeight::get().reads(1))
	}
	fn pq_authorize() -> Weight {
		// Reads: PqBinding + BlockHash(0). No writes (nonce bump is CheckNonce's).
		Weight::from_parts(
			PQ_VERIFY_REF_TIME.saturating_add(25_000_000),
			PQ_BINDING_PROOF + GENESIS_PROOF,
		)
		.saturating_add(T::DbWeight::get().reads(2))
	}
}

/// Default impl (mock/tests) backed by `RocksDbWeight`.
impl WeightInfo for () {
	fn attach() -> Weight {
		Weight::from_parts(
			PQ_VERIFY_REF_TIME.saturating_add(20_000_000),
			GENESIS_PROOF + PQ_BINDING_PROOF,
		)
		.saturating_add(RocksDbWeight::get().reads(2))
		.saturating_add(RocksDbWeight::get().writes(1))
	}
	fn set_mode() -> Weight {
		Weight::from_parts(15_000_000, PQ_BINDING_PROOF)
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	fn detach() -> Weight {
		Weight::from_parts(15_000_000, PQ_BINDING_PROOF)
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	fn enforce_pq_mode() -> Weight {
		Weight::from_parts(8_000_000, PQ_BINDING_PROOF)
			.saturating_add(RocksDbWeight::get().reads(1))
	}
	fn pq_authorize() -> Weight {
		Weight::from_parts(
			PQ_VERIFY_REF_TIME.saturating_add(25_000_000),
			PQ_BINDING_PROOF + GENESIS_PROOF,
		)
		.saturating_add(RocksDbWeight::get().reads(2))
	}
}
