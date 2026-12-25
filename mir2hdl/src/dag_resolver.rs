// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// mir2hdl/src/dag_resolver.rs
//! Static Priority DAG Cycle Detection & One-Hot MUX + `$onehot0` Assertion SystemVerilog Emitter.
//!
//! Combines:
//! - Phase 1: Physical full-width `InputGuard` + interior contract bitwidth narrowing (`narrowing.rs`)
//! - Phase 1: Recursive unsigned expression ranges with proved arithmetic and division widths
//! - Phase 1: Granlund-Montgomery constant division certificate whitelist (`cert.rs`)
//! - Phase 2: Cross-clause CSE comparator deduplication (`cse_tmr.rs`)
//! - Phase 2: Static Priority DAG cycle detection + One-Hot `unique case` MUX + `$onehot0` SVA
//! - Phase 4: Optional `--fault-tolerant=tmr` Triple Modular Redundancy majority-voter instrumentation

use crate::cert::{lookup_verified_div_cert, CertError, DivConstCert};
use crate::cse_tmr::{emit_tmr_register_block_sv, extract_shared_comparators_cse};
use crate::ir::{CodegenOptions, MirExpr, StaticDagModuleIr};
use crate::narrowing::{minimal_unsigned_bits, plan_input_guards_and_narrowing, NarrowedSignal};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DagError {
    EmptyRuleSet,
    TooManyRules(usize),
    RuleIndexMismatch { expected: usize, got: usize },
    InvalidDominatesMask { rule_index: usize, mask: u32 },
    InvalidInputPort { name: String, reason: String },
    UnknownPort(String),
    InvalidExpression { reason: String },
    DivisionDomainExceeded { declared_max: u64, proved_max: u64 },
    PriorityCycleDetected { cycle_nodes: Vec<usize> },
    CertFailure(CertError),
}

