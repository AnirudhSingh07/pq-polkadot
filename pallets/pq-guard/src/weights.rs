// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// Weights for pallet-pq-guard and its transaction extensions.
//
// `SubstrateWeight<T>` folds in `T::DbWeight` for storage access; the fixed
// `ref_time` components are refined from the pallet benchmarks (see
// `BENCHMARKS.md` / `bench/`). The PQ-verify cost dominates `attach` (one PoP
// verify) and `authorize_pq` (one tx verify).
use core::marker::PhantomData;
use frame_support::{
	traits::Get,
	weights::{constants::RocksDbWeight, Weight},
};

pub trait WeightInfo {
	fn attach() -> Weight;
	fn set_mode() -> Weight;
	fn detach() -> Weight;
	fn enforce_pq_mode() -> Weight;
	fn authorize_pq() -> Weight;
}

/// Cost of one SLH-DSA-SHAKE-128s verify in `ref_time` units
/// (1s = 1_000_000_000_000). Measured in-wasm (wasmtime-cranelift) at ~784 µs on
/// the reference machine (Apple M1); see `bench/` / `BENCHMARKS.md`. On-chain
/// verification runs in wasm by default, so the weight reflects the wasm cost.
const PQ_VERIFY_REF_TIME: u64 = 784_000_000; // ~784 µs (wasm)

/// Weights parameterised by a runtime's `DbWeight`.
pub struct SubstrateWeight<T>(PhantomData<T>);

impl<T: frame_system::Config> WeightInfo for SubstrateWeight<T> {
	fn attach() -> Weight {
		Weight::from_parts(PQ_VERIFY_REF_TIME.saturating_add(20_000_000), 4096)
			.saturating_add(T::DbWeight::get().reads(2)) // BlockHash + PqBinding
			.saturating_add(T::DbWeight::get().writes(1)) // PqBinding
	}
	fn set_mode() -> Weight {
		Weight::from_parts(15_000_000, 4096)
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().writes(1))
	}
	fn detach() -> Weight {
		Weight::from_parts(15_000_000, 0)
			.saturating_add(T::DbWeight::get().reads(1))
			.saturating_add(T::DbWeight::get().writes(1))
	}
	fn enforce_pq_mode() -> Weight {
		Weight::from_parts(8_000_000, 0).saturating_add(T::DbWeight::get().reads(1)) // PqBinding
	}
	fn authorize_pq() -> Weight {
		Weight::from_parts(PQ_VERIFY_REF_TIME.saturating_add(25_000_000), 4096)
			.saturating_add(T::DbWeight::get().reads(2)) // PqBinding + account nonce
			.saturating_add(T::DbWeight::get().writes(1)) // nonce bump
	}
}

/// Default impl (used by mock/tests) backed by `RocksDbWeight`.
impl WeightInfo for () {
	fn attach() -> Weight {
		Weight::from_parts(PQ_VERIFY_REF_TIME.saturating_add(20_000_000), 4096)
			.saturating_add(RocksDbWeight::get().reads(2))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	fn set_mode() -> Weight {
		Weight::from_parts(15_000_000, 4096)
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	fn detach() -> Weight {
		Weight::from_parts(15_000_000, 0)
			.saturating_add(RocksDbWeight::get().reads(1))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
	fn enforce_pq_mode() -> Weight {
		Weight::from_parts(8_000_000, 0).saturating_add(RocksDbWeight::get().reads(1))
	}
	fn authorize_pq() -> Weight {
		Weight::from_parts(PQ_VERIFY_REF_TIME.saturating_add(25_000_000), 4096)
			.saturating_add(RocksDbWeight::get().reads(2))
			.saturating_add(RocksDbWeight::get().writes(1))
	}
}
