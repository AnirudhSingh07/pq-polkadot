// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY. Do not use with real funds or keys.
//
// A minimal (solochain) FRAME runtime that embeds `pallet-pq-guard` in a real
// transaction-extension pipeline with `PqAuthorize` placed FIRST, ahead of
// CheckNonce / CheckEra / CheckGenesis / ChargeTransactionPayment (see
// DECISIONS.md D7). It also includes `pallet-proxy` so the proxy bypass
// (BYPASS.md) can be exercised, and `pallet-sudo` (dev only).
//
// Built on the polkadot-sdk minimal-template pattern (stable2026-12). No
// consensus pallet is configured; it is intended to be run by
// `polkadot-omni-node --dev` (manual/instant seal).
#![cfg_attr(not(feature = "std"), no_std)]

// Make the WASM binary available.
#[cfg(feature = "std")]
include!(concat!(env!("OUT_DIR"), "/wasm_binary.rs"));

extern crate alloc;

use alloc::vec::Vec;
use pallet_transaction_payment::{FeeDetails, RuntimeDispatchInfo};
use polkadot_sdk::{
	polkadot_sdk_frame::{
		self as frame,
		deps::sp_genesis_builder,
		runtime::{apis, prelude::*},
	},
	*,
};

pub use pallet_pq_guard;
use pallet_pq_guard::extensions::PqAuthorize;

/// Provides getters for genesis configuration presets.
pub mod genesis_config_presets {
	use super::*;
	use crate::{
		interface::Balance, sp_keyring::Sr25519Keyring, BalancesConfig, RuntimeGenesisConfig,
		SudoConfig,
	};

	use alloc::{vec, vec::Vec};
	use serde_json::Value;

	/// Returns a development genesis config preset.
	pub fn development_config_genesis() -> Value {
		// Large endowment: `WeightToFee = IdentityFee` means fees track the (large)
		// ref_time weight, so dev accounts need plenty of headroom to pay them.
		let endowment: Balance = 1_000_000_000_000_000_000;
		frame_support::build_struct_json_patch!(RuntimeGenesisConfig {
			balances: BalancesConfig {
				balances: Sr25519Keyring::iter()
					.map(|a| (a.to_account_id(), endowment))
					.collect::<Vec<_>>(),
			},
			sudo: SudoConfig { key: Some(Sr25519Keyring::Alice.to_account_id()) },
		})
	}

	/// Get the set of the available genesis config presets.
	pub fn get_preset(id: &PresetId) -> Option<Vec<u8>> {
		let patch = match id.as_ref() {
			sp_genesis_builder::DEV_RUNTIME_PRESET => development_config_genesis(),
			_ => return None,
		};
		Some(
			serde_json::to_string(&patch)
				.expect("serialization to json is expected to work. qed.")
				.into_bytes(),
		)
	}

	/// List of supported presets.
	pub fn preset_names() -> Vec<PresetId> {
		vec![PresetId::from(sp_genesis_builder::DEV_RUNTIME_PRESET)]
	}
}

/// The runtime version.
#[runtime_version]
pub const VERSION: RuntimeVersion = RuntimeVersion {
	spec_name: alloc::borrow::Cow::Borrowed("pq-runtime"),
	impl_name: alloc::borrow::Cow::Borrowed("pq-runtime"),
	authoring_version: 1,
	spec_version: 0,
	impl_version: 1,
	apis: RUNTIME_API_VERSIONS,
	transaction_version: 1,
	system_version: 1,
};

/// The transaction extensions that are added to the runtime. `PqAuthorize` is
/// FIRST, so its post-quantum signature commits to the call plus the explicit
/// and implicit data of every following extension (nonce, era, genesis, tip).
pub type TxExtension = (
	// Post-quantum: enforces the one-way PQ-only switch AND authorizes general
	// transactions with an SLH-DSA signature. MUST stay first.
	PqAuthorize<Runtime>,
	// Checks that the sender is not the zero address.
	frame_system::CheckNonZeroSender<Runtime>,
	// Checks that the runtime version is correct.
	frame_system::CheckSpecVersion<Runtime>,
	// Checks that the transaction version is correct.
	frame_system::CheckTxVersion<Runtime>,
	// Checks that the genesis hash is correct.
	frame_system::CheckGenesis<Runtime>,
	// Checks that the era is valid.
	frame_system::CheckEra<Runtime>,
	// Checks that the nonce is valid.
	frame_system::CheckNonce<Runtime>,
	// Checks that the weight is valid.
	frame_system::CheckWeight<Runtime>,
	// Charges transaction fees.
	pallet_transaction_payment::ChargeTransactionPayment<Runtime>,
	// Reclaims unused weight. Must be last.
	frame_system::WeightReclaim<Runtime>,
);