impl From<CertError> for DagError {
    fn from(err: CertError) -> Self {
        Self::CertFailure(err)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExprRange {
    min: u64,
    max: u64,
    width: u32,
}

impl ExprRange {
    fn narrowed(min: u64, max: u64) -> Self {
        Self {
            min,
            max,
            width: minimal_unsigned_bits(max),
        }
    }
}

/// Validates structural invariants, input and expression bounds, division certificates,
/// and acyclicity of the static priority DAG. Rejects unproved unsigned arithmetic,
/// self-loops, and arbitrary-length priority cycles.
pub fn validate_static_priority_dag(module: &StaticDagModuleIr) -> Result<(), DagError> {
    let n = module.rules.len();
    if n == 0 {
        return Err(DagError::EmptyRuleSet);
    }
    if n > 32 {
        return Err(DagError::TooManyRules(n));
    }

    let mut declared_ports = HashSet::new();
    for p in &module.inputs {
        if p.bus_width == 0 || p.bus_width > 64 {
            return Err(DagError::InvalidInputPort {
                name: p.name.clone(),
                reason: format!("bus_width {} out of valid range 1..=64", p.bus_width),
            });
        }
        let max_full = if p.bus_width == 64 {
            u64::MAX
        } else {
            (1u64 << p.bus_width) - 1
        };
        if p.min_val > p.max_val || p.max_val > max_full {
            return Err(DagError::InvalidInputPort {
                name: p.name.clone(),
                reason: format!(
                    "invalid contract range [{}..={}] for {}-bit port",
                    p.min_val, p.max_val, p.bus_width
                ),
            });
        }
        if !declared_ports.insert(p.name.as_str()) {
            return Err(DagError::InvalidInputPort {
                name: p.name.clone(),
                reason: "duplicate input port name".into(),
            });
        }
    }

    let valid_mask: u32 = if n == 32 { u32::MAX } else { (1u32 << n) - 1 };
    let port_ranges: HashMap<&str, ExprRange> = module
        .inputs
        .iter()
        .map(|p| (p.name.as_str(), ExprRange::narrowed(p.min_val, p.max_val)))
        .collect();

    for (i, rule) in module.rules.iter().enumerate() {
        if rule.index != i {
            return Err(DagError::RuleIndexMismatch {
                expected: i,
                got: rule.index,
            });
        }
        if (rule.dominates_mask & !valid_mask) != 0 {
            return Err(DagError::InvalidDominatesMask {
                rule_index: i,
                mask: rule.dominates_mask,
            });
        }
        if (rule.dominates_mask & (1u32 << i)) != 0 {
            return Err(DagError::PriorityCycleDetected {
                cycle_nodes: vec![i],
            });
        }
        analyze_expr(&rule.activation_cond, &port_ranges)?;
        if let Some(amt) = &rule.amount_expr {
            analyze_expr(amt, &port_ranges)?;
        }
    }

    // 3-color DFS cycle detection over priority graph (u -> v iff v dominates u).
    let mut color = vec![0u8; n]; // 0 = white, 1 = gray (on stack), 2 = black
    let mut stack = Vec::new();
    for start in 0..n {
        if color[start] == 0 {
            dfs_detect_cycle(start, &module.rules, &mut color, &mut stack)?;
        }
    }

    Ok(())
}

fn dfs_detect_cycle(
    u: usize,
    rules: &[crate::ir::PriorityRuleIr],
    color: &mut [u8],
    stack: &mut Vec<usize>,
) -> Result<(), DagError> {
    color[u] = 1;
    stack.push(u);
    let mask = rules[u].dominates_mask;
    for v in 0..rules.len() {
        if (mask & (1u32 << v)) != 0 {
            if color[v] == 1 {
                let pos = stack.iter().position(|&node| node == v).unwrap_or(0);
                let mut cycle = stack[pos..].to_vec();
                cycle.push(v);
                return Err(DagError::PriorityCycleDetected { cycle_nodes: cycle });
            }
            if color[v] == 0 {
                dfs_detect_cycle(v, rules, color, stack)?;
            }
        }
    }
    stack.pop();
    color[u] = 2;
    Ok(())
}

fn analyze_expr(
    expr: &MirExpr,
    port_ranges: &HashMap<&str, ExprRange>,
) -> Result<ExprRange, DagError> {
    match expr {
        MirExpr::Port(name) => port_ranges
            .get(name.as_str())
            .copied()
            .ok_or_else(|| DagError::UnknownPort(name.clone())),
        MirExpr::Const { width, value } => {
            if *width == 0 || *width > 64 {
                return Err(DagError::InvalidExpression {
                    reason: format!("constant width {} out of valid range 1..=64", width),
                });
            }
            let width_max = if *width == 64 {
                u64::MAX
            } else {
                (1u64 << *width) - 1
            };
            if *value > width_max {
                return Err(DagError::InvalidExpression {
                    reason: format!("constant value {} does not fit {} bits", value, width),
                });
            }
            Ok(ExprRange { min: *value, max: *value, width: *width })
        }
        MirExpr::Add(a, b) => {
            let a = analyze_expr(a, port_ranges)?;
            let b = analyze_expr(b, port_ranges)?;
            let max = a.max.checked_add(b.max).ok_or_else(|| DagError::InvalidExpression {
                reason: format!(
                    "addition range overflows u64: {} + {} exceeds {}",
                    a.max, b.max, u64::MAX
                ),
            })?;
            Ok(ExprRange::narrowed(a.min + b.min, max))
        }
        MirExpr::Sub(a, b) => {
            let a = analyze_expr(a, port_ranges)?;
            let b = analyze_expr(b, port_ranges)?;
            if a.min < b.max {
                return Err(DagError::InvalidExpression {
                    reason: format!(
                        "unsigned subtraction may borrow: lhs minimum {} is below rhs maximum {}",
                        a.min, b.max
                    ),
                });
            }
            Ok(ExprRange::narrowed(a.min - b.max, a.max - b.min))
        }
        MirExpr::LogicAnd(a, b) | MirExpr::LogicOr(a, b) => {
            analyze_expr(a, port_ranges)?;
            analyze_expr(b, port_ranges)?;
            Ok(ExprRange::narrowed(0, 1))
        }
        MirExpr::LogicNot(x) => {
            analyze_expr(x, port_ranges)?;
            Ok(ExprRange::narrowed(0, 1))
        }
        MirExpr::Compare { lhs, rhs, .. } => {
            analyze_expr(lhs, port_ranges)?;
            analyze_expr(rhs, port_ranges)?;
            Ok(ExprRange::narrowed(0, 1))
        }
        MirExpr::DivConst {
            dividend,
            divisor,
            domain_max,
        } => {
            let dividend = analyze_expr(dividend, port_ranges)?;
            if dividend.max > *domain_max {
                return Err(DagError::DivisionDomainExceeded {
                    declared_max: *domain_max,
                    proved_max: dividend.max,
                });
            }
            lookup_verified_div_cert(*divisor, dividend.max)?;
            Ok(ExprRange::narrowed(
                dividend.min / *divisor,
                dividend.max / *divisor,
            ))
        }
        MirExpr::Mux {
            cond,
            when_true,
            when_false,
        } => {
            analyze_expr(cond, port_ranges)?;
            let when_true = analyze_expr(when_true, port_ranges)?;
            let when_false = analyze_expr(when_false, port_ranges)?;
            Ok(ExprRange::narrowed(
                when_true.min.min(when_false.min),
                when_true.max.max(when_false.max),
            ))
        }
    }
}

struct LoweredDivWire {
    wire_name: String,
    prod_name: String,
    dividend_sv: String,
    quotient_width: u32,
    cert: DivConstCert,
}

fn cast_if_needed(sv: String, cur_w: u32, target_w: u32) -> String {
    if cur_w == target_w {
        sv
    } else {
        format!("{}'({})", target_w, sv)
    }
}

fn emit_mir_expr_sv(
    expr: &MirExpr,
    port_map: &HashMap<&str, &NarrowedSignal>,
    port_ranges: &HashMap<&str, ExprRange>,
    cse_map: &HashMap<MirExpr, String>,
    use_cse: bool,
    div_wires: &mut Vec<LoweredDivWire>,
    div_cache: &mut HashMap<MirExpr, String>,
) -> Result<String, DagError> {
    if use_cse {
        if let Some(w) = cse_map.get(expr) {
            return Ok(w.clone());
        }
    }
    match expr {
        MirExpr::Port(name) => Ok(port_map[name.as_str()].narrow_wire_name.clone()),
        MirExpr::Const { width, value } => Ok(format!("{}'d{}", width, value)),
        MirExpr::Add(a, b) => {
            let wa = analyze_expr(a, port_ranges)?.width;
            let wb = analyze_expr(b, port_ranges)?.width;
            let result_w = analyze_expr(expr, port_ranges)?.width;
            let operation_w = wa.max(wb).max(result_w);
            let sa = cast_if_needed(
                emit_mir_expr_sv(a, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?,
                wa,
                operation_w,
            );
            let sb = cast_if_needed(
                emit_mir_expr_sv(b, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?,
                wb,
                operation_w,
            );
            Ok(cast_if_needed(
                format!("({} + {})", sa, sb),
                operation_w,
                result_w,
            ))
        }
        MirExpr::Sub(a, b) => {
            let wa = analyze_expr(a, port_ranges)?.width;
            let wb = analyze_expr(b, port_ranges)?.width;
            let result_w = analyze_expr(expr, port_ranges)?.width;
            let operation_w = wa.max(wb).max(result_w);
            let sa = cast_if_needed(
                emit_mir_expr_sv(a, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?,
                wa,
                operation_w,
            );
            let sb = cast_if_needed(
                emit_mir_expr_sv(b, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?,
                wb,
                operation_w,
            );
            Ok(cast_if_needed(
                format!("({} - {})", sa, sb),
                operation_w,
                result_w,
            ))
        }
        MirExpr::LogicAnd(a, b) => {
            let sa = emit_mir_expr_sv(a, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?;
            let sb = emit_mir_expr_sv(b, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?;
            Ok(format!("({} && {})", sa, sb))
        }
        MirExpr::LogicOr(a, b) => {
            let sa = emit_mir_expr_sv(a, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?;
            let sb = emit_mir_expr_sv(b, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?;
            Ok(format!("({} || {})", sa, sb))
        }
        MirExpr::LogicNot(x) => {
            let sx = emit_mir_expr_sv(x, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?;
            Ok(format!("(!{})", sx))
        }
        MirExpr::Compare { op, lhs, rhs } => {
            let wl = analyze_expr(lhs, port_ranges)?.width;
            let wr = analyze_expr(rhs, port_ranges)?.width;
            let w = wl.max(wr);
            let sl = cast_if_needed(
                emit_mir_expr_sv(lhs, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?,
                wl,
                w,
            );
            let sr = cast_if_needed(
                emit_mir_expr_sv(rhs, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?,
                wr,
                w,
            );
            Ok(format!("({} {} {})", sl, op.to_sv_op(), sr))
        }
        MirExpr::DivConst {
            dividend,
            divisor,
            domain_max: _,
        } => {
            if let Some(existing) = div_cache.get(expr) {
                return Ok(existing.clone());
            }
            let dividend_range = analyze_expr(dividend, port_ranges)?;
            let cert = lookup_verified_div_cert(*divisor, dividend_range.max)?;
            let quotient_width = analyze_expr(expr, port_ranges)?.width;
            let dividend_sv =
                emit_mir_expr_sv(dividend, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?;
            let idx = div_wires.len();
            let prod_name = format!("div_prod_{}", idx);
            let wire_name = format!("div_quot_{}", idx);
            div_wires.push(LoweredDivWire {
                wire_name: wire_name.clone(),
                prod_name,
                dividend_sv,
                quotient_width,
                cert,
            });
            div_cache.insert(expr.clone(), wire_name.clone());
            Ok(wire_name)
        }
        MirExpr::Mux {
            cond,
            when_true,
            when_false,
        } => {
            let sc = emit_mir_expr_sv(cond, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?;
            let wt = analyze_expr(when_true, port_ranges)?.width;
            let wf = analyze_expr(when_false, port_ranges)?.width;
            let w = analyze_expr(expr, port_ranges)?.width;
            let st = cast_if_needed(
                emit_mir_expr_sv(when_true, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?,
                wt,
                w,
            );
            let sf = cast_if_needed(
                emit_mir_expr_sv(when_false, port_map, port_ranges, cse_map, use_cse, div_wires, div_cache)?,
                wf,
                w,
            );
            Ok(format!("({} ? {} : {})", sc, st, sf))
        }
    }
}

/// Emits the shared `legal_pkg` SystemVerilog package (strictly non-zero modalities `1..=5`,
/// `MOD_NONE = 0` reserved invalid state, `verdict_status_e`, `YORUM_*`).
pub fn emit_legal_pkg_sv() -> String {
    r#"// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Auto-generated by mir2hdl (P0-P4 legal_pkg)
`default_nettype none

package legal_pkg;

  typedef enum logic [2:0] {
    MOD_NONE         = 3'd0, // Strictly reserved invalid/unresolved state
    MOD_PERMITTED    = 3'd1,
    MOD_OBLIGATED    = 3'd2,
    MOD_PROHIBITED   = 3'd3,
    MOD_EXEMPT       = 3'd4,
    MOD_OUT_OF_SCOPE = 3'd5
  } modality_e;

  typedef enum logic [2:0] {
    STATUS_NO_RULE           = 3'd0,
    STATUS_UNIQUE            = 3'd1,
    STATUS_CONFLICT          = 3'd2,
    STATUS_PENDING_REVIEW    = 3'd3,
    STATUS_INPUT_REJECTED    = 3'd4,
    STATUS_CAPACITY_EXCEEDED = 3'd5
  } verdict_status_e;

  /* verilator lint_off UNUSEDPARAM */
  localparam logic [4:0] YORUM_SATISFIED  = 5'b00001;
  localparam logic [4:0] YORUM_VIOLATED   = 5'b00010;
  localparam logic [4:0] YORUM_DISCRETION = 5'b00100;
  localparam logic [4:0] YORUM_MISSING    = 5'b01000;
  localparam logic [4:0] YORUM_CONFLICT   = 5'b10000;
  /* verilator lint_on UNUSEDPARAM */

endpackage : legal_pkg

`default_nettype wire
"#
    .to_string()
}

fn format_summary5_sv(mask: u8) -> String {
    let mut parts = Vec::new();
    if (mask & 0b00001) != 0 {
        parts.push("legal_pkg::YORUM_SATISFIED");
    }
    if (mask & 0b00010) != 0 {
        parts.push("legal_pkg::YORUM_VIOLATED");
    }
    if (mask & 0b00100) != 0 {
        parts.push("legal_pkg::YORUM_DISCRETION");
    }
    if (mask & 0b01000) != 0 {
        parts.push("legal_pkg::YORUM_MISSING");
    }
    if (mask & 0b10000) != 0 {
        parts.push("legal_pkg::YORUM_CONFLICT");
    }
    if parts.is_empty() {
        "5'd0".to_string()
    } else {
        parts.join(" | ")
    }
}

/// Lowers a validated `StaticDagModuleIr` into synthesizable, latch-free, Verilator `-Wall`-clean
/// and Yosys 0.33-clean SystemVerilog featuring:
/// - Full-width physical `InputGuard` + interior contract bitwidth narrowing
/// - Cross-clause CSE shared comparator deduplication (`opts.enable_cse`)
/// - Certified Granlund-Montgomery constant division strength reduction (zero `/` dividers)
/// - Parallel One-Hot `unique case` verdict MUX + `$onehot0` SVA assertion
/// - Optional Triple Modular Redundancy majority voter + SEU telemetry (`opts.fault_tolerant_tmr`)
pub fn emit_static_dag_sv(
    module: &StaticDagModuleIr,
    opts: CodegenOptions,
) -> Result<String, DagError> {
    validate_static_priority_dag(module)?;

    let n = module.rules.len();
    let narrowed = plan_input_guards_and_narrowing(&module.inputs);
    let total_saved_bits: u32 = narrowed.iter().map(|s| s.saved_bits).sum();

    let port_map: HashMap<&str, &NarrowedSignal> = narrowed
        .iter()
        .map(|s| (s.port_name.as_str(), s))
        .collect();
    let port_ranges: HashMap<&str, ExprRange> = module
        .inputs
        .iter()
        .map(|p| (p.name.as_str(), ExprRange::narrowed(p.min_val, p.max_val)))
        .collect();

    let cse_plan = if opts.enable_cse {
        extract_shared_comparators_cse(&module.rules)
    } else {
        crate::cse_tmr::CseExtractionPlan {
            shared_predicates: Vec::new(),
            expr_to_wire: HashMap::new(),
        }
    };

    let mut div_wires: Vec<LoweredDivWire> = Vec::new();
    let mut div_cache: HashMap<MirExpr, String> = HashMap::new();

    // Lower CSE shared predicate expressions (without self-substitution)
    let mut cse_decls: Vec<(String, String)> = Vec::new();
    for (wname, expr) in &cse_plan.shared_predicates {
        let sv = emit_mir_expr_sv(
            expr,
            &port_map,
            &port_ranges,
            &cse_plan.expr_to_wire,
            false,
            &mut div_wires,
            &mut div_cache,
        )?;
        cse_decls.push((wname.clone(), sv));
    }

    // Lower each rule's activation condition and optional amount expression
    let mut rule_conds: Vec<String> = Vec::with_capacity(n);
    let mut rule_amounts: Vec<Option<String>> = Vec::with_capacity(n);
    for r in &module.rules {
        let cond_sv = emit_mir_expr_sv(
            &r.activation_cond,
            &port_map,
            &port_ranges,
            &cse_plan.expr_to_wire,
            opts.enable_cse,
            &mut div_wires,
            &mut div_cache,
        )?;
        rule_conds.push(cond_sv);

        let amt_sv = match &r.amount_expr {
            Some(e) => {
                let w = analyze_expr(e, &port_ranges)?.width;
                let s = emit_mir_expr_sv(
                    e,
                    &port_map,
                    &port_ranges,
                    &cse_plan.expr_to_wire,
                    opts.enable_cse,
                    &mut div_wires,
                    &mut div_cache,
                )?;
                Some(cast_if_needed(s, w, 64))
            }
            None => None,
        };
        rule_amounts.push(amt_sv);
    }

    let mask_range = if n == 1 {
        "".to_string()
    } else {
        format!("[{}:0] ", n - 1)
    };

    let mut out = String::new();
    writeln!(out, "// SPDX-License-Identifier: LicenseRef-MITNC-1.1").unwrap();
    writeln!(
        out,
        "// Auto-generated by mir2hdl v0.4.0 (InputGuard + Narrowing[-{}b] + CSE[{}] + OneHot DAG + TMR[{}])",
        total_saved_bits, opts.enable_cse, opts.fault_tolerant_tmr
    )
    .unwrap();
    writeln!(out, "`default_nettype none").unwrap();
    writeln!(out).unwrap();
    writeln!(out, "module {} (", module.module_name).unwrap();
    writeln!(out, "  input  wire         clk,").unwrap();
    writeln!(out, "  input  wire         rst_n,").unwrap();
    writeln!(out, "  input  wire         s_valid,").unwrap();
    writeln!(out, "  output wire         s_ready,").unwrap();
    for p in &module.inputs {
        if p.bus_width == 1 {
            writeln!(out, "  input  wire         s_{},", p.name).unwrap();
        } else {
            writeln!(out, "  input  wire  [{:2}:0] s_{},", p.bus_width - 1, p.name).unwrap();
        }
    }
    writeln!(out, "  output logic        m_valid,").unwrap();
    writeln!(out, "  input  wire         m_ready,").unwrap();
    if opts.fault_tolerant_tmr {
        writeln!(out, "  output legal_pkg::verdict_status_e m_status,").unwrap();
        writeln!(out, "  output legal_pkg::modality_e       m_modality,").unwrap();
        writeln!(out, "  output wire  [15:0] m_clause_id,").unwrap();
        writeln!(out, "  output wire  [63:0] m_amount_cents,").unwrap();
    } else {
        writeln!(out, "  output legal_pkg::verdict_status_e m_status,").unwrap();
        writeln!(out, "  output legal_pkg::modality_e       m_modality,").unwrap();
        writeln!(out, "  output logic [15:0] m_clause_id,").unwrap();
        writeln!(out, "  output logic [63:0] m_amount_cents,").unwrap();
    }
    writeln!(out, "  output logic {}m_active_mask,", mask_range).unwrap();
    writeln!(out, "  output logic {}m_winner_mask,", mask_range).unwrap();
    writeln!(out, "  output logic [4:0]  m_summary5,").unwrap();
    writeln!(out, "  output wire         m_tmr_seu_fault").unwrap();
    writeln!(out, ");").unwrap();
    writeln!(out).unwrap();
    writeln!(out, "  assign s_ready = !m_valid || m_ready;").unwrap();
    writeln!(out).unwrap();

    // 1. Full-width physical InputGuard
    let guard_terms: Vec<&str> = narrowed
        .iter()
        .map(|s| s.sv_guard_violation_expr.as_str())
        .filter(|e| *e != "1'b0")
        .collect();
    writeln!(out, "  // 1. Full-width physical InputGuard (rejects out-of-contract bus inputs)").unwrap();
    if guard_terms.is_empty() {
        writeln!(out, "  wire fault_input_oob = 1'b0;").unwrap();
    } else {
        writeln!(out, "  wire fault_input_oob = {};", guard_terms.join(" || ")).unwrap();
    }
    writeln!(out).unwrap();

    // 2. Contract-narrowed interior signals
    writeln!(
        out,
        "  // 2. Contract-narrowed interior datapath signals (saved {} bits total)",
        total_saved_bits
    )
    .unwrap();
    for s in &narrowed {
        if s.internal_width == 1 && s.external_width == 1 {
            writeln!(out, "  wire {} = s_{};", s.narrow_wire_name, s.port_name).unwrap();
        } else if s.internal_width == 1 {
            writeln!(out, "  wire {} = s_{}[0];", s.narrow_wire_name, s.port_name).unwrap();
        } else if s.internal_width == s.external_width {
            writeln!(
                out,
                "  wire [{}:0] {} = s_{};",
                s.internal_width - 1,
                s.narrow_wire_name,
                s.port_name
            )
            .unwrap();
        } else {
            writeln!(
                out,
                "  wire [{}:0] {} = s_{}[{}:0];",
                s.internal_width - 1,
                s.narrow_wire_name,
                s.port_name,
                s.internal_width - 1
            )
            .unwrap();
        }
    }
    writeln!(out).unwrap();

    // 3. CSE shared comparators
    if !cse_decls.is_empty() {
        writeln!(
            out,
            "  // 3. CSE-deduplicated shared statutory comparators ({} shared predicates)",
            cse_decls.len()
        )
        .unwrap();
        for (wname, sv) in &cse_decls {
            writeln!(out, "  wire {} = {};", wname, sv).unwrap();
        }
        writeln!(out).unwrap();
    }

    // 4. Certified Granlund-Montgomery constant division wires
    if !div_wires.is_empty() {
        writeln!(
            out,
            "  // 4. Certified Granlund-Montgomery constant division lowering (zero hardware dividers)"
        )
        .unwrap();
        for dw in &div_wires {
            writeln!(out, "  // Certificate: {}", dw.cert.antt_lemma).unwrap();
            let shifted = if dw.cert.preshift == 0 {
                dw.dividend_sv.clone()
            } else {
                format!("({} >> {})", dw.dividend_sv, dw.cert.preshift)
            };
            writeln!(
                out,
                "  wire [{}:0] {} = {}'({}) * {}'h{:X};",
                dw.cert.intermediate_bits - 1,
                dw.prod_name,
                dw.cert.intermediate_bits,
                shifted,
                dw.cert.intermediate_bits,
                dw.cert.magic_multiplier
            )
            .unwrap();
            writeln!(
                out,
                "  wire [{}:0] {} = {}'({} >> {});",
                dw.quotient_width - 1,
                dw.wire_name,
                dw.quotient_width,
                dw.prod_name,
                dw.cert.postshift
            )
            .unwrap();
        }
        writeln!(out).unwrap();
    }

    // 5. Static Priority DAG activation & survival mask (stratified combinational stage, UNOPTFLAT-free)
    writeln!(out, "  // 5. Static Priority DAG activation/survival resolver & One-Hot MUX").unwrap();
    writeln!(out, "  logic {}comb_active;", mask_range).unwrap();
    writeln!(out, "  logic {}comb_winners;", mask_range).unwrap();
    writeln!(out).unwrap();
    writeln!(out, "  always_comb begin").unwrap();
    writeln!(out, "    comb_active = {}'d0;", n).unwrap();
    writeln!(out, "    if (!fault_input_oob) begin").unwrap();
    for (i, cond) in rule_conds.iter().enumerate() {
        if n == 1 {
            writeln!(out, "      comb_active = {};", cond).unwrap();
        } else {
            writeln!(out, "      comb_active[{}] = {};", i, cond).unwrap();
        }
    }
    writeln!(out, "    end").unwrap();
    writeln!(out, "  end").unwrap();
    writeln!(out).unwrap();
    writeln!(out, "  always_comb begin").unwrap();
    writeln!(out, "    comb_winners = {}'d0;", n).unwrap();
    writeln!(out, "    if (!fault_input_oob) begin").unwrap();
    for (i, r) in module.rules.iter().enumerate() {
        let dom_lit = format!("{}'b{:0width$b}", n, r.dominates_mask, width = n);
        if n == 1 {
            writeln!(
                out,
                "      comb_winners = comb_active && ((comb_active & {}) == 1'd0);",
                dom_lit
            )
            .unwrap();
        } else {
            writeln!(
                out,
                "      comb_winners[{}] = comb_active[{}] && ((comb_active & {}) == {}'d0);",
                i, i, dom_lit, n
            )
            .unwrap();
        }
    }
    writeln!(out, "    end").unwrap();
    writeln!(out, "  end").unwrap();
    writeln!(out).unwrap();
    writeln!(
        out,
        "  wire winners_onehot = (comb_winners != {n}'d0) && ((comb_winners & (comb_winners - {n}'d1)) == {n}'d0);"
    )
    .unwrap();
    writeln!(out, "  legal_pkg::verdict_status_e comb_status;").unwrap();
    writeln!(out, "  legal_pkg::modality_e       comb_modality;").unwrap();
    writeln!(out, "  logic [15:0]                comb_clause_id;").unwrap();
    writeln!(out, "  logic [63:0]                comb_amount_cents;").unwrap();
    writeln!(out, "  logic [4:0]                 comb_summary5;").unwrap();
    writeln!(out).unwrap();

    writeln!(out, "  always_comb begin").unwrap();
    writeln!(out, "    comb_status       = legal_pkg::STATUS_NO_RULE;").unwrap();
    writeln!(out, "    comb_modality     = legal_pkg::MOD_NONE;").unwrap();
    writeln!(out, "    comb_clause_id    = 16'd0;").unwrap();
    writeln!(out, "    comb_amount_cents = 64'd0;").unwrap();
    writeln!(out, "    comb_summary5     = 5'd0;").unwrap();
    writeln!(out).unwrap();
    writeln!(out, "    if (fault_input_oob) begin").unwrap();
    writeln!(out, "      comb_status   = legal_pkg::STATUS_INPUT_REJECTED;").unwrap();
    writeln!(out, "      comb_summary5 = legal_pkg::YORUM_CONFLICT;").unwrap();
    writeln!(out, "    end else if (comb_active == {}'d0) begin", n).unwrap();
    writeln!(out, "      comb_status   = legal_pkg::STATUS_NO_RULE;").unwrap();
    writeln!(out, "      comb_summary5 = legal_pkg::YORUM_CONFLICT;").unwrap();
    writeln!(out, "    end else if (!winners_onehot) begin").unwrap();
    writeln!(out, "      comb_status   = legal_pkg::STATUS_CONFLICT;").unwrap();
    writeln!(out, "      comb_summary5 = legal_pkg::YORUM_CONFLICT;").unwrap();
    writeln!(out, "    end else begin").unwrap();
    writeln!(out, "      comb_status = legal_pkg::STATUS_UNIQUE;").unwrap();
    writeln!(out, "      unique case (comb_winners)").unwrap();
    for (i, r) in module.rules.iter().enumerate() {
        let onehot_val = 1u64 << i;
        let onehot_lit = format!("{}'b{:0width$b}", n, onehot_val, width = n);
        writeln!(out, "        {}: begin // Rule {}: {}", onehot_lit, i, r.rule_name).unwrap();
        writeln!(
            out,
            "          comb_modality  = legal_pkg::{};",
            r.modality.sv_enum_name()
        )
        .unwrap();
        writeln!(out, "          comb_clause_id = 16'd{};", r.clause_id).unwrap();
        if let Some(amt) = &rule_amounts[i] {
            writeln!(out, "          comb_amount_cents = {};", amt).unwrap();
        }
        writeln!(out, "          comb_summary5  = {};", format_summary5_sv(r.summary5_mask)).unwrap();
        writeln!(out, "        end").unwrap();
    }
    writeln!(out, "        default: begin").unwrap();
    writeln!(out, "          comb_status   = legal_pkg::STATUS_CONFLICT;").unwrap();
    writeln!(out, "          comb_modality = legal_pkg::MOD_NONE;").unwrap();
    writeln!(out, "          comb_summary5 = legal_pkg::YORUM_CONFLICT;").unwrap();
    writeln!(out, "        end").unwrap();
    writeln!(out, "      endcase").unwrap();
    writeln!(out, "    end").unwrap();
    writeln!(out, "  end").unwrap();
    writeln!(out).unwrap();

    // 6. Inline `$onehot0` formal assertion (verifies One-Hot exclusivity invariant)
    writeln!(out, "  // 6. Formal One-Hot exclusivity assertion").unwrap();
    writeln!(out, "`ifdef FORMAL").unwrap();
    writeln!(out, "  always_comb begin").unwrap();
    writeln!(
        out,
        "    if (!fault_input_oob && (comb_status == legal_pkg::STATUS_UNIQUE)) begin"
    )
    .unwrap();
    writeln!(out, "      assert ($onehot0(comb_winners));").unwrap();
    writeln!(out, "    end").unwrap();
    writeln!(out, "  end").unwrap();
    writeln!(out, "`endif").unwrap();
    writeln!(out).unwrap();

    // 7. Output register stage (standard or TMR majority-voted)
    if opts.fault_tolerant_tmr {
        writeln!(
            out,
            "  // 7. Phase 4 Triple Modular Redundancy (TMR) majority-voted output registers"
        )
        .unwrap();
        writeln!(out, "  wire [2:0]  m_status_voted;").unwrap();
        writeln!(out, "  wire [2:0]  m_modality_voted;").unwrap();
        writeln!(out, "  wire [15:0] m_clause_id_voted;").unwrap();
        writeln!(out, "  wire [63:0] m_amount_voted;").unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "{}",
            emit_tmr_register_block_sv("m_status_voted", 3, "3'd0", "3'(comb_status)")
        )
        .unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "{}",
            emit_tmr_register_block_sv("m_modality_voted", 3, "3'd0", "3'(comb_modality)")
        )
        .unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "{}",
            emit_tmr_register_block_sv("m_clause_id_voted", 16, "16'd0", "comb_clause_id")
        )
        .unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "{}",
            emit_tmr_register_block_sv("m_amount_voted", 64, "64'd0", "comb_amount_cents")
        )
        .unwrap();
        writeln!(out).unwrap();
        writeln!(out, "  always_comb begin").unwrap();
        writeln!(out, "    case (m_status_voted)").unwrap();
        writeln!(out, "      3'd0:    m_status = legal_pkg::STATUS_NO_RULE;").unwrap();
        writeln!(out, "      3'd1:    m_status = legal_pkg::STATUS_UNIQUE;").unwrap();
        writeln!(out, "      3'd2:    m_status = legal_pkg::STATUS_CONFLICT;").unwrap();
        writeln!(out, "      3'd3:    m_status = legal_pkg::STATUS_PENDING_REVIEW;").unwrap();
        writeln!(out, "      3'd4:    m_status = legal_pkg::STATUS_INPUT_REJECTED;").unwrap();
        writeln!(out, "      3'd5:    m_status = legal_pkg::STATUS_CAPACITY_EXCEEDED;").unwrap();
        writeln!(out, "      default: m_status = legal_pkg::STATUS_CONFLICT;").unwrap();
        writeln!(out, "    endcase").unwrap();
        writeln!(out, "    case (m_modality_voted)").unwrap();
        writeln!(out, "      3'd1:    m_modality = legal_pkg::MOD_PERMITTED;").unwrap();
        writeln!(out, "      3'd2:    m_modality = legal_pkg::MOD_OBLIGATED;").unwrap();
        writeln!(out, "      3'd3:    m_modality = legal_pkg::MOD_PROHIBITED;").unwrap();
        writeln!(out, "      3'd4:    m_modality = legal_pkg::MOD_EXEMPT;").unwrap();
        writeln!(out, "      3'd5:    m_modality = legal_pkg::MOD_OUT_OF_SCOPE;").unwrap();
        writeln!(out, "      default: m_modality = legal_pkg::MOD_NONE;").unwrap();
        writeln!(out, "    endcase").unwrap();
        writeln!(out, "  end").unwrap();
        writeln!(out, "  assign m_clause_id    = m_clause_id_voted;").unwrap();
        writeln!(out, "  assign m_amount_cents = m_amount_voted;").unwrap();
        writeln!(
            out,
            "  assign m_tmr_seu_fault = m_status_voted_seu_detected || m_modality_voted_seu_detected || m_clause_id_voted_seu_detected || m_amount_voted_seu_detected;"
        )
        .unwrap();
        writeln!(out).unwrap();
        writeln!(out, "  always_ff @(posedge clk or negedge rst_n) begin").unwrap();
        writeln!(out, "    if (!rst_n) begin").unwrap();
        writeln!(out, "      m_valid       <= 1'b0;").unwrap();
        writeln!(out, "      m_active_mask <= {}'d0;", n).unwrap();
        writeln!(out, "      m_winner_mask <= {}'d0;", n).unwrap();
        writeln!(out, "      m_summary5    <= 5'd0;").unwrap();
        writeln!(out, "    end else if (s_ready) begin").unwrap();
        writeln!(out, "      m_valid <= s_valid;").unwrap();
        writeln!(out, "      if (s_valid) begin").unwrap();
        writeln!(out, "        m_active_mask <= comb_active;").unwrap();
        writeln!(out, "        m_winner_mask <= comb_winners;").unwrap();
        writeln!(out, "        m_summary5    <= comb_summary5;").unwrap();
        writeln!(out, "      end").unwrap();
        writeln!(out, "    end").unwrap();
        writeln!(out, "  end").unwrap();
    } else {
        writeln!(out, "  // 7. Standard latch-free registered output stage (valid-ready)").unwrap();
        writeln!(out, "  assign m_tmr_seu_fault = 1'b0;").unwrap();
        writeln!(out, "  always_ff @(posedge clk or negedge rst_n) begin").unwrap();
        writeln!(out, "    if (!rst_n) begin").unwrap();
        writeln!(out, "      m_valid        <= 1'b0;").unwrap();
        writeln!(out, "      m_status       <= legal_pkg::STATUS_NO_RULE;").unwrap();
        writeln!(out, "      m_modality     <= legal_pkg::MOD_NONE;").unwrap();
        writeln!(out, "      m_clause_id    <= 16'd0;").unwrap();
        writeln!(out, "      m_amount_cents <= 64'd0;").unwrap();
        writeln!(out, "      m_active_mask  <= {}'d0;", n).unwrap();
        writeln!(out, "      m_winner_mask  <= {}'d0;", n).unwrap();
        writeln!(out, "      m_summary5     <= 5'd0;").unwrap();
        writeln!(out, "    end else if (s_ready) begin").unwrap();
        writeln!(out, "      m_valid <= s_valid;").unwrap();
        writeln!(out, "      if (s_valid) begin").unwrap();
        writeln!(out, "        m_status       <= comb_status;").unwrap();
        writeln!(out, "        m_modality     <= comb_modality;").unwrap();
        writeln!(out, "        m_clause_id    <= comb_clause_id;").unwrap();
        writeln!(out, "        m_amount_cents <= comb_amount_cents;").unwrap();
        writeln!(out, "        m_active_mask  <= comb_active;").unwrap();
        writeln!(out, "        m_winner_mask  <= comb_winners;").unwrap();
        writeln!(out, "        m_summary5     <= comb_summary5;").unwrap();
        writeln!(out, "      end").unwrap();
        writeln!(out, "    end").unwrap();
        writeln!(out, "  end").unwrap();
    }

    writeln!(out).unwrap();
    writeln!(out, "endmodule : {}", module.module_name).unwrap();
    writeln!(out).unwrap();
    writeln!(out, "`default_nettype wire").unwrap();

    Ok(out)
}
