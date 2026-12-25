//! Compiler Passes for mir2hdl (Steps 052-057):
//! 1. Synthesizability Gate (rejects heap, unbounded loops, extern FFI, recursion, bad widths, div-by-0)
//! 2. Static Loop Unroller (expands bounded loops to SSA adder trees)
//! 3. Constant Division Strength Reduction (lowers `/ 20` -> `((x >> 2) * 225179981368525) >> 50` proved in AnTT)
//! 4. Bit-Packing Layout Pass (generates exact packed bit offsets for host/FPGA agreement)
//! 5. Timing Estimator & Pipeline Planner

use crate::ir::legacy::{
    MirBranchRule, MirExpr, MirModuleSpec, PackedFieldOffset, RegisterBitMap,
};
use std::collections::HashSet;

pub const DIV20_MAGIC: u64 = 225_179_981_368_525;
pub const DIV20_PRE_SHIFT: u16 = 2;
pub const DIV20_POST_SHIFT: u16 = 50;
pub const DIV20_PROVED_MAX: u64 = 1_000_000_000_000_000;

#[derive(Debug, PartialEq, Eq)]
pub enum LoweringError {
    HeapAllocationForbidden,
    UnboundedLoopForbidden,
    ExternFfiForbidden,
    RecursionForbidden,
    InvalidZeroBitWidth(String),
    ExcessiveBitWidth(String, u16),
    DivisionByZeroForbidden,
    UnprovedConstantDivisor { divisor: u64, max_dividend: u64 },
    InvalidPipelineStages(usize),
    BoundedLoopExceedsLimit { name: String, items: usize, limit: usize },
    UnknownOutputField(String),
    UnsupportedPilotMir,
    PilotSpecificationMismatch,
    PreloweredExpressionForbidden,
}

/// Pass 1 (Step 052): Synthesizability Gate — statically rejects any non-synthesizable Rattle construct.
pub fn check_synthesizable_subset(spec: &MirModuleSpec) -> Result<(), LoweringError> {
    if spec.contains_heap_alloc {
        return Err(LoweringError::HeapAllocationForbidden);
    }
    if spec.contains_unbounded_loop {
        return Err(LoweringError::UnboundedLoopForbidden);
    }
    if spec.contains_extern_ffi {
        return Err(LoweringError::ExternFfiForbidden);
    }
    if spec.contains_recursion {
        return Err(LoweringError::RecursionForbidden);
    }
    if spec.pipeline_stages == 0 || spec.pipeline_stages > 4 {
        return Err(LoweringError::InvalidPipelineStages(spec.pipeline_stages));
    }
    for f in spec.inputs.iter().chain(spec.outputs.iter()) {
        let w = f.ty.bit_width();
        if w == 0 {
            return Err(LoweringError::InvalidZeroBitWidth(f.name.clone()));
        }
        if w > 128 {
            return Err(LoweringError::ExcessiveBitWidth(f.name.clone(), w));
        }
    }
    for lp in &spec.bounded_loops {
        if lp.input_vars.len() > lp.max_items {
            return Err(LoweringError::BoundedLoopExceedsLimit {
                name: lp.result_name.clone(),
                items: lp.input_vars.len(),
                limit: lp.max_items,
            });
        }
    }
    let output_names: HashSet<&str> = spec.outputs.iter().map(|f| f.name.as_str()).collect();
    for (name, expr) in &spec.default_outputs {
        if !output_names.contains(name.as_str()) {
            return Err(LoweringError::UnknownOutputField(name.clone()));
        }
        validate_expr(expr)?;
    }
    for rule in &spec.rules {
        validate_expr(&rule.condition)?;
        for (name, expr) in &rule.assignments {
            if !output_names.contains(name.as_str()) {
                return Err(LoweringError::UnknownOutputField(name.clone()));
            }
            validate_expr(expr)?;
        }
    }
    Ok(())
}

