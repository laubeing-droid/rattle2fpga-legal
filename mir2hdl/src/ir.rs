// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// mir2hdl/src/ir.rs
//! Full-stack P0-P4 Rattle-HW MIR Intermediate Representation
//! (plus preserved `legacy` pilot IR for backwards-compatible `--stages` lowering).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl CmpOp {
    pub fn to_sv_op(self) -> &'static str {
        match self {
            CmpOp::Eq => "==",
            CmpOp::Ne => "!=",
            CmpOp::Lt => "<",
            CmpOp::Le => "<=",
            CmpOp::Gt => ">",
            CmpOp::Ge => ">=",
        }
    }

    /// Alias kept for legacy codegen compatibility.
    pub fn sv_op(self) -> &'static str {
        self.to_sv_op()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ModalityCode {
    Permitted = 1,
    Obligated = 2,
    Prohibited = 3,
    Exempt = 4,
    OutOfScope = 5,
}

impl ModalityCode {
    pub fn from_u8(v: u8) -> Result<Self, String> {
        match v {
            0 => Err("Modality 0 (MOD_NONE) is strictly forbidden on statutory rules".into()),
            1 => Ok(Self::Permitted),
            2 => Ok(Self::Obligated),
            3 => Ok(Self::Prohibited),
            4 => Ok(Self::Exempt),
            5 => Ok(Self::OutOfScope),
            other => Err(format!("Unknown modality {}", other)),
        }
    }

