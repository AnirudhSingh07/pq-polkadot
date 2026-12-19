// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// Loads the `pq-wasm-verify` wasm module in wasmtime (Cranelift) and times
// `run_verify(iters)` to estimate in-wasm SLH-DSA-SHAKE-128s verify cost.
use std::time::Instant;
use wasmtime::{Engine, Instance, Module, Store};

fn main() {
	let wasm_path = std::env::args().nth(1).expect("usage: wasm-runner <wasm> [iters]");
	let iters: u32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(200);

	let engine = Engine::default();
	let module = Module::from_file(&engine, &wasm_path).expect("load wasm");
	let mut store = Store::new(&engine, ());
	let instance = Instance::new(&mut store, &module, &[]).expect("instantiate");
	let run =
		instance.get_typed_func::<u32, u32>(&mut store, "run_verify").expect("run_verify export");

	// Warm up the JIT / caches.
	assert_eq!(run.call(&mut store, 2).unwrap(), 2);

	let t = Instant::now();
	let ok = run.call(&mut store, iters).unwrap();
	let elapsed = t.elapsed();
	assert_eq!(ok, iters, "all embedded-vector verifies must pass");

	let per_us = elapsed.as_secs_f64() * 1e6 / iters as f64;
	println!(
		"{{\"wasm_verify_us\": {:.3}, \"iters\": {}, \"engine\": \"wasmtime-cranelift\"}}",
		per_us, iters
	);
}
