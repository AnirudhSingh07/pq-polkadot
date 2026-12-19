// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// Mock runtime: System + Balances + TransactionPayment + PqGuard, using
// `AccountId32`. Defines the real transaction-extension pipeline with
// `PqAuthorize` placed FIRST, ahead of CheckNonce / CheckMortality /
// CheckGenesis / ChargeTransactionPayment.
#![cfg(test)]

use crate::{self as pallet_pq_guard, extensions::PqAuthorize};
use frame_support::{derive_impl, traits::ConstU8, weights::IdentityFee};
use pallet_transaction_payment::FungibleAdapter;
use sp_runtime::{traits::IdentityLookup, AccountId32, BuildStorage};

pub type Balance = u64;
type Block = frame_system::mocking::MockBlock<Test>;

frame_support::construct_runtime!(
	pub enum Test {
		System: frame_system,
		Balances: pallet_balances,
		TransactionPayment: pallet_transaction_payment,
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

impl pallet_pq_guard::Config for Test {
	type WeightInfo = ();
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

pub fn new_test_ext() -> sp_io::TestExternalities {
	let t = frame_system::GenesisConfig::<Test>::default().build_storage().unwrap();
	let mut ext = sp_io::TestExternalities::new(t);
	ext.execute_with(|| System::set_block_number(1));
	ext
}