    pub fn sv_enum_name(self) -> &'static str {
        match self {
            Self::Permitted => "MOD_PERMITTED",
            Self::Obligated => "MOD_OBLIGATED",
            Self::Prohibited => "MOD_PROHIBITED",
            Self::Exempt => "MOD_EXEMPT",
            Self::OutOfScope => "MOD_OUT_OF_SCOPE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputPort {
    pub name: String,
    pub bus_width: u32,
    pub min_val: u64,
    pub max_val: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MirExpr {
    Port(String),
    Const { width: u32, value: u64 },
    Add(Box<MirExpr>, Box<MirExpr>),
    Sub(Box<MirExpr>, Box<MirExpr>),
    LogicAnd(Box<MirExpr>, Box<MirExpr>),
    LogicOr(Box<MirExpr>, Box<MirExpr>),
    LogicNot(Box<MirExpr>),
    Compare { op: CmpOp, lhs: Box<MirExpr>, rhs: Box<MirExpr> },
    DivConst { dividend: Box<MirExpr>, divisor: u64, domain_max: u64 },
    Mux { cond: Box<MirExpr>, when_true: Box<MirExpr>, when_false: Box<MirExpr> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorityRuleIr {
    pub index: usize,
    pub rule_name: String,
    pub clause_id: u16,
    pub modality: ModalityCode,
    pub activation_cond: MirExpr,
    pub dominates_mask: u32,
    pub amount_expr: Option<MirExpr>,
    pub summary5_mask: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodegenOptions {
    pub enable_cse: bool,
    pub fault_tolerant_tmr: bool,
}

impl Default for CodegenOptions {
    fn default() -> Self {
        Self {
            enable_cse: true,
            fault_tolerant_tmr: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticDagModuleIr {
    pub module_name: String,
    pub inputs: Vec<InputPort>,
    pub rules: Vec<PriorityRuleIr>,
}

/// Canonical P1-P4 5-rule Static Priority DAG IR demonstrating:
/// - Full-width 64-bit physical `InputGuard` + 72-bit contract narrowing (44b amount + 12b delay)
/// - Cross-clause CSE comparator deduplication (`amount_cents >= 10_000_000`, `delay_days > 30`)
/// - Certified Granlund-Montgomery `/20` 96-bit strength reduction
/// - Strictly non-zero `ModalityCode` (1..=5) & acyclic static priority DAG
pub fn canonical_dag_verdict_ir(
    threshold_high_amount: u64,
    max_grace_days: u64,
) -> StaticDagModuleIr {
    let in_j_true = MirExpr::Compare {
        op: CmpOp::Eq,
        lhs: Box::new(MirExpr::Port("in_jurisdiction".into())),
        rhs: Box::new(MirExpr::Const { width: 1, value: 1 }),
    };
    let in_j_false = MirExpr::Compare {
        op: CmpOp::Eq,
        lhs: Box::new(MirExpr::Port("in_jurisdiction".into())),
        rhs: Box::new(MirExpr::Const { width: 1, value: 0 }),
    };
    let has_ex = MirExpr::Compare {
        op: CmpOp::Eq,
        lhs: Box::new(MirExpr::Port("has_exemption".into())),
        rhs: Box::new(MirExpr::Const { width: 1, value: 1 }),
    };
    let high_val = MirExpr::Compare {
        op: CmpOp::Ge,
        lhs: Box::new(MirExpr::Port("amount_cents".into())),
        rhs: Box::new(MirExpr::Const {
            width: 44,
            value: threshold_high_amount,
        }),
    };
    let overdue = MirExpr::Compare {
        op: CmpOp::Gt,
        lhs: Box::new(MirExpr::Port("delay_days".into())),
        rhs: Box::new(MirExpr::Const {
            width: 12,
            value: max_grace_days,
        }),
    };

    StaticDagModuleIr {
        module_name: "dag_verdict_gen".into(),
        inputs: vec![
            InputPort {
                name: "in_jurisdiction".into(),
                bus_width: 1,
                min_val: 0,
                max_val: 1,
            },
            InputPort {
                name: "has_exemption".into(),
                bus_width: 1,
                min_val: 0,
                max_val: 1,
            },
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
        ],
        rules: vec![
            PriorityRuleIr {
                index: 0,
                rule_name: "OutOfScope".into(),
                clause_id: 0,
                modality: ModalityCode::OutOfScope,
                activation_cond: in_j_false,
                dominates_mask: 0b00000,
                amount_expr: None,
                summary5_mask: 0b00001,
            },
            PriorityRuleIr {
                index: 1,
                rule_name: "Exempt".into(),
                clause_id: 102,
                modality: ModalityCode::Exempt,
                activation_cond: MirExpr::LogicAnd(Box::new(in_j_true.clone()), Box::new(has_ex)),
                dominates_mask: 0b00001,
                amount_expr: None,
                summary5_mask: 0b00001,
            },
            PriorityRuleIr {
                index: 2,
                rule_name: "Prohibited".into(),
                clause_id: 205,
                modality: ModalityCode::Prohibited,
                activation_cond: MirExpr::LogicAnd(
                    Box::new(in_j_true.clone()),
                    Box::new(MirExpr::LogicAnd(
                        Box::new(high_val.clone()),
                        Box::new(overdue.clone()),
                    )),
                ),
                dominates_mask: 0b00011,
                amount_expr: Some(MirExpr::DivConst {
                    dividend: Box::new(MirExpr::Port("amount_cents".into())),
                    divisor: 20,
                    domain_max: 10_000_000_000_000,
                }),
                summary5_mask: 0b00010,
            },
            PriorityRuleIr {
                index: 3,
                rule_name: "Obligated".into(),
                clause_id: 201,
                modality: ModalityCode::Obligated,
                activation_cond: MirExpr::LogicAnd(
                    Box::new(in_j_true.clone()),
                    Box::new(MirExpr::LogicAnd(
                        Box::new(high_val.clone()),
                        Box::new(MirExpr::LogicNot(Box::new(overdue))),
                    )),
                ),
                dominates_mask: 0b00111,
                amount_expr: None,
                summary5_mask: 0b00011,
            },
            PriorityRuleIr {
                index: 4,
                rule_name: "Permitted".into(),
                clause_id: 100,
                modality: ModalityCode::Permitted,
                activation_cond: MirExpr::LogicAnd(
                    Box::new(in_j_true),
                    Box::new(MirExpr::LogicNot(Box::new(high_val))),
                ),
                dominates_mask: 0b01111,
                amount_expr: None,
                summary5_mask: 0b00001,
            },
        ],
    }
}

/// Legacy pilot MIR-HW IR preserved for backwards compatibility with `--stages <K> --out-dir <dir>`
/// and existing synthesizability gate regression tests.
pub mod legacy {
    use super::CmpOp;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum MirScalarTy {
        Bool,
        UInt(u16), // Explicit bit width: 1..=128
    }

    impl MirScalarTy {
        pub fn bit_width(&self) -> u16 {
            match self {
                MirScalarTy::Bool => 1,
                MirScalarTy::UInt(w) => *w,
            }
        }

        pub fn sv_type(&self) -> String {
            let w = self.bit_width();
            if w == 1 {
                "logic".to_string()
            } else {
                format!("logic [{}:0]", w - 1)
            }
        }

        pub fn sv_decl(&self, name: &str) -> String {
            format!("{} {}", self.sv_type(), name)
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct MirField {
        pub name: String,
        pub ty: MirScalarTy,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum MirExpr {
        Var(String),
        ConstBool(bool),
        ConstUInt { width: u16, value: u128 },
        Not(Box<MirExpr>),
        And(Box<MirExpr>, Box<MirExpr>),
        Or(Box<MirExpr>, Box<MirExpr>),
        Cmp { op: CmpOp, lhs: Box<MirExpr>, rhs: Box<MirExpr> },
        Add { width: u16, lhs: Box<MirExpr>, rhs: Box<MirExpr> },
        Sub { width: u16, lhs: Box<MirExpr>, rhs: Box<MirExpr> },
        /// Constant division node before Strength Reduction Pass (e.g., `amount_cents / 20`).
        DivConst { width: u16, dividend: Box<MirExpr>, divisor: u64, max_dividend: u64 },
        /// Strength-reduced divider-free multiply-shift: `((dividend >> pre_shift) * magic) >> post_shift`.
        MulShiftConst {
            width: u16,
            dividend: Box<MirExpr>,
            pre_shift: u16,
            magic: u64,
            post_shift: u16,
        },
        /// Static bounded ROM lookup (index verified `< entries.len()` in Rattle).
        LutLookup { table_name: String, index: Box<MirExpr>, out_width: u16 },
        /// Latch-free conditional MUX.
        Mux { cond: Box<MirExpr>, then_val: Box<MirExpr>, else_val: Box<MirExpr> },
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct MirConstantLut {
        pub name: String,
        pub elem_width: u16,
        pub entries: Vec<u64>,
    }

    /// Compile-time bounded reduction loop unrolled by Static Loop Unroller Pass (Step 056).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct MirBoundedAccumLoop {
        pub result_name: String,
        pub elem_width: u16,
        pub input_vars: Vec<String>,
        pub max_items: usize,
    }

    /// Priority branch rule representing an `if / else if` arm in Rattle MIR DAG CFG.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct MirBranchRule {
        pub label: String,
        pub condition: MirExpr,
        pub assignments: Vec<(String, MirExpr)>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct MirModuleSpec {
        pub module_name: String,
        pub pipeline_stages: usize,
        pub target_freq_mhz: u32,
        pub inputs: Vec<MirField>,
        pub outputs: Vec<MirField>,
        pub default_outputs: Vec<(String, MirExpr)>,
        pub rules: Vec<MirBranchRule>,
        pub luts: Vec<MirConstantLut>,
        pub bounded_loops: Vec<MirBoundedAccumLoop>,
        pub max_safe_amount: u64,
        pub threshold_high_amount: u64,
        pub max_grace_days: u32,
        pub contains_heap_alloc: bool,
        pub contains_unbounded_loop: bool,
        pub contains_extern_ffi: bool,
        pub contains_recursion: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PackedFieldOffset {
        pub name: String,
        pub bit_width: u16,
        pub lsb: u16,
        pub msb: u16,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RegisterBitMap {
        pub input_total_bits: u16,
        pub output_total_bits: u16,
        pub input_fields: Vec<PackedFieldOffset>,
        pub output_fields: Vec<PackedFieldOffset>,
    }

    /// Rattle binary `MirFile` framing verification (`rattle/compiler/encoding/src/file.rt`):
    /// Every Rattle `MirFile` appends an 8-byte checksum trailer over its encoded payload.
    #[derive(Debug, PartialEq, Eq)]
    pub enum MirFileFrameError {
        TooShort,
        EmptyPayload,
    }

    #[derive(Debug, PartialEq, Eq)]
    pub struct RattleMirFrame<'a> {
        pub payload: &'a [u8],
        pub stored_checksum: u64,
    }

    pub fn inspect_rattle_mir_frame(bytes: &[u8]) -> Result<RattleMirFrame<'_>, MirFileFrameError> {
        if bytes.len() < 8 {
            return Err(MirFileFrameError::TooShort);
        }
        let split = bytes.len() - 8;
        let (payload, trailer) = bytes.split_at(split);
        if payload.is_empty() {
            return Err(MirFileFrameError::EmptyPayload);
        }
        let mut sum_bytes = [0u8; 8];
        sum_bytes.copy_from_slice(trailer);
        Ok(RattleMirFrame {
            payload,
            stored_checksum: u64::from_le_bytes(sum_bytes),
        })
    }

    const PILOT_PROOF: &str = include_str!("../../specs_antt/src/LegalClauseModel.antt");

    // The pilot backend supports this closed, proved verdict grammar. Match the
    // complete definition and constant declarations before advertising release policy.
    pub fn pilot_proof_matches() -> bool {
        let definitions = PILOT_PROOF.lines()
            .map(|line| line.split("--").next().unwrap_or_default().trim())
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>().join(" ");
        for (name, value) in [
            ("THRESHOLD_HIGH_AMOUNT", PILOT_AMOUNT_THRESHOLD),
            ("MAX_GRACE_DAYS", u64::from(PILOT_GRACE_DAYS)),
            ("MAX_SAFE_AMOUNT", PILOT_MAX_SAFE_AMOUNT),
        ] {
            if !definitions.contains(&format!("abbrev pub {name} : ℕ {name} = {value} ")) {
                return false;
            }
        }
        let verdict = "abbrev pub eval_verdict_frame : FactFrame → VerdictFrame eval_verdict_frame f = \
            cond f.in_jurisdiction (cond f.has_exemption \
            (record { modality_code = 3; clause_id = 102; penalty_surcharge_cents = 0 }) \
            (cond (leb THRESHOLD_HIGH_AMOUNT f.amount_cents && ltb MAX_GRACE_DAYS f.delay_days) \
            (record { modality_code = 2; clause_id = 205; penalty_surcharge_cents = f.amount_cents / 20 }) \
            (cond (leb THRESHOLD_HIGH_AMOUNT f.amount_cents) \
            (record { modality_code = 1; clause_id = 201; penalty_surcharge_cents = 0 }) \
            (record { modality_code = 0; clause_id = 100; penalty_surcharge_cents = 0 })))) \
            (record { modality_code = 4; clause_id = 0; penalty_surcharge_cents = 0 }) pub ";
        definitions.contains(verdict)
    }

    pub const PILOT_AMOUNT_THRESHOLD: u64 = 10_000_000;
    pub const PILOT_GRACE_DAYS: u32 = 30;
    pub const PILOT_MAX_SAFE_AMOUNT: u64 = 1_000_000_000_000_000;

    impl MirModuleSpec {
        pub fn uses_frozen_pilot_policy(&self) -> bool {
            pilot_proof_matches() && *self == legal_engine_pilot_mir(
                self.pipeline_stages,
                PILOT_AMOUNT_THRESHOLD,
                PILOT_GRACE_DAYS,
                PILOT_MAX_SAFE_AMOUNT,
            )
        }

        pub fn policy_label(&self) -> &'static str {
            if self.uses_frozen_pilot_policy() {
                "spec-v1.0-frozen"
            } else {
                "experimental-unapproved"
            }
        }
    }

    /// Build the canonical legacy pilot MIR-HW specification corresponding to `crates/legal_engine/src/lib.rt`.
    pub fn legal_engine_pilot_mir(
        pipeline_stages: usize,
        threshold_high_amount: u64,
        max_grace_days: u32,
        max_safe_amount: u64,
    ) -> MirModuleSpec {
        MirModuleSpec {
            module_name: "legal_engine_core".to_string(),
            pipeline_stages,
            target_freq_mhz: 100,
            inputs: vec![
                MirField { name: "in_jurisdiction".into(), ty: MirScalarTy::Bool },
                MirField { name: "amount_cents".into(), ty: MirScalarTy::UInt(64) },
                MirField { name: "delay_days".into(), ty: MirScalarTy::UInt(32) },
                MirField { name: "has_exemption".into(), ty: MirScalarTy::Bool },
            ],
            outputs: vec![
                MirField { name: "modality_code".into(), ty: MirScalarTy::UInt(8) },
                MirField { name: "clause_id".into(), ty: MirScalarTy::UInt(16) },
                MirField { name: "penalty_surcharge_cents".into(), ty: MirScalarTy::UInt(64) },
            ],
            default_outputs: vec![
                ("modality_code".into(), MirExpr::ConstUInt { width: 8, value: 0 }),
                ("clause_id".into(), MirExpr::ConstUInt { width: 16, value: 100 }),
                ("penalty_surcharge_cents".into(), MirExpr::ConstUInt { width: 64, value: 0 }),
            ],
            rules: vec![
                MirBranchRule {
                    label: "OutOfScope".into(),
                    condition: MirExpr::Not(Box::new(MirExpr::Var("in_jurisdiction".into()))),
                    assignments: vec![
                        ("modality_code".into(), MirExpr::ConstUInt { width: 8, value: 4 }),
                        ("clause_id".into(), MirExpr::ConstUInt { width: 16, value: 0 }),
                        ("penalty_surcharge_cents".into(), MirExpr::ConstUInt { width: 64, value: 0 }),
                    ],
                },
                MirBranchRule {
                    label: "Exempt".into(),
                    condition: MirExpr::Var("has_exemption".into()),
                    assignments: vec![
                        ("modality_code".into(), MirExpr::ConstUInt { width: 8, value: 3 }),
                        ("clause_id".into(), MirExpr::ConstUInt { width: 16, value: 102 }),
                        ("penalty_surcharge_cents".into(), MirExpr::ConstUInt { width: 64, value: 0 }),
                    ],
                },
                MirBranchRule {
                    label: "Prohibited".into(),
                    condition: MirExpr::And(
                        Box::new(MirExpr::Cmp {
                            op: CmpOp::Ge,
                            lhs: Box::new(MirExpr::Var("amount_cents".into())),
                            rhs: Box::new(MirExpr::ConstUInt {
                                width: 64,
                                value: threshold_high_amount as u128,
                            }),
                        }),
                        Box::new(MirExpr::Cmp {
                            op: CmpOp::Gt,
                            lhs: Box::new(MirExpr::Var("delay_days".into())),
                            rhs: Box::new(MirExpr::ConstUInt {
                                width: 32,
                                value: max_grace_days as u128,
                            }),
                        }),
                    ),
                    assignments: vec![
                        ("modality_code".into(), MirExpr::ConstUInt { width: 8, value: 2 }),
                        ("clause_id".into(), MirExpr::ConstUInt { width: 16, value: 205 }),
                        (
                            "penalty_surcharge_cents".into(),
                            MirExpr::DivConst {
                                width: 64,
                                dividend: Box::new(MirExpr::Var("amount_cents".into())),
                                divisor: 20,
                                max_dividend: max_safe_amount,
                            },
                        ),
                    ],
                },
                MirBranchRule {
                    label: "Obligated".into(),
                    condition: MirExpr::Cmp {
                        op: CmpOp::Ge,
                        lhs: Box::new(MirExpr::Var("amount_cents".into())),
                        rhs: Box::new(MirExpr::ConstUInt {
                            width: 64,
                            value: threshold_high_amount as u128,
                        }),
                    },
                    assignments: vec![
                        ("modality_code".into(), MirExpr::ConstUInt { width: 8, value: 1 }),
                        ("clause_id".into(), MirExpr::ConstUInt { width: 16, value: 201 }),
                        ("penalty_surcharge_cents".into(), MirExpr::ConstUInt { width: 64, value: 0 }),
                    ],
                },
            ],
            luts: vec![MirConstantLut {
                name: "CLAUSE_RATE_BPS_LUT".into(),
                elem_width: 16,
                entries: vec![0, 0, 500, 0, 0], // Modality 2 -> 500 bps (5%)
            }],
            bounded_loops: vec![],
            max_safe_amount,
            threshold_high_amount,
            max_grace_days,
            contains_heap_alloc: false,
            contains_unbounded_loop: false,
            contains_extern_ffi: false,
            contains_recursion: false,
        }
    }
}
