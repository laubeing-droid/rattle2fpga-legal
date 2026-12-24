//! mir2hdl: Multi-Pass Rattle-HW MIR -> Synthesizable SystemVerilog & Formal Translation Validation Compiler

pub mod codegen;
pub mod ir;
pub mod passes;

pub use codegen::{generate_all_artifacts, GeneratedArtifacts};
pub use ir::{
    inspect_rattle_mir_frame, legal_engine_pilot_mir, CmpOp, MirBranchRule, MirConstantLut,
    MirExpr, MirField, MirFileFrameError, MirModuleSpec, MirScalarTy, PackedFieldOffset,
    RattleMirFrame, RegisterBitMap,
};
pub use passes::{
    check_synthesizable_subset, compute_register_bit_map, estimate_logic_depth,
    recommend_pipeline_stages, strength_reduce_dividers, unroll_bounded_sum, LoweringError,
    DIV20_MAGIC, DIV20_POST_SHIFT, DIV20_PRE_SHIFT, DIV20_PROVED_MAX,
};

/// Backwards-compatible helper returning the synthesized core SystemVerilog module.
pub fn emit_legal_engine_sv(spec: &MirModuleSpec) -> Result<String, LoweringError> {
    Ok(generate_all_artifacts(spec)?.core_sv)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pilot_spec() -> MirModuleSpec {
        legal_engine_pilot_mir(2, 10_000_000, 30, 1_000_000_000_000_000)
    }

    #[test]
    fn synthesizability_gate_rejects_all_forbidden_constructs() {
        // 1. Extern FFI
        let mut s = pilot_spec();
        s.contains_extern_ffi = true;
        assert_eq!(check_synthesizable_subset(&s), Err(LoweringError::ExternFfiForbidden));

        // 2. Heap allocation
        let mut s = pilot_spec();
        s.contains_heap_alloc = true;
        assert_eq!(check_synthesizable_subset(&s), Err(LoweringError::HeapAllocationForbidden));

        // 3. Unbounded loop
        let mut s = pilot_spec();
        s.contains_unbounded_loop = true;
        assert_eq!(check_synthesizable_subset(&s), Err(LoweringError::UnboundedLoopForbidden));

        // 4. Recursion
        let mut s = pilot_spec();
        s.contains_recursion = true;
        assert_eq!(check_synthesizable_subset(&s), Err(LoweringError::RecursionForbidden));

        // 5. Zero bit width
        let mut s = pilot_spec();
        s.inputs.push(MirField { name: "bad_zero".into(), ty: MirScalarTy::UInt(0) });
        assert_eq!(
            check_synthesizable_subset(&s),
            Err(LoweringError::InvalidZeroBitWidth("bad_zero".into()))
        );

        // 6. Excessive bit width
        let mut s = pilot_spec();
        s.outputs.push(MirField { name: "too_wide".into(), ty: MirScalarTy::UInt(256) });
        assert_eq!(
            check_synthesizable_subset(&s),
            Err(LoweringError::ExcessiveBitWidth("too_wide".into(), 256))
        );

        // 7. Division by zero
        let mut s = pilot_spec();
        s.default_outputs[2].1 = MirExpr::DivConst {
            width: 64,
            dividend: Box::new(MirExpr::Var("amount_cents".into())),
            divisor: 0,
            max_dividend: 100,
        };
        assert_eq!(check_synthesizable_subset(&s), Err(LoweringError::DivisionByZeroForbidden));

        // 8. Unproved constant divisor
        let mut s = pilot_spec();
        s.default_outputs[2].1 = MirExpr::DivConst {
            width: 64,
            dividend: Box::new(MirExpr::Var("amount_cents".into())),
            divisor: 13,
            max_dividend: 1000,
        };
        assert_eq!(
            check_synthesizable_subset(&s),
            Err(LoweringError::UnprovedConstantDivisor { divisor: 13, max_dividend: 1000 })
        );

        // 9. Invalid pipeline stages
        let mut s = pilot_spec();
        s.pipeline_stages = 0;
        assert_eq!(check_synthesizable_subset(&s), Err(LoweringError::InvalidPipelineStages(0)));

        // 10. Unknown output field assignment
        let mut s = pilot_spec();
        s.default_outputs.push(("nonexistent".into(), MirExpr::ConstBool(false)));
        assert_eq!(
            check_synthesizable_subset(&s),
            Err(LoweringError::UnknownOutputField("nonexistent".into()))
        );
    }

    #[test]
    fn strength_reduction_eliminates_div20_and_emits_zero_dividers() {
        let artifacts = generate_all_artifacts(&pilot_spec()).expect("pilot MIR must lower cleanly");
        assert!(artifacts.core_sv.contains("localparam int PIPELINE_LATENCY = 2;"));
        assert!(artifacts.core_sv.contains("comb_a3"));
        assert!(!artifacts.core_sv.contains(" / "));
        assert!(!artifacts.core_sv.contains(" * "));
        assert!(artifacts.miter_equiv_sv.contains("module miter_equiv"));
        assert_eq!(artifacts.bit_map.input_total_bits, 98);
        assert_eq!(artifacts.bit_map.output_total_bits, 88);
    }

    #[test]
    fn supports_1_2_and_3_stage_pipelining() {
        for k in [1usize, 2, 3] {
            let spec = legal_engine_pilot_mir(k, 10_000_000, 30, 1_000_000_000_000_000);
            let a = generate_all_artifacts(&spec).unwrap();
            assert!(a.core_sv.contains(&format!("localparam int PIPELINE_LATENCY = {};", k)));
            assert!(a.miter_equiv_sv.contains(&format!("localparam int K = {};", k)));
        }
    }

    #[test]
    fn bounded_loop_unroller_creates_balanced_tree() {
        let vars = vec!["a".into(), "b".into(), "c".into(), "d".into()];
        let expr = unroll_bounded_sum(64, &vars);
        assert!(matches!(expr, MirExpr::Add { width: 64, .. }));
    }

    #[test]
    fn inspects_rattle_mir_binary_checksum_framing() {
        let mut bytes = vec![0xDE, 0xAD, 0xBE, 0xEF];
        bytes.extend_from_slice(&0x1122_3344_5566_7788u64.to_le_bytes());
        let frame = inspect_rattle_mir_frame(&bytes).unwrap();
        assert_eq!(frame.payload, &[0xDE, 0xAD, 0xBE, 0xEF]);
        assert_eq!(frame.stored_checksum, 0x1122_3344_5566_7788);
        assert_eq!(inspect_rattle_mir_frame(&[1, 2, 3]), Err(MirFileFrameError::TooShort));
    }
}