// Composes the runtime by adding all the used pallets and deriving necessary types.
#[frame_construct_runtime]
mod runtime {
	/// The main runtime type.
	#[runtime::runtime]
	#[runtime::derive(
		RuntimeCall,
		RuntimeEvent,
		RuntimeError,
		RuntimeOrigin,
		RuntimeFreezeReason,
		RuntimeHoldReason,
		RuntimeSlashReason,
		RuntimeLockId,
		RuntimeTask,
		RuntimeViewFunction
	)]
	pub struct Runtime;

	/// Mandatory system pallet.
	#[runtime::pallet_index(0)]
	pub type System = frame_system::Pallet<Runtime>;

	/// Onchain time.
	#[runtime::pallet_index(1)]
	pub type Timestamp = pallet_timestamp::Pallet<Runtime>;

	/// Balances.
	#[runtime::pallet_index(2)]
	pub type Balances = pallet_balances::Pallet<Runtime>;

	/// Privileged dev functions (dev only).
	#[runtime::pallet_index(3)]
	pub type Sudo = pallet_sudo::Pallet<Runtime>;

	/// Transaction fees.
	#[runtime::pallet_index(4)]
	pub type TransactionPayment = pallet_transaction_payment::Pallet<Runtime>;

	/// Proxy accounts (used to exercise the proxy bypass; see BYPASS.md).
	#[runtime::pallet_index(5)]
	pub type Proxy = pallet_proxy::Pallet<Runtime>;

	/// Post-quantum account binding + PQ-only switch.
	#[runtime::pallet_index(6)]
	pub type PqGuard = pallet_pq_guard::Pallet<Runtime>;
}

parameter_types! {
	pub const Version: RuntimeVersion = VERSION;
}

/// Implements the types required for the system pallet.
#[derive_impl(frame_system::config_preludes::SolochainDefaultConfig)]
impl frame_system::Config for Runtime {
	type Block = Block;
	type Version = Version;
	type AccountData = pallet_balances::AccountData<<Runtime as pallet_balances::Config>::Balance>;
}

// Balances.
#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Runtime {
	type AccountStore = System;
}

// Sudo (dev only).
#[derive_impl(pallet_sudo::config_preludes::TestDefaultConfig)]
impl pallet_sudo::Config for Runtime {}

// Timestamp.
#[derive_impl(pallet_timestamp::config_preludes::TestDefaultConfig)]
impl pallet_timestamp::Config for Runtime {}

// Transaction payment.
#[derive_impl(pallet_transaction_payment::config_preludes::TestDefaultConfig)]
impl pallet_transaction_payment::Config for Runtime {
	type OnChargeTransaction = pallet_transaction_payment::FungibleAdapter<Balances, ()>;
	// Fee = weight (so PQ-verify weight shows up as fee in the demo).
	type WeightToFee = weights::IdentityFee<<Self as pallet_balances::Config>::Balance>;
	type LengthToFee = FixedFee<1, <Self as pallet_balances::Config>::Balance>;
}

/// Proxy call-filter kinds.
#[derive(
	Copy,
	Clone,
	Eq,
	PartialEq,
	Ord,
	PartialOrd,
	codec::Encode,
	codec::Decode,
	codec::DecodeWithMemTracking,
	codec::MaxEncodedLen,
	scale_info::TypeInfo,
	Debug,
)]
pub enum ProxyType {
	/// Any call.
	Any,
	/// Everything except balance transfers.
	NonTransfer,
}

impl Default for ProxyType {
	fn default() -> Self {
		Self::Any
	}
}

