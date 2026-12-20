// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
fn main() {
	#[cfg(feature = "std")]
	{
		substrate_wasm_builder::WasmBuilder::build_using_defaults();
	}
}