fn validate_expr(expr: &MirExpr) -> Result<(), LoweringError> {
    match expr {
        MirExpr::Var(_) | MirExpr::ConstBool(_) | MirExpr::ConstUInt { .. } => Ok(()),
        MirExpr::Not(e) => validate_expr(e),
        MirExpr::And(a, b) | MirExpr::Or(a, b) | MirExpr::Cmp { lhs: a, rhs: b, .. } => {
            validate_expr(a)?;
            validate_expr(b)
        }
        MirExpr::Add { lhs, rhs, .. } | MirExpr::Sub { lhs, rhs, .. } => {
            validate_expr(lhs)?;
            validate_expr(rhs)
        }
        MirExpr::DivConst { dividend, divisor, max_dividend, .. } => {
            if *divisor == 0 {
                return Err(LoweringError::DivisionByZeroForbidden);
            }
            if !divisor.is_power_of_two() && !(*divisor == 20 && *max_dividend <= DIV20_PROVED_MAX) {
                return Err(LoweringError::UnprovedConstantDivisor {
                    divisor: *divisor,
                    max_dividend: *max_dividend,
                });
            }
            validate_expr(dividend)
        }
        MirExpr::MulShiftConst { .. } => Err(LoweringError::PreloweredExpressionForbidden),
        MirExpr::LutLookup { index, .. } => validate_expr(index),
        MirExpr::Mux { cond, then_val, else_val } => {
            validate_expr(cond)?;
            validate_expr(then_val)?;
            validate_expr(else_val)
        }
    }
}

/// Pass 2 (Step 056): Unroll bounded accumulation loops into balanced binary adder trees.
pub fn unroll_bounded_sum(width: u16, vars: &[String]) -> MirExpr {
    if vars.is_empty() {
        return MirExpr::ConstUInt { width, value: 0 };
    }
    if vars.len() == 1 {
        return MirExpr::Var(vars[0].clone());
    }
    let mid = vars.len() / 2;
    let lhs = unroll_bounded_sum(width, &vars[..mid]);
    let rhs = unroll_bounded_sum(width, &vars[mid..]);
    MirExpr::Add {
        width,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
    }
}

/// Pass 3 (Step 054 + MirLoweringLemmas.antt):
/// Eliminates hardware dividers by rewriting `DivConst` into AnTT-proved multiply-shift nodes.
pub fn strength_reduce_dividers(spec: &MirModuleSpec) -> Result<MirModuleSpec, LoweringError> {
    check_synthesizable_subset(spec)?;
    let mut reduced = spec.clone();
    reduced.default_outputs = spec
        .default_outputs
        .iter()
        .map(|(k, e)| Ok((k.clone(), reduce_expr(e)?)))
        .collect::<Result<Vec<_>, LoweringError>>()?;
    reduced.rules = spec
        .rules
        .iter()
        .map(|r| {
            Ok(MirBranchRule {
                label: r.label.clone(),
                condition: reduce_expr(&r.condition)?,
                assignments: r
                    .assignments
                    .iter()
                    .map(|(k, e)| Ok((k.clone(), reduce_expr(e)?)))
                    .collect::<Result<Vec<_>, LoweringError>>()?,
            })
        })
        .collect::<Result<Vec<_>, LoweringError>>()?;
    Ok(reduced)
}

fn reduce_expr(expr: &MirExpr) -> Result<MirExpr, LoweringError> {
    Ok(match expr {
        MirExpr::Var(_) | MirExpr::ConstBool(_) | MirExpr::ConstUInt { .. } => expr.clone(),
        MirExpr::Not(e) => MirExpr::Not(Box::new(reduce_expr(e)?)),
        MirExpr::And(a, b) => MirExpr::And(Box::new(reduce_expr(a)?), Box::new(reduce_expr(b)?)),
        MirExpr::Or(a, b) => MirExpr::Or(Box::new(reduce_expr(a)?), Box::new(reduce_expr(b)?)),
        MirExpr::Cmp { op, lhs, rhs } => MirExpr::Cmp {
            op: *op,
            lhs: Box::new(reduce_expr(lhs)?),
            rhs: Box::new(reduce_expr(rhs)?),
        },
        MirExpr::Add { width, lhs, rhs } => MirExpr::Add {
            width: *width,
            lhs: Box::new(reduce_expr(lhs)?),
            rhs: Box::new(reduce_expr(rhs)?),
        },
        MirExpr::Sub { width, lhs, rhs } => MirExpr::Sub {
            width: *width,
            lhs: Box::new(reduce_expr(lhs)?),
            rhs: Box::new(reduce_expr(rhs)?),
        },
        MirExpr::DivConst { width, dividend, divisor, max_dividend } => {
            let inner = Box::new(reduce_expr(dividend)?);
            if *divisor == 0 {
                return Err(LoweringError::DivisionByZeroForbidden);
            }
            if divisor.is_power_of_two() {
                MirExpr::MulShiftConst {
                    width: *width,
                    dividend: inner,
                    pre_shift: divisor.trailing_zeros() as u16,
                    magic: 1,
                    post_shift: 0,
                }
            } else if *divisor == 20 && *max_dividend <= DIV20_PROVED_MAX {
                MirExpr::MulShiftConst {
                    width: *width,
                    dividend: inner,
                    pre_shift: DIV20_PRE_SHIFT,
                    magic: DIV20_MAGIC,
                    post_shift: DIV20_POST_SHIFT,
                }
            } else {
                return Err(LoweringError::UnprovedConstantDivisor {
                    divisor: *divisor,
                    max_dividend: *max_dividend,
                });
            }
        }
        MirExpr::MulShiftConst { width, dividend, pre_shift, magic, post_shift } => {
            MirExpr::MulShiftConst {
                width: *width,
                dividend: Box::new(reduce_expr(dividend)?),
                pre_shift: *pre_shift,
                magic: *magic,
                post_shift: *post_shift,
            }
        }
        MirExpr::LutLookup { table_name, index, out_width } => MirExpr::LutLookup {
            table_name: table_name.clone(),
            index: Box::new(reduce_expr(index)?),
            out_width: *out_width,
        },
        MirExpr::Mux { cond, then_val, else_val } => MirExpr::Mux {
            cond: Box::new(reduce_expr(cond)?),
            then_val: Box::new(reduce_expr(then_val)?),
            else_val: Box::new(reduce_expr(else_val)?),
        },
    })
}