impl frame_support::traits::InstanceFilter<RuntimeCall> for ProxyType {
	fn filter(&self, c: &RuntimeCall) -> bool {
		match self {
			ProxyType::Any => true,
			ProxyType::NonTransfer => !matches!(c, RuntimeCall::Balances(..)),
		}
	}
	fn is_superset(&self, o: &Self) -> bool {
		match (self, o) {
			(ProxyType::Any, _) => true,
			(_, ProxyType::Any) => false,
			(x, y) => x == y,
		}
	}
}

parameter_types! {
	pub const ProxyDepositBase: <Runtime as pallet_balances::Config>::Balance = 1;
	pub const ProxyDepositFactor: <Runtime as pallet_balances::Config>::Balance = 1;
	pub const AnnouncementDepositBase: <Runtime as pallet_balances::Config>::Balance = 1;
	pub const AnnouncementDepositFactor: <Runtime as pallet_balances::Config>::Balance = 1;
}

impl pallet_proxy::Config for Runtime {
	type RuntimeEvent = RuntimeEvent;
	type RuntimeCall = RuntimeCall;
	type Currency = Balances;
	type ProxyType = ProxyType;
	type ProxyDepositBase = ProxyDepositBase;
	type ProxyDepositFactor = ProxyDepositFactor;
	type MaxProxies = frame_support::traits::ConstU32<32>;
	type WeightInfo = ();
	type CallHasher = <Runtime as frame_system::Config>::Hashing;
	type MaxPending = frame_support::traits::ConstU32<32>;
	type AnnouncementDepositBase = AnnouncementDepositBase;
	type AnnouncementDepositFactor = AnnouncementDepositFactor;
	type BlockNumberProvider = System;
}

/// Enumerate an account's proxy delegates from `pallet-proxy`, so pallet-pq-guard
/// can close the proxy bypass when entering PqOnly/Hybrid (see BYPASS.md).
pub struct ProxyDelegates;
impl pallet_pq_guard::DelegateProvider<interface::AccountId> for ProxyDelegates {
	fn delegates(who: &interface::AccountId) -> Vec<interface::AccountId> {
		pallet_proxy::Proxies::<Runtime>::get(who).0.into_iter().map(|p| p.delegate).collect()
	}
}

// pallet-pq-guard.
impl pallet_pq_guard::Config for Runtime {
	type WeightInfo = pallet_pq_guard::weights::SubstrateWeight<Runtime>;
	type Delegates = ProxyDelegates;
}

pub type Block = frame::runtime::types_common::BlockOf<Runtime, TxExtension>;
type Header = HeaderFor<Runtime>;

/// The concrete unchecked extrinsic type (address = `MultiAddress`, signature =
/// `MultiSignature`, extensions = [`TxExtension`]). Exposed so an off-chain CLI
/// can assemble classic (signed) and general (PQ) transactions with the exact
/// types the runtime decodes.
pub type UncheckedExtrinsic = <Block as frame::traits::Block>::Extrinsic;

type RuntimeExecutive =
	Executive<Runtime, Block, frame_system::ChainContext<Runtime>, Runtime, AllPalletsWithSystem>;

#[cfg(feature = "runtime-benchmarks")]
mod benches {
	use super::*;
	frame_benchmarking::define_benchmarks!(
		[frame_system, SystemBench::<Runtime>]
		[frame_system_extensions, SystemExtensionsBench::<Runtime>]
		[pallet_balances, Balances]
		[pallet_timestamp, Timestamp]
		[pallet_sudo, Sudo]
		[pallet_proxy, Proxy]
		[pallet_pq_guard, PqGuard]
	);
}

