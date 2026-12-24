// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// mir2hdl/src/narrowing.rs
//! Phase 1 Physical Full-Width InputGuard & Interior Contract Bitwidth Narrowing Pass.

use crate::ir::InputPort;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NarrowedSignal {
    pub port_name: String,
    pub narrow_wire_name: String,
    pub external_width: u32,
    pub internal_width: u32,
    pub max_val: u64,
    pub saved_bits: u32,
    pub sv_guard_violation_expr: String,
}

pub fn minimal_unsigned_bits(max_val: u64) -> u32 {
    if max_val <= 1 {
        1
    } else {
        64 - max_val.leading_zeros()
    }
}

pub fn plan_input_guards_and_narrowing(ports: &[InputPort]) -> Vec<NarrowedSignal> {
    ports
        .iter()
        .map(|p| {
            let req_bits = minimal_unsigned_bits(p.max_val).min(p.bus_width);
            let saved = p.bus_width.saturating_sub(req_bits);
            let max_full = if p.bus_width >= 64 {
                u64::MAX
            } else {
                (1u64 << p.bus_width) - 1
            };
            let mut clauses = Vec::new();
            if p.min_val > 0 {
                clauses.push(format!("(s_{} < {}'d{})", p.name, p.bus_width, p.min_val));
            }
            if p.max_val < max_full {
                clauses.push(format!("(s_{} > {}'d{})", p.name, p.bus_width, p.max_val));
            }
            NarrowedSignal {
                port_name: p.name.clone(),
                narrow_wire_name: format!("{}_narrow", p.name),
                external_width: p.bus_width,
                internal_width: req_bits,
                max_val: p.max_val,
                saved_bits: saved,
                sv_guard_violation_expr: if clauses.is_empty() {
                    "1'b0".into()
                } else {
                    clauses.join(" || ")
                },
            }
        })
        .collect()
}
