// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// Mock runtime: System + Balances + PqGuard, using `AccountId32` so pure-PQ
// account derivation (`blake2_256(..)`) yields a real account id.
#![cfg(test)]

use crate as pallet_pq_guard;
use frame_support::derive_impl;
use sp_runtime::{traits::IdentityLookup, AccountId32, BuildStorage};

pub type Balance = u64;
type Block = frame_system::mocking::MockBlock<Test>;

frame_support::construct_runtime!(
	pub enum Test {
		System: frame_system,
		Balances: pallet_balances,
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
}

impl pallet_pq_guard::Config for Test {
	type RuntimeEvent = RuntimeEvent;
	type WeightInfo = ();
}

pub fn new_test_ext() -> sp_io::TestExternalities {
	let t = frame_system::GenesisConfig::<Test>::default().build_storage().unwrap();
	let mut ext = sp_io::TestExternalities::new(t);
	ext.execute_with(|| System::set_block_number(1));
	ext
}
