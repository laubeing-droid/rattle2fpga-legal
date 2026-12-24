use legal_ref_x86::{
    compute_fact_parity8, corner_case_suite, evaluate_legal_frame, SplitMix64,
};
use std::env;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::time::Instant;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() >= 2 && args[1] == "--bench" {
        let count: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10_000_000);
        let mut rng = SplitMix64(0xDEAD_BEEF_CAFE_0001);
        let t0 = Instant::now();
        let mut acc: u64 = 0;
        for _ in 0..count {
            let f = rng.next_fact();
            let v = evaluate_legal_frame(&f);
            acc = acc
                .wrapping_add(v.modality_code as u64)
                .wrapping_add(v.clause_id as u64)
                .wrapping_add(v.penalty_surcharge_cents);
        }
        let elapsed = t0.elapsed().as_secs_f64();
        let mfps = (count as f64 / elapsed) / 1e6;
        let ns_per_frame = (elapsed * 1e9) / (count as f64);
        println!(
            "x86_ref_bench count={count} elapsed_s={elapsed:.4} throughput_Mfps={mfps:.2} ns_per_frame={ns_per_frame:.2} checksum={acc:#x}"
        );
        return;
    }

    if args.len() >= 5 && args[1] == "--gen-vectors" {
        let count: usize = args[2].parse().expect("count");
        let seed: u64 = args[3].parse().expect("seed");
        let out_path = &args[4];
        let include_corners = args.get(5).map(|s| s == "--with-corners").unwrap_or(false);

        let file = File::create(out_path).expect("create vector file");
        let mut w = BufWriter::new(file);

        let mut written = 0usize;
        if include_corners {
            for f in corner_case_suite() {
                let v = evaluate_legal_frame(&f);
                let p = compute_fact_parity8(&f);
                writeln!(
                    w,
                    "{:x} {:016x} {:08x} {:x} {:02x} {:02x} {:04x} {:016x}",
                    f.in_jurisdiction as u8,
                    f.amount_cents,
                    f.delay_days,
                    f.has_exemption as u8,
                    p,
                    v.modality_code,
                    v.clause_id,
                    v.penalty_surcharge_cents
                )
                .unwrap();
                written += 1;
            }
        }

        let mut rng = SplitMix64(seed);
        for _ in 0..count {
            let f = rng.next_fact();
            let v = evaluate_legal_frame(&f);
            let p = compute_fact_parity8(&f);
            writeln!(
                w,
                "{:x} {:016x} {:08x} {:x} {:02x} {:02x} {:04x} {:016x}",
                f.in_jurisdiction as u8,
                f.amount_cents,
                f.delay_days,
                f.has_exemption as u8,
                p,
                v.modality_code,
                v.clause_id,
                v.penalty_surcharge_cents
            )
            .unwrap();
            written += 1;
        }
        w.flush().unwrap();
        println!("generated {written} golden vectors -> {out_path} (seed={seed})");
        return;
    }

    eprintln!("Usage:");
    eprintln!("  legal_ref_x86 --bench [count]");
    eprintln!("  legal_ref_x86 --gen-vectors <count> <seed> <out_path> [--with-corners]");
    std::process::exit(2);
}