/// Pass 4 (Step 053): Bit-Packing Layout Pass — deterministic LSB-first packed bus layout.
pub fn compute_register_bit_map(spec: &MirModuleSpec) -> RegisterBitMap {
    let mut in_cursor = 0u16;
    let mut input_fields = Vec::with_capacity(spec.inputs.len());
    for f in &spec.inputs {
        let w = f.ty.bit_width();
        input_fields.push(PackedFieldOffset {
            name: f.name.clone(),
            bit_width: w,
            lsb: in_cursor,
            msb: in_cursor + w - 1,
        });
        in_cursor += w;
    }

    let mut out_cursor = 0u16;
    let mut output_fields = Vec::with_capacity(spec.outputs.len());
    for f in &spec.outputs {
        let w = f.ty.bit_width();
        output_fields.push(PackedFieldOffset {
            name: f.name.clone(),
            bit_width: w,
            lsb: out_cursor,
            msb: out_cursor + w - 1,
        });
        out_cursor += w;
    }

    RegisterBitMap {
        input_total_bits: in_cursor,
        output_total_bits: out_cursor,
        input_fields,
        output_fields,
    }
}

/// Pass 5 (Step 057): Estimate combinational LUT depth and recommend minimum pipeline stages.
pub fn estimate_logic_depth(spec: &MirModuleSpec) -> usize {
    let mut max_depth = 1usize;
    for rule in &spec.rules {
        max_depth = max_depth.max(expr_depth(&rule.condition));
        for (_, e) in &rule.assignments {
            max_depth = max_depth.max(expr_depth(e));
        }
    }
    max_depth
}

fn expr_depth(expr: &MirExpr) -> usize {
    match expr {
        MirExpr::Var(_) | MirExpr::ConstBool(_) | MirExpr::ConstUInt { .. } => 0,
        MirExpr::Not(e) => 1 + expr_depth(e),
        MirExpr::And(a, b) | MirExpr::Or(a, b) => 1 + expr_depth(a).max(expr_depth(b)),
        MirExpr::Cmp { lhs, rhs, .. } => 4 + expr_depth(lhs).max(expr_depth(rhs)),
        MirExpr::Add { lhs, rhs, .. } | MirExpr::Sub { lhs, rhs, .. } => {
            4 + expr_depth(lhs).max(expr_depth(rhs))
        }
        MirExpr::DivConst { dividend, .. } => 64 + expr_depth(dividend),
        MirExpr::MulShiftConst { dividend, magic, .. } => {
            if *magic == 1 {
                expr_depth(dividend)
            } else {
                12 + expr_depth(dividend)
            }
        }
        MirExpr::LutLookup { index, .. } => 2 + expr_depth(index),
        MirExpr::Mux { cond, then_val, else_val } => {
            1 + expr_depth(cond).max(expr_depth(then_val)).max(expr_depth(else_val))
        }
    }
}

pub fn recommend_pipeline_stages(spec: &MirModuleSpec) -> usize {
    let depth = estimate_logic_depth(spec);
    if depth <= 6 {
        1
    } else if depth <= 14 {
        2
    } else {
        3
    }
}