impl_runtime_apis! {
	impl apis::Core<Block> for Runtime {
		fn version() -> RuntimeVersion {
			VERSION
		}

		fn execute_block(block: <Block as frame::traits::Block>::LazyBlock) {
			RuntimeExecutive::execute_block(block)
		}

		fn initialize_block(header: &Header) -> ExtrinsicInclusionMode {
			RuntimeExecutive::initialize_block(header)
		}
	}
	impl apis::Metadata<Block> for Runtime {
		fn metadata() -> OpaqueMetadata {
			OpaqueMetadata::new(Runtime::metadata().into())
		}

		fn metadata_at_version(version: u32) -> Option<OpaqueMetadata> {
			Runtime::metadata_at_version(version)
		}

		fn metadata_versions() -> Vec<u32> {
			Runtime::metadata_versions()
		}
	}

	impl apis::BlockBuilder<Block> for Runtime {
		fn apply_extrinsic(extrinsic: ExtrinsicFor<Runtime>) -> ApplyExtrinsicResult {
			RuntimeExecutive::apply_extrinsic(extrinsic)
		}

		fn finalize_block() -> HeaderFor<Runtime> {
			RuntimeExecutive::finalize_block()
		}

		fn inherent_extrinsics(data: InherentData) -> Vec<ExtrinsicFor<Runtime>> {
			data.create_extrinsics()
		}

		fn check_inherents(
			block: <Block as frame::traits::Block>::LazyBlock,
			data: InherentData,
		) -> CheckInherentsResult {
			data.check_extrinsics(&block)
		}
	}

	impl apis::TaggedTransactionQueue<Block> for Runtime {
		fn validate_transaction(
			source: TransactionSource,
			tx: ExtrinsicFor<Runtime>,
			block_hash: <Runtime as frame_system::Config>::Hash,
		) -> TransactionValidity {
			RuntimeExecutive::validate_transaction(source, tx, block_hash)
		}
	}

	impl apis::OffchainWorkerApi<Block> for Runtime {
		fn offchain_worker(header: &HeaderFor<Runtime>) {
			RuntimeExecutive::offchain_worker(header)
		}
	}

	// Minimal Aura API so `polkadot-omni-node` (which builds an Aura dev node) can
	// start against this runtime even though it has no `pallet-aura`. Manual-seal
	// dev mode does not use real Aura authorities; it only needs the API to exist.
	impl apis::AuraApi<Block, apis::sr25519::AuthorityId> for Runtime {
		fn slot_duration() -> apis::SlotDuration {
			apis::SlotDuration::from_millis(1000)
		}
		fn authorities() -> Vec<apis::sr25519::AuthorityId> {
			Vec::new()
		}
	}

	impl apis::SessionKeys<Block> for Runtime {
		fn generate_session_keys(_owner: Vec<u8>, _seed: Option<Vec<u8>>) -> apis::OpaqueGeneratedSessionKeys {
			apis::OpaqueGeneratedSessionKeys { keys: Default::default(), proof: Default::default() }
		}

		fn decode_session_keys(
			_encoded: Vec<u8>,
		) -> Option<Vec<(Vec<u8>, apis::KeyTypeId)>> {
			Default::default()
		}
	}

	impl apis::AccountNonceApi<Block, interface::AccountId, interface::Nonce> for Runtime {
		fn account_nonce(account: interface::AccountId) -> interface::Nonce {
			System::account_nonce(account)
		}
	}

	impl pallet_transaction_payment_rpc_runtime_api::TransactionPaymentApi<
		Block,
		interface::Balance,
	> for Runtime {
		fn query_info(uxt: ExtrinsicFor<Runtime>, len: u32) -> RuntimeDispatchInfo<interface::Balance> {
			TransactionPayment::query_info(uxt, len)
		}
		fn query_fee_details(uxt: ExtrinsicFor<Runtime>, len: u32) -> FeeDetails<interface::Balance> {
			TransactionPayment::query_fee_details(uxt, len)
		}
		fn query_weight_to_fee(weight: Weight) -> interface::Balance {
			TransactionPayment::weight_to_fee(weight)
		}
		fn query_length_to_fee(length: u32) -> interface::Balance {
			TransactionPayment::length_to_fee(length)
		}
	}

	impl apis::GenesisBuilder<Block> for Runtime {
		fn build_state(config: Vec<u8>) -> sp_genesis_builder::Result {
			build_state::<RuntimeGenesisConfig>(config)
		}

		fn get_preset(id: &Option<PresetId>) -> Option<Vec<u8>> {
			get_preset::<RuntimeGenesisConfig>(id, self::genesis_config_presets::get_preset)
		}

		fn preset_names() -> Vec<PresetId> {
			self::genesis_config_presets::preset_names()
		}
	}

	#[cfg(feature = "runtime-benchmarks")]
	impl frame_benchmarking::Benchmark<Block> for Runtime {
		fn benchmark_metadata(extra: bool) -> (
			Vec<frame_benchmarking::BenchmarkList>,
			Vec<frame_support::traits::StorageInfo>,
		) {
			use frame_benchmarking::BenchmarkList;
			use frame_support::traits::StorageInfoTrait;
			use frame_system_benchmarking::Pallet as SystemBench;
			use frame_system_benchmarking::extensions::Pallet as SystemExtensionsBench;

			let mut list = Vec::<BenchmarkList>::new();
			list_benchmarks!(list, extra);

			let storage_info = AllPalletsWithSystem::storage_info();
			(list, storage_info)
		}

		#[allow(non_local_definitions)]
		fn dispatch_benchmark(
			config: frame_benchmarking::BenchmarkConfig
		) -> Result<Vec<frame_benchmarking::BenchmarkBatch>, alloc::string::String> {
			use frame_benchmarking::BenchmarkBatch;
			use frame_system_benchmarking::Pallet as SystemBench;
			use frame_system_benchmarking::extensions::Pallet as SystemExtensionsBench;
			use frame_support::traits::{WhitelistedStorageKeys, TrackedStorageKey};

			impl frame_system_benchmarking::Config for Runtime {}

			let whitelist: Vec<TrackedStorageKey> = AllPalletsWithSystem::whitelisted_storage_keys();

			let mut batches = Vec::<BenchmarkBatch>::new();
			let params = (&config, &whitelist);
			add_benchmarks!(params, batches);

			Ok(batches)
		}
	}
}

