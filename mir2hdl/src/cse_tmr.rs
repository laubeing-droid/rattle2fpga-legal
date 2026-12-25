// SPDX-License-Identifier: LicenseRef-MITNC-1.1
//! Phase 2 Common Subexpression Elimination (CSE) for shared statutory comparators.

use crate::ir::{MirExpr, PriorityRuleIr};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct CseExtractionPlan {
    /// Ordered list of `(cse_wire_name, shared_compare_expr)` deduplicated across all rules.
    pub shared_predicates: Vec<(String, MirExpr)>,
    pub expr_to_wire: HashMap<MirExpr, String>,
}

fn count_compare_occurrences(expr: &MirExpr, counts: &mut HashMap<MirExpr, usize>) {
    match expr {
        MirExpr::Compare { .. } => {
            *counts.entry(expr.clone()).or_insert(0) += 1;
        }
        MirExpr::Add(a, b)
        | MirExpr::Sub(a, b)
        | MirExpr::LogicAnd(a, b)
        | MirExpr::LogicOr(a, b) => {
            count_compare_occurrences(a, counts);
            count_compare_occurrences(b, counts);
        }
        MirExpr::LogicNot(x) => count_compare_occurrences(x, counts),
        MirExpr::DivConst { dividend, .. } => count_compare_occurrences(dividend, counts),
        MirExpr::Mux { cond, when_true, when_false } => {
            count_compare_occurrences(cond, counts);
            count_compare_occurrences(when_true, counts);
            count_compare_occurrences(when_false, counts);
        }
        MirExpr::Port(_) | MirExpr::Const { .. } => {}
    }
}

/// Extracts atomic `MirExpr::Compare` predicates shared by >= 2 statutory rules
/// so wide hardware comparators (e.g., 44-bit `amount >= 10_000_000`) are synthesized only ONCE.
pub fn extract_shared_comparators_cse(rules: &[PriorityRuleIr]) -> CseExtractionPlan {
    let mut counts: HashMap<MirExpr, usize> = HashMap::new();
    for r in rules {
        count_compare_occurrences(&r.activation_cond, &mut counts);
    }

    let mut shared = Vec::new();
    let mut map = HashMap::new();
    let mut idx = 0usize;

    // Deterministic ordering by rule scan order
    for r in rules {
        collect_in_order(&r.activation_cond, &counts, &mut shared, &mut map, &mut idx);
    }

    CseExtractionPlan {
        shared_predicates: shared,
        expr_to_wire: map,
    }
}

fn collect_in_order(
    expr: &MirExpr,
    counts: &HashMap<MirExpr, usize>,
    shared: &mut Vec<(String, MirExpr)>,
    map: &mut HashMap<MirExpr, String>,
    idx: &mut usize,
) {
    match expr {
        MirExpr::Compare { .. } => {
            if counts.get(expr).copied().unwrap_or(0) >= 2 && !map.contains_key(expr) {
                let wname = format!("cse_pred_{}", *idx);
                *idx += 1;
                map.insert(expr.clone(), wname.clone());
                shared.push((wname, expr.clone()));
            }
        }
        MirExpr::LogicAnd(a, b)
        | MirExpr::LogicOr(a, b)
        | MirExpr::Add(a, b)
        | MirExpr::Sub(a, b) => {
            collect_in_order(a, counts, shared, map, idx);
            collect_in_order(b, counts, shared, map, idx);
        }
        MirExpr::LogicNot(x) => collect_in_order(x, counts, shared, map, idx),
        MirExpr::DivConst { dividend, .. } => collect_in_order(dividend, counts, shared, map, idx),
        MirExpr::Mux { cond, when_true, when_false } => {
            collect_in_order(cond, counts, shared, map, idx);
            collect_in_order(when_true, counts, shared, map, idx);
            collect_in_order(when_false, counts, shared, map, idx);
        }
        MirExpr::Port(_) | MirExpr::Const { .. } => {}
    }
}
