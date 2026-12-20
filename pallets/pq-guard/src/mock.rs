// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// Mock runtime: System + Balances + TransactionPayment + Proxy + PqGuard, using
// `AccountId32`. Defines the real transaction-extension pipeline with
// `PqAuthorize` placed FIRST, ahead of CheckNonce / CheckMortality /
// CheckGenesis / ChargeTransactionPayment. `pallet-proxy` is included so the
// proxy-bypass closure (BYPASS.md) is exercised against the real pallet.
#![cfg(test)]

use crate::{self as pallet_pq_guard, extensions::PqAuthorize, DelegateProvider};
use frame_support::{
	derive_impl,
	traits::{ConstU8, InstanceFilter},
	weights::IdentityFee,
};
use pallet_transaction_payment::FungibleAdapter;
use sp_runtime::{traits::IdentityLookup, AccountId32, BuildStorage};

pub type Balance = u64;
type Block = frame_system::mocking::MockBlock<Test>;

frame_support::construct_runtime!(
	pub enum Test {
		System: frame_system,
		Balances: pallet_balances,
		TransactionPayment: pallet_transaction_payment,
		Proxy: pallet_proxy,
		PqGuard: pallet_pq_guard,
	}
);

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test {
	type Block = Block;
	type AccountId = AccountId32;
	type Lookup = IdentityLookup<AccountId32>;
	type AccountData = pallet_balances::AccountData<Balance>;
}

#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Test {
	type AccountStore = System;
	type Balance = Balance;
}

#[derive_impl(pallet_transaction_payment::config_preludes::TestDefaultConfig)]
impl pallet_transaction_payment::Config for Test {
	type RuntimeEvent = RuntimeEvent;
	type OnChargeTransaction = FungibleAdapter<Balances, ()>;
	type WeightToFee = IdentityFee<Balance>;
	type LengthToFee = IdentityFee<Balance>;
	type OperationalFeeMultiplier = ConstU8<5>;
}

/// Minimal proxy call-filter for the mock (`Any` authorizes everything).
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
	Any,
}
impl Default for ProxyType {
	fn default() -> Self {
		Self::Any
	}
}
impl InstanceFilter<RuntimeCall> for ProxyType {
	fn filter(&self, _c: &RuntimeCall) -> bool {
		true
	}
	fn is_superset(&self, _o: &Self) -> bool {
		true
	}
}

impl pallet_proxy::Config for Test {
	type RuntimeEvent = RuntimeEvent;
	type RuntimeCall = RuntimeCall;
	type Currency = Balances;
	type ProxyType = ProxyType;
	type ProxyDepositBase = frame_support::traits::ConstU64<1>;
	type ProxyDepositFactor = frame_support::traits::ConstU64<1>;
	type MaxProxies = frame_support::traits::ConstU32<8>;
	type WeightInfo = ();
	type CallHasher = <Test as frame_system::Config>::Hashing;
	type MaxPending = frame_support::traits::ConstU32<8>;
	type AnnouncementDepositBase = frame_support::traits::ConstU64<1>;
	type AnnouncementDepositFactor = frame_support::traits::ConstU64<1>;
	type BlockNumberProvider = System;
}

/// Enumerate an account's proxy delegates from `pallet-proxy` for the PQ-only /
/// hybrid proxy-bypass closure.
pub struct ProxyDelegates;
impl DelegateProvider<AccountId32> for ProxyDelegates {
	fn delegates(who: &AccountId32) -> Vec<AccountId32> {
		pallet_proxy::Proxies::<Test>::get(who)
			.0
			.into_iter()
			.map(|p| p.delegate)
			.collect()
	}
}

impl pallet_pq_guard::Config for Test {
	type WeightInfo = ();
	type Delegates = ProxyDelegates;
}

pub fn new_test_ext() -> sp_io::TestExternalities {
	let t = frame_system::GenesisConfig::<Test>::default().build_storage().unwrap();
	let mut ext = sp_io::TestExternalities::new(t);
	ext.execute_with(|| System::set_block_number(1));
	ext
}

/// The runtime's transaction-extension pipeline. `PqAuthorize` is FIRST so its
/// signature commits to the nonce, mortality, genesis and tip of everything that
/// follows.
pub type TxExtension = (
	PqAuthorize<Test>,
	frame_system::CheckNonce<Test>,
	frame_system::CheckMortality<Test>,
	frame_system::CheckGenesis<Test>,
	pallet_transaction_payment::ChargeTransactionPayment<Test>,
);