/// Off-chain helpers (std only) to let a CLI assemble the exact extrinsics this
/// runtime decodes, without reimplementing the 10-extension pipeline. The CLI
/// supplies keys + RPC-fetched values (spec/tx version, genesis, nonce); these
/// helpers do all the SCALE/type assembly. See `crates/pq-cli`.
#[cfg(feature = "std")]
pub mod cli_support {
	use super::*;
	use codec::Encode;
	use pallet_pq_guard::Mode;
	use sp_pq_verify::{blake2_256, pq_message};
	use sp_runtime::{generic::Era, MultiAddress, MultiSignature};

	pub type AccountId = interface::AccountId;
	pub type Hash = interface::Hash;
	pub type Balance = interface::Balance;
	pub type Nonce = interface::Nonce;

	/// Extension version byte for a `General` (V0) transaction's implication.
	const EXT_VERSION: u8 = 0;

	// ---- call builders (so the CLI treats RuntimeCall as opaque) ----

	pub fn balances_transfer(dest: AccountId, value: Balance) -> RuntimeCall {
		RuntimeCall::Balances(pallet_balances::Call::transfer_keep_alive {
			dest: MultiAddress::Id(dest),
			value,
		})
	}
	pub fn pq_attach(scheme: u8, public: Vec<u8>, pop_sig: Vec<u8>) -> RuntimeCall {
		RuntimeCall::PqGuard(pallet_pq_guard::Call::attach {
			scheme,
			public: public.try_into().expect("public key within MaxPublicLen"),
			pop_sig: pop_sig.try_into().expect("pop_sig within MaxSigLen"),
		})
	}
	pub fn pq_set_mode(pq_only: bool) -> RuntimeCall {
		let mode = if pq_only { Mode::PqOnly } else { Mode::Attached };
		RuntimeCall::PqGuard(pallet_pq_guard::Call::set_mode { mode })
	}

	// The 9 extensions AFTER `PqAuthorize`, with concrete values (immortal era).
	type Following = (
		frame_system::CheckNonZeroSender<Runtime>,
		frame_system::CheckSpecVersion<Runtime>,
		frame_system::CheckTxVersion<Runtime>,
		frame_system::CheckGenesis<Runtime>,
		frame_system::CheckEra<Runtime>,
		frame_system::CheckNonce<Runtime>,
		frame_system::CheckWeight<Runtime>,
		pallet_transaction_payment::ChargeTransactionPayment<Runtime>,
		frame_system::WeightReclaim<Runtime>,
	);
	fn following(nonce: Nonce) -> Following {
		(
			frame_system::CheckNonZeroSender::new(),
			frame_system::CheckSpecVersion::new(),
			frame_system::CheckTxVersion::new(),
			frame_system::CheckGenesis::new(),
			frame_system::CheckEra::from(Era::Immortal),
			frame_system::CheckNonce::from(nonce),
			frame_system::CheckWeight::new(),
			pallet_transaction_payment::ChargeTransactionPayment::from(0),
			frame_system::WeightReclaim::new(),
		)
	}
	// Implicit (additional-signed) bytes for the 9 following extensions, immortal
	// era (its implicit is the genesis hash). Units contribute nothing.
	fn following_implicit(spec: u32, tx: u32, genesis: Hash) -> Vec<u8> {
		((), spec, tx, genesis, genesis, (), (), (), ()).encode()
	}

