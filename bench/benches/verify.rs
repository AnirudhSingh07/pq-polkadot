// EXPERIMENTAL, UNAUDITED, TESTNET-ONLY.
//
// Native criterion benchmarks for SLH-DSA-SHAKE-128s verify (and sign, for
// information). These produce the "verify native (µs)" column in BENCHMARKS.md.
use criterion::{black_box, criterion_group, criterion_main, Criterion};
use slh_dsa::{
	signature::{Keypair, Signer},
	Shake128s, SigningKey,
};
use sp_pq_verify::{pq_message, PqVerify, SlhDsaShake128s};

fn benches(c: &mut Criterion) {
	let seed = [0x5Au8; 48];
	let sk =
		SigningKey::<Shake128s>::slh_keygen_internal(&seed[0..16], &seed[16..32], &seed[32..48]);
	let mut pk = [0u8; 32];
	pk.copy_from_slice(sk.verifying_key().to_bytes().as_slice());
	let genesis = [0x69u8; 32];
	let msg = pq_message(SlhDsaShake128s::SCHEME_ID, &genesis, b"pq-polkadot bench payload");
	let sig = sk.sign(&msg).to_bytes().as_slice().to_vec();
	assert!(SlhDsaShake128s::verify(&sig, &msg, &pk));

	c.bench_function("verify_slh_dsa_shake128s_native", |b| {
		b.iter(|| SlhDsaShake128s::verify(black_box(&sig), black_box(&msg), black_box(&pk)))
	});

	// Signing is slow for the "s" parameter set; keep sample size small.
	let mut g = c.benchmark_group("sign");
	g.sample_size(10);
	g.bench_function("sign_slh_dsa_shake128s_native", |b| b.iter(|| sk.sign(black_box(&msg))));
	g.finish();
}

criterion_group!(pq, benches);
criterion_main!(pq);
