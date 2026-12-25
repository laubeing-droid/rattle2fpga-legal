// SPDX-License-Identifier: LicenseRef-MITNC-1.1
//! mir2hdl: Full-Stack P0-P4 Rattle-HW MIR -> Synthesizable SystemVerilog Compiler
//!
//! Includes:
//! - Phase 1: Granlund-Montgomery division certificate verifier (`cert`)
//! - Phase 1: Full-width physical `InputGuard` + interior contract narrowing (`narrowing`)
//! - Phase 2: Cross-clause CSE comparator deduplication (`cse_tmr`)
//! - Phase 2: Static Priority DAG cycle detection + One-Hot MUX + `$onehot0` SVA (`dag_resolver`)
//! - Phase 4: Triple Modular Redundancy (`--fault-tolerant=tmr`) independent verdict lanes
//! - Legacy pilot multi-stage pipeline emitter (`ir::legacy`, `passes`, `codegen`)

pub mod cert;
pub mod codegen;
pub mod cse_tmr;
pub mod dag_resolver;
pub mod ir;
pub mod narrowing;
pub mod passes;

pub use cert::{lookup_verified_div_cert, verify_div_const_cert, CertError, DivConstCert};
pub use codegen::{generate_all_artifacts, GeneratedArtifacts};
pub use cse_tmr::{
    extract_shared_comparators_cse, CseExtractionPlan,
};
pub use dag_resolver::{
    emit_legal_pkg_sv, emit_static_dag_sv, validate_static_priority_dag, DagError,
};
pub use ir::legacy::{
    inspect_rattle_mir_frame, legal_engine_pilot_mir, MirBranchRule, MirConstantLut,
    MirExpr as LegacyMirExpr, MirField, MirFileFrameError, MirModuleSpec, MirScalarTy,
    PackedFieldOffset, RattleMirFrame, RegisterBitMap,
};
pub use ir::{
    canonical_dag_verdict_ir, CmpOp, CodegenOptions, InputPort, MirExpr, ModalityCode,
    PriorityRuleIr, StaticDagModuleIr,
};
pub use narrowing::{minimal_unsigned_bits, plan_input_guards_and_narrowing, NarrowedSignal};
pub use passes::{
    check_synthesizable_subset, compute_register_bit_map, estimate_logic_depth,
    recommend_pipeline_stages, strength_reduce_dividers, unroll_bounded_sum, LoweringError,
    DIV20_MAGIC, DIV20_POST_SHIFT, DIV20_PRE_SHIFT, DIV20_PROVED_MAX,
};