	/// The message an attached/pure PQ key signs for a `General` transaction:
	/// `pq_message(scheme, genesis, inherited_implication)`.
	pub fn pq_tx_message(
		call: &RuntimeCall,
		scheme: u8,
		nonce: Nonce,
		spec: u32,
		tx: u32,
		genesis: Hash,
	) -> Vec<u8> {
		let mut implication = (EXT_VERSION, call).encode();
		implication.extend(following(nonce).encode());
		implication.extend(following_implicit(spec, tx, genesis));
		pq_message(scheme, &genesis.0, &implication).to_vec()
	}

	/// Assemble a `General` (PQ-authorized) transaction, SCALE-encoded with the
	/// length prefix, ready for `author_submitExtrinsic`.
	pub fn assemble_pq_tx(
		call: RuntimeCall,
		account: AccountId,
		scheme: u8,
		public: Option<Vec<u8>>,
		signature: Vec<u8>,
		nonce: Nonce,
	) -> Vec<u8> {
		let public = public.map(|p| p.try_into().expect("public within bound"));
		let sig = signature.try_into().expect("signature within bound");
		let pq = PqAuthorize::<Runtime>::authorize(account, scheme, public, sig);
		let (a, b, c, d, e, f, g, h, i) = following(nonce);
		let tx_ext: TxExtension = (pq, a, b, c, d, e, f, g, h, i);
		UncheckedExtrinsic::new_transaction(call, tx_ext).encode()
	}

	/// The classic `SignedPayload` bytes an sr25519 key signs (blake2-hashed if
	/// over 256 bytes, exactly as `SignedPayload::using_encoded`).
	pub fn classic_payload(
		call: &RuntimeCall,
		nonce: Nonce,
		spec: u32,
		tx: u32,
		genesis: Hash,
	) -> Vec<u8> {
		let (a, b, c, d, e, f, g, h, i) = following(nonce);
		let tx_ext: TxExtension = (PqAuthorize::disabled(), a, b, c, d, e, f, g, h, i);
		let implicit_bytes = {
			let mut v = Vec::new();
			v.extend(().encode()); // PqAuthorize implicit
			v.extend(following_implicit(spec, tx, genesis));
			v
		};
		let mut raw = (call, &tx_ext).encode();
		raw.extend(implicit_bytes);
		if raw.len() > 256 {
			blake2_256(&raw).to_vec()
		} else {
			raw
		}
	}

	/// Assemble a classic (sr25519-signed) transaction, SCALE-encoded.
	pub fn assemble_signed_tx(
		call: RuntimeCall,
		signer: AccountId,
		sr25519_sig: [u8; 64],
		nonce: Nonce,
	) -> Vec<u8> {
		let (a, b, c, d, e, f, g, h, i) = following(nonce);
		let tx_ext: TxExtension = (PqAuthorize::disabled(), a, b, c, d, e, f, g, h, i);
		let sig = MultiSignature::Sr25519(sp_core::sr25519::Signature::from(sr25519_sig));
		UncheckedExtrinsic::new_signed(call, MultiAddress::Id(signer), sig, tx_ext).encode()
	}
}

/// Re-exports that node-side code needs.
pub mod interface {
	use super::Runtime;
	use polkadot_sdk::{polkadot_sdk_frame as frame, *};

	pub type Block = super::Block;
	pub use frame::runtime::types_common::OpaqueBlock;
	pub type AccountId = <Runtime as frame_system::Config>::AccountId;
	pub type Nonce = <Runtime as frame_system::Config>::Nonce;
	pub type Hash = <Runtime as frame_system::Config>::Hash;
	pub type Balance = <Runtime as pallet_balances::Config>::Balance;
	pub type MinimumBalance = <Runtime as pallet_balances::Config>::ExistentialDeposit;
}
