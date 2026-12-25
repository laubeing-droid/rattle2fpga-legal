// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// mir2hdl/src/main.rs
mod fullstack;

use mir2hdl::{
    canonical_dag_verdict_ir, emit_legal_pkg_sv, emit_static_dag_sv, generate_all_artifacts,
    legal_engine_pilot_mir, plan_input_guards_and_narrowing, recommend_pipeline_stages,
    CodegenOptions,
};
use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut mode = "pilot".to_string();
    let mut stages: usize = 2;
    let mut out_dir = PathBuf::from("rtl_out");
    let mut threshold: u64 = 10_000_000;
    let mut grace: u32 = 30;
    let mut max_safe: u64 = 1_000_000_000_000_000;
    let mut enable_cse = true;
    let mut enable_tmr = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" => {
                i += 1;
                mode = args[i].clone();
            }
            "--stages" => {
                i += 1;
                stages = args[i].parse().expect("valid --stages (1..=3)");
            }
            "--out-dir" => {
                i += 1;
                out_dir = PathBuf::from(&args[i]);
            }
            "--threshold" => {
                i += 1;
                threshold = args[i].parse().expect("valid --threshold");
            }
            "--grace" => {
                i += 1;
                grace = args[i].parse().expect("valid --grace");
            }
            "--max-safe" => {
                i += 1;
                max_safe = args[i].parse().expect("valid --max-safe");
            }
            "--tmr" | "--fault-tolerant=tmr" => {
                enable_tmr = true;
            }
            "--no-cse" => {
                enable_cse = false;
            }
            _ => {}
        }
        i += 1;
    }

    fs::create_dir_all(&out_dir).expect("create out_dir");

    match mode.as_str() {
        "fullstack" => fullstack::emit(&out_dir).expect("emit full-stack RTL"),
        "dag" => {
            let dag_ir = canonical_dag_verdict_ir(threshold, grace as u64);
            let opts = CodegenOptions {
                enable_cse,
                fault_tolerant_tmr: enable_tmr,
            };
            let pkg_sv = emit_legal_pkg_sv();
            let dag_sv = emit_static_dag_sv(&dag_ir, opts).expect("mir2hdl DAG lowering failed");
            let saved_bits: u32 = plan_input_guards_and_narrowing(&dag_ir.inputs)
                .iter()
                .map(|s| s.saved_bits)
                .sum();

            let pkg_path = out_dir.join("legal_pkg.sv");
            let dag_path = out_dir.join(format!("{}.sv", dag_ir.module_name));
            fs::write(&pkg_path, &pkg_sv).unwrap();
            fs::write(&dag_path, &dag_sv).unwrap();

            println!(
                "mir2hdl [dag] emitted {} and {} (rules={}, saved_bits={}, cse={}, tmr={})",
                pkg_path.display(),
                dag_path.display(),
                dag_ir.rules.len(),
                saved_bits,
                opts.enable_cse,
                opts.fault_tolerant_tmr
            );
        }
        "pilot" => {
            let spec = legal_engine_pilot_mir(stages, threshold, grace, max_safe);
            let rec = recommend_pipeline_stages(&spec);
            let artifacts = generate_all_artifacts(&spec).expect("mir2hdl lowering failed");

            fs::write(out_dir.join("pkg_legal_types.sv"), &artifacts.pkg_types_sv).unwrap();
            fs::write(out_dir.join("legal_engine_core_ref_comb.sv"), &artifacts.ref_comb_sv)
                .unwrap();
            fs::write(out_dir.join("legal_engine_core.sv"), &artifacts.core_sv).unwrap();
            fs::write(
                out_dir.join("legal_engine_core_axi_wrapper.sv"),
                &artifacts.axi_wrapper_sv,
            )
            .unwrap();
            fs::write(out_dir.join("legal_engine_core_bist_top.sv"), &artifacts.array_bist_sv)
                .unwrap();
            fs::write(
                out_dir.join("legal_engine_core_array.sv"),
                &artifacts.multi_core_array_sv,
            )
            .unwrap();
            fs::write(out_dir.join("miter_equiv.sv"), &artifacts.miter_equiv_sv).unwrap();
            fs::write(out_dir.join("miter_equiv.sby"), &artifacts.miter_equiv_sby).unwrap();
            fs::write(out_dir.join("register_field_map.json"), &artifacts.register_map_json)
                .unwrap();
            fs::write(
                out_dir.join("verified_legal_engine.mir.json"),
                &artifacts.mir_snapshot_json,
            )
            .unwrap();

            println!(
                "mir2hdl emitted {} RTL/formal artifacts to {} (PIPELINE_LATENCY={}, recommended_stages={}, in_bits={}, out_bits={})",
                10,
                out_dir.display(),
                stages,
                rec,
                artifacts.bit_map.input_total_bits,
                artifacts.bit_map.output_total_bits
            );
        }
        other => {
            eprintln!("Unsupported --mode '{}' (expected 'pilot', 'dag', or 'fullstack')", other);
            std::process::exit(2);
        }
    }
}