/// Backwards-compatible helper returning the synthesized legacy pilot SystemVerilog module.
pub fn emit_legal_engine_sv(spec: &MirModuleSpec) -> Result<String, LoweringError> {
    Ok(generate_all_artifacts(spec)?.core_sv)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cert::{lookup_verified_div_cert, verify_div_const_cert, CertError, DivConstCert};
    use crate::cse_tmr::extract_shared_comparators_cse;
    use crate::dag_resolver::{emit_static_dag_sv, validate_static_priority_dag, DagError};
    use crate::ir::{
        canonical_dag_verdict_ir, CmpOp, CodegenOptions, InputPort, MirExpr, ModalityCode,
        PriorityRuleIr, StaticDagModuleIr,
    };
    use crate::narrowing::{minimal_unsigned_bits, plan_input_guards_and_narrowing};

    // -------------------------------------------------------------------------
    // Phase 0 - Phase 4 Compiler Pipeline Invariants
    // -------------------------------------------------------------------------

    #[test]
    fn test_p0_p4_compiler_pipeline_invariants() {
        // 1. Zero modality forbidden
        assert!(ModalityCode::from_u8(0).is_err());
        assert_eq!(ModalityCode::from_u8(1), Ok(ModalityCode::Permitted));
        assert_eq!(ModalityCode::from_u8(5), Ok(ModalityCode::OutOfScope));
        assert!(ModalityCode::from_u8(6).is_err());

        // 2. Uncertified divisor rejected; /20 (44b & u64) and /100 (44b) certified
        let c20_44 = lookup_verified_div_cert(20, 10_000_000_000_000).unwrap();
        assert_eq!(c20_44.intermediate_bits, 96);
        assert_eq!(c20_44.postshift, 48);

        let c20_u64 = lookup_verified_div_cert(20, u64::MAX).unwrap();
        assert_eq!(c20_u64.intermediate_bits, 128);
        assert_eq!(c20_u64.preshift, 2);
        assert_eq!(c20_u64.postshift, 64);

        let c100_44 = lookup_verified_div_cert(100, 10_000_000_000_000).unwrap();
        assert_eq!(c100_44.intermediate_bits, 96);
        assert_eq!(c100_44.preshift, 2);

        assert!(matches!(
            lookup_verified_div_cert(7, 100),
            Err(CertError::UncertifiedDivisor { divisor: 7, domain_max: 100 })
        ));
        assert!(matches!(
            lookup_verified_div_cert(100, u64::MAX),
            Err(CertError::UncertifiedDivisor { divisor: 100, .. })
        ));

        // 3. InputGuard narrowing saves 20 + 52 = 72 datapath bits
        let ports = vec![
            InputPort {
                name: "amount_cents".into(),
                bus_width: 64,
                min_val: 0,
                max_val: 10_000_000_000_000,
            },
            InputPort {
                name: "delay_days".into(),
                bus_width: 64,
                min_val: 0,
                max_val: 3650,
            },
        ];
        let plans = plan_input_guards_and_narrowing(&ports);
        assert_eq!(plans[0].internal_width, 44);
        assert_eq!(plans[0].saved_bits, 20);
        assert_eq!(plans[1].internal_width, 12);
        assert_eq!(plans[1].saved_bits, 52);
        assert_eq!(plans[0].saved_bits + plans[1].saved_bits, 72);
        assert!(plans[0].sv_guard_violation_expr.contains("s_amount_cents > 64'd10000000000000"));
        assert!(plans[1].sv_guard_violation_expr.contains("s_delay_days > 64'd3650"));

        // 4. Phase 2 CSE deduplicates shared 44-bit high-value comparator across R2, R3, R4
        let high_val = MirExpr::Compare {
            op: CmpOp::Ge,
            lhs: Box::new(MirExpr::Port("amount_cents".into())),
            rhs: Box::new(MirExpr::Const {
                width: 44,
                value: 10_000_000,
            }),
        };
        let r_a = PriorityRuleIr {
            index: 0,
            rule_name: "A".into(),
            clause_id: 204,
            modality: ModalityCode::Obligated,
            activation_cond: high_val.clone(),
            dominates_mask: 0,
            amount_expr: None,
            summary5_mask: 1,
        };
        let r_b = PriorityRuleIr {
            index: 1,
            rule_name: "B".into(),
            clause_id: 100,
            modality: ModalityCode::Permitted,
            activation_cond: MirExpr::LogicNot(Box::new(high_val)),
            dominates_mask: 1,
            amount_expr: None,
            summary5_mask: 1,
        };
        let cse = extract_shared_comparators_cse(&[r_a, r_b]);
        assert_eq!(cse.shared_predicates.len(), 1);
    }

    #[test]
    fn cert_verifier_rejects_corrupted_magic_and_overflow() {
        // Bad divisor 0
        let bad0 = DivConstCert {
            divisor: 0,
            max_domain: 100,
            preshift: 0,
            magic_multiplier: 1,
            postshift: 1,
            intermediate_bits: 64,
            antt_lemma: "bad",
        };
        assert!(matches!(verify_div_const_cert(&bad0), Err(CertError::InvalidCertificateMath(_))));

        // Corrupted magic multiplier (off by 1 too small)
        let bad_magic = DivConstCert {
            divisor: 20,
            max_domain: (1u64 << 44) - 1,
            preshift: 0,
            magic_multiplier: 0x0CCC_CCCC_CCCCu128,
            postshift: 48,
            intermediate_bits: 96,
            antt_lemma: "bad_magic",
        };
        assert!(matches!(
            verify_div_const_cert(&bad_magic),
            Err(CertError::InvalidCertificateMath(_))
        ));

        // Too-small intermediate bit width
        let bad_width = DivConstCert {
            divisor: 20,
            max_domain: (1u64 << 44) - 1,
            preshift: 0,
            magic_multiplier: 0x0CCC_CCCC_CCCDu128,
            postshift: 48,
            intermediate_bits: 80,
            antt_lemma: "bad_width",
        };
        assert!(matches!(
            verify_div_const_cert(&bad_width),
            Err(CertError::InvalidCertificateMath(_))
        ));

        // Exact arithmetic spot checks across certified magic constants
        let c20 = lookup_verified_div_cert(20, (1u64 << 44) - 1).unwrap();
        for x in [0u64, 1, 19, 20, 21, 9_999_999, 10_000_000, 10_000_000_000_000, (1u64 << 44) - 1] {
            let approx = (((x >> c20.preshift) as u128 * c20.magic_multiplier) >> c20.postshift) as u64;
            assert_eq!(approx, x / 20);
        }
        let c100 = lookup_verified_div_cert(100, (1u64 << 44) - 1).unwrap();
        for x in [0u64, 99, 100, 101, 10_000_000_000_000, (1u64 << 44) - 1] {
            let approx = (((x >> c100.preshift) as u128 * c100.magic_multiplier) >> c100.postshift) as u64;
            assert_eq!(approx, x / 100);
        }
    }

    #[test]
    fn dag_resolver_rejects_priority_cycles_and_uncertified_divisors() {
        // 1. Self-loop cycle: rule 0 dominates itself
        let mut self_loop = canonical_dag_verdict_ir(10_000_000, 30);
        self_loop.rules[0].dominates_mask = 0b00001;
        assert!(matches!(
            validate_static_priority_dag(&self_loop),
            Err(DagError::PriorityCycleDetected { .. })
        ));

        // 2. Two-node mutual cycle: rule 2 <-> rule 3 (mirrors s_inject_test_cycle)
        let mut two_cycle = canonical_dag_verdict_ir(10_000_000, 30);
        two_cycle.rules[2].dominates_mask = 0b01011; // bit 3 set, and rule 3 already has bit 2 set
        assert!(matches!(
            emit_static_dag_sv(&two_cycle, CodegenOptions::default()),
            Err(DagError::PriorityCycleDetected { .. })
        ));

        // 3. Three-node cycle: 0 -> 1 -> 2 -> 0
        let mut three_cycle = StaticDagModuleIr {
            module_name: "cyclic3".into(),
            inputs: vec![InputPort {
                name: "flag".into(),
                bus_width: 1,
                min_val: 0,
                max_val: 1,
            }],
            rules: vec![
                PriorityRuleIr {
                    index: 0,
                    rule_name: "R0".into(),
                    clause_id: 1,
                    modality: ModalityCode::Permitted,
                    activation_cond: MirExpr::Port("flag".into()),
                    dominates_mask: 0b010, // dominated by R1
                    amount_expr: None,
                    summary5_mask: 1,
                },
                PriorityRuleIr {
                    index: 1,
                    rule_name: "R1".into(),
                    clause_id: 2,
                    modality: ModalityCode::Obligated,
                    activation_cond: MirExpr::Port("flag".into()),
                    dominates_mask: 0b100, // dominated by R2
                    amount_expr: None,
                    summary5_mask: 1,
                },
                PriorityRuleIr {
                    index: 2,
                    rule_name: "R2".into(),
                    clause_id: 3,
                    modality: ModalityCode::Prohibited,
                    activation_cond: MirExpr::Port("flag".into()),
                    dominates_mask: 0b001, // dominated by R0 -> 0->1->2->0
                    amount_expr: None,
                    summary5_mask: 2,
                },
            ],
        };
        assert!(matches!(
            validate_static_priority_dag(&three_cycle),
            Err(DagError::PriorityCycleDetected { .. })
        ));
        // Breaking the back-edge makes it a valid DAG
        three_cycle.rules[2].dominates_mask = 0;
        assert!(validate_static_priority_dag(&three_cycle).is_ok());

        // 4. Uncertified divisor inside amount_expr rejected
        let mut bad_div = canonical_dag_verdict_ir(10_000_000, 30);
        bad_div.rules[2].amount_expr = Some(MirExpr::DivConst {
            dividend: Box::new(MirExpr::Port("amount_cents".into())),
            divisor: 13,
            domain_max: 10_000_000_000_000,
        });
        assert!(matches!(
            emit_static_dag_sv(&bad_div, CodegenOptions::default()),
            Err(DagError::CertFailure(CertError::UncertifiedDivisor { divisor: 13, .. }))
        ));
    }

    #[test]
    fn dag_range_analysis_preserves_carry_and_rejects_unproved_arithmetic() {
        let mut carry = canonical_dag_verdict_ir(10_000_000, 30);
        carry.rules[4].activation_cond = MirExpr::Compare {
            op: CmpOp::Ge,
            lhs: Box::new(MirExpr::Add(
                Box::new(MirExpr::Port("amount_cents".into())),
                Box::new(MirExpr::Port("amount_cents".into())),
            )),
            rhs: Box::new(MirExpr::Const {
                width: 45,
                value: 15_000_000_000_000,
            }),
        };
        let carry_sv = emit_static_dag_sv(
            &carry,
            CodegenOptions {
                enable_cse: false,
                fault_tolerant_tmr: false,
            },
        )
        .expect("proved x+x range must retain its carry bit");
        assert!(carry_sv.contains(
            "(45'(amount_cents_narrow) + 45'(amount_cents_narrow))"
        ));

        let mut overflow = canonical_dag_verdict_ir(10_000_000, 30);
        overflow.inputs[2].max_val = u64::MAX;
        overflow.rules[0].activation_cond = MirExpr::Add(
            Box::new(MirExpr::Port("amount_cents".into())),
            Box::new(MirExpr::Const { width: 1, value: 1 }),
        );
        assert!(matches!(
            validate_static_priority_dag(&overflow),
            Err(DagError::InvalidExpression { .. })
        ));

        let mut underflow = canonical_dag_verdict_ir(10_000_000, 30);
        underflow.rules[3].amount_expr = Some(MirExpr::Sub(
            Box::new(MirExpr::Port("amount_cents".into())),
            Box::new(MirExpr::Const {
                width: 7,
                value: 100,
            }),
        ));
        assert!(matches!(
            validate_static_priority_dag(&underflow),
            Err(DagError::InvalidExpression { .. })
        ));

        underflow.inputs[2].min_val = 100;
        let sub_sv = emit_static_dag_sv(&underflow, CodegenOptions::default())
            .expect("subtraction with a proved no-borrow range must remain supported");
        assert!(sub_sv.contains("(amount_cents_narrow - 44'(7'd100))"));
    }

    #[test]
    fn dag_division_uses_proved_dividend_range() {
        let mut understated = canonical_dag_verdict_ir(10_000_000, 30);
        understated.inputs[2].max_val = u64::MAX;
        assert!(matches!(
            emit_static_dag_sv(&understated, CodegenOptions::default()),
            Err(DagError::DivisionDomainExceeded {
                declared_max: 10_000_000_000_000,
                proved_max: u64::MAX,
            })
        ));

        if let Some(MirExpr::DivConst { domain_max, .. }) =
            &mut understated.rules[2].amount_expr
        {
            *domain_max = u64::MAX;
        }
        let full_sv = emit_static_dag_sv(&understated, CodegenOptions::default())
            .expect("a proved full-u64 /20 dividend must use its covering certificate");
        assert!(full_sv.contains("SpecsAnTT.MirLoweringLemmas.div20_full_u64_exact"));
        assert!(full_sv.contains("wire [127:0] div_prod_0"));

        let mut overstated = canonical_dag_verdict_ir(10_000_000, 30);
        if let Some(MirExpr::DivConst { domain_max, .. }) =
            &mut overstated.rules[2].amount_expr
        {
            *domain_max = u64::MAX;
        }
        let narrow_sv = emit_static_dag_sv(&overstated, CodegenOptions::default())
            .expect("an overstated annotation must not prevent a proved narrow certificate");
        assert!(narrow_sv.contains("SpecsAnTT.MirLoweringLemmas.div20_narrow96_exact"));
        assert!(!narrow_sv.contains("SpecsAnTT.MirLoweringLemmas.div20_full_u64_exact"));
    }

    #[test]
    fn canonical_dag_matches_full_legal_contract_outputs() {
        let ir = canonical_dag_verdict_ir(10_000_000, 30);
        let outcomes = ir
            .rules
            .iter()
            .map(|rule| {
                let divisor = match &rule.amount_expr {
                    Some(MirExpr::DivConst { divisor, .. }) => Some(*divisor),
                    None => None,
                    _ => panic!("unexpected legal surcharge expression"),
                };
                (rule.modality, rule.clause_id, divisor)
            })
            .collect::<Vec<_>>();
        assert_eq!(
            outcomes,
            vec![
                (ModalityCode::OutOfScope, 0, None),
                (ModalityCode::Exempt, 102, None),
                (ModalityCode::Prohibited, 205, Some(20)),
                (ModalityCode::Obligated, 201, None),
                (ModalityCode::Permitted, 100, None),
            ]
        );
    }

    #[test]
    fn dag_resolver_emits_input_guard_cse_onehot_sva_and_tmr() {
        let ir = canonical_dag_verdict_ir(10_000_000, 30);
        let sv_std = emit_static_dag_sv(
            &ir,
            CodegenOptions {
                enable_cse: true,
                fault_tolerant_tmr: false,
            },
        )
        .expect("canonical DAG must emit cleanly");

        assert!(sv_std.contains("fault_input_oob"));
        assert!(sv_std.contains("amount_cents_narrow = s_amount_cents[43:0]"));
        assert!(sv_std.contains("delay_days_narrow = s_delay_days[11:0]"));
        assert!(sv_std.contains("cse_pred_0"));
        assert!(sv_std.contains("unique case (comb_winners)"));
        assert!(sv_std.contains("$onehot0(comb_winners)"));
        assert!(sv_std.contains("SpecsAnTT.MirLoweringLemmas.div20_narrow96_exact"));
        assert!(!sv_std.contains(" / "));

        let sv_tmr = emit_static_dag_sv(
            &ir,
            CodegenOptions {
                enable_cse: true,
                fault_tolerant_tmr: true,
            },
        )
        .expect("canonical DAG with TMR must emit cleanly");

        assert!(sv_tmr.contains("dont_touch = \"true\""));
        assert!(sv_tmr.contains("dag_verdict_gen_lane u_lane"));
        assert!(sv_tmr.contains("lane_result[0] == lane_result[1]"));
        assert!(sv_tmr.contains("m_tmr_seu_fault"));
        assert_eq!(minimal_unsigned_bits(0), 1);
        assert_eq!(minimal_unsigned_bits(3650), 12);
    }

    // -------------------------------------------------------------------------
    // Preserved Legacy Pilot Synthesizability Gate & Lowering Tests
    // -------------------------------------------------------------------------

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
        s.inputs.push(MirField {
            name: "bad_zero".into(),
            ty: MirScalarTy::UInt(0),
        });
        assert_eq!(
            check_synthesizable_subset(&s),
            Err(LoweringError::InvalidZeroBitWidth("bad_zero".into()))
        );

        // 6. Excessive bit width
        let mut s = pilot_spec();
        s.outputs.push(MirField {
            name: "too_wide".into(),
            ty: MirScalarTy::UInt(256),
        });
        assert_eq!(
            check_synthesizable_subset(&s),
            Err(LoweringError::ExcessiveBitWidth("too_wide".into(), 256))
        );

        // 7. Division by zero
        let mut s = pilot_spec();
        s.default_outputs[2].1 = LegacyMirExpr::DivConst {
            width: 64,
            dividend: Box::new(LegacyMirExpr::Var("amount_cents".into())),
            divisor: 0,
            max_dividend: 100,
        };
        assert_eq!(check_synthesizable_subset(&s), Err(LoweringError::DivisionByZeroForbidden));

        // 8. Unproved constant divisor
        let mut s = pilot_spec();
        s.default_outputs[2].1 = LegacyMirExpr::DivConst {
            width: 64,
            dividend: Box::new(LegacyMirExpr::Var("amount_cents".into())),
            divisor: 13,
            max_dividend: 1000,
        };
        assert_eq!(
            check_synthesizable_subset(&s),
            Err(LoweringError::UnprovedConstantDivisor {
                divisor: 13,
                max_dividend: 1000
            })
        );

        // 9. Invalid pipeline stages
        let mut s = pilot_spec();
        s.pipeline_stages = 0;
        assert_eq!(check_synthesizable_subset(&s), Err(LoweringError::InvalidPipelineStages(0)));

        // 10. Unknown output field assignment
        let mut s = pilot_spec();
        s.default_outputs
            .push(("nonexistent".into(), LegacyMirExpr::ConstBool(false)));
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
    fn specialized_pilot_rejects_a_different_dividend_and_module() {
        let mut spec = pilot_spec();
        let surcharge = &mut spec.rules[2].assignments[2].1;
        if let LegacyMirExpr::DivConst { dividend, .. } = surcharge {
            *dividend = Box::new(LegacyMirExpr::ConstUInt { width: 64, value: 100 });
        } else {
            panic!("Expected the canonical surcharge division");
        }
        assert!(matches!(generate_all_artifacts(&spec), Err(LoweringError::UnsupportedPilotMir)));

        let mut spec = pilot_spec();
        spec.module_name = "unreviewed_pilot_core".into();
        assert!(matches!(generate_all_artifacts(&spec), Err(LoweringError::UnsupportedPilotMir)));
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
        assert!(matches!(expr, LegacyMirExpr::Add { width: 64, .. }));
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
