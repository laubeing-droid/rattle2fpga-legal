//! SystemVerilog Code Generator & Translation Validation Emitter (Steps 053-061, 084, 089)
//!
//! Generates:
//! - `pkg_legal_types.sv`: packed structs & bit-map constants
//! - `legal_engine_ref_comb.sv`: 0-cycle pure combinational golden reference netlist lowered from MIR
//! - `legal_engine_core.sv`: synthesizable K-stage pipelined core (K in 1..=3) with Valid-Ready
//!   backpressure, deterministic reset, parity+domain Fail-Safe (`hw_fault_out`), zero latches,
//!   zero hardware dividers, and inline SVA assertions
//! - `legal_engine_axi_wrapper.sv`: AXI4-Stream data + AXI4-Lite control/status/SpecHash wrapper
//! - `legal_engine_array.sv`: M-core parallel spatial array + Power-On BIST ROM (Steps 084 & 089)
//! - `miter_equiv.sv` & `miter_equiv.sby`: SymbiYosys formal Miter equivalence proof certificate
//! - `register_field_map.json` & `verified_legal_engine.mir.json`: machine-readable metadata snapshots

use crate::ir::legacy::{legal_engine_pilot_mir, pilot_proof_matches, MirExpr, MirModuleSpec, RegisterBitMap};
use crate::passes::{
    compute_register_bit_map, strength_reduce_dividers, LoweringError, DIV20_MAGIC,
};
use std::fmt::Write;

pub struct GeneratedArtifacts {
    pub pkg_types_sv: String,
    pub ref_comb_sv: String,
    pub core_sv: String,
    pub axi_wrapper_sv: String,
    pub array_bist_sv: String,
    pub multi_core_array_sv: String,
    pub miter_equiv_sv: String,
    pub miter_equiv_sby: String,
    pub register_map_json: String,
    pub mir_snapshot_json: String,
    pub bit_map: RegisterBitMap,
}

fn emit_sv_expr(expr: &MirExpr) -> String {
    match expr {
        MirExpr::Var(name) => name.clone(),
        MirExpr::ConstBool(b) => if *b { "1'b1".into() } else { "1'b0".into() },
        MirExpr::ConstUInt { width, value } => format!("{}'d{}", width, value),
        MirExpr::Not(e) => format!("(!{})", emit_sv_expr(e)),
        MirExpr::And(a, b) => format!("({} && {})", emit_sv_expr(a), emit_sv_expr(b)),
        MirExpr::Or(a, b) => format!("({} || {})", emit_sv_expr(a), emit_sv_expr(b)),
        MirExpr::Cmp { op, lhs, rhs } => {
            format!("({} {} {})", emit_sv_expr(lhs), op.sv_op(), emit_sv_expr(rhs))
        }
        MirExpr::Add { lhs, rhs, .. } => format!("({} + {})", emit_sv_expr(lhs), emit_sv_expr(rhs)),
        MirExpr::Sub { lhs, rhs, .. } => format!("({} - {})", emit_sv_expr(lhs), emit_sv_expr(rhs)),
        MirExpr::DivConst { dividend, divisor, width, .. } => {
            format!("({} / {}'d{})", emit_sv_expr(dividend), width, divisor)
        }
        MirExpr::MulShiftConst { width, dividend, pre_shift, magic, post_shift } => {
            format!("{width}'((((128'({}) >> {pre_shift}) * 128'd{magic}) >> {post_shift}))", emit_sv_expr(dividend))
        }
        MirExpr::LutLookup { table_name, index, .. } => {
            format!("{}[{}]", table_name, emit_sv_expr(index))
        }
        MirExpr::Mux { cond, then_val, else_val } => {
            format!(
                "({} ? {} : {})",
                emit_sv_expr(cond),
                emit_sv_expr(then_val),
                emit_sv_expr(else_val)
            )
        }
    }
}

pub fn generate_all_artifacts(spec: &MirModuleSpec) -> Result<GeneratedArtifacts, LoweringError> {
    // This specialized backend implements the pilot ABI and its one certified
    // surcharge expression. Reject other programs before either DUT or reference
    // emission, including modified operands, identifiers, and pre-lowered nodes.
    crate::passes::check_synthesizable_subset(spec)?;
    if !pilot_proof_matches() {
        return Err(LoweringError::PilotSpecificationMismatch);
    }
    let supported = legal_engine_pilot_mir(
        spec.pipeline_stages, spec.threshold_high_amount, spec.max_grace_days, spec.max_safe_amount,
    );
    if *spec != supported || spec.max_safe_amount > crate::passes::DIV20_PROVED_MAX {
        return Err(LoweringError::UnsupportedPilotMir);
    }
    let reduced = strength_reduce_dividers(spec)?;
    let bit_map = compute_register_bit_map(&reduced);

    let pkg_types_sv = emit_pkg_types_sv(&reduced, &bit_map);
    let ref_comb_sv = emit_ref_comb_sv(&reduced);
    let core_sv = emit_pipelined_core_sv(&reduced);
    let axi_wrapper_sv = emit_axi_wrapper_sv(spec, &bit_map);
    let array_bist_sv = emit_array_bist_sv(&reduced);
    let multi_core_array_sv = emit_multi_core_array_sv(&reduced);
    let miter_equiv_sv = emit_miter_equiv_sv(&reduced);
    let miter_equiv_sby = emit_miter_equiv_sby(&reduced);
    let register_map_json = emit_register_map_json(spec, &bit_map);
    let mir_snapshot_json = emit_mir_snapshot_json(spec);

    Ok(GeneratedArtifacts {
        pkg_types_sv,
        ref_comb_sv,
        core_sv,
        axi_wrapper_sv,
        array_bist_sv,
        multi_core_array_sv,
        miter_equiv_sv,
        miter_equiv_sby,
        register_map_json,
        mir_snapshot_json,
        bit_map,
    })
}

fn emit_pkg_types_sv(spec: &MirModuleSpec, map: &RegisterBitMap) -> String {
    let mut out = String::new();
    writeln!(out, "// Auto-generated by mir2hdl (Step 053: Bit-Packing Layout Pass)").unwrap();
    writeln!(out, "package pkg_legal_types;").unwrap();
    writeln!(out, "    localparam int FACT_BITS    = {};", map.input_total_bits).unwrap();
    writeln!(out, "    localparam int VERDICT_BITS = {};", map.output_total_bits).unwrap();
    writeln!(out, "    localparam int PIPE_LATENCY = {};", spec.pipeline_stages).unwrap();
    writeln!(out, "    localparam logic [63:0] THRESHOLD_HIGH_AMOUNT = 64'd{};", spec.threshold_high_amount).unwrap();
    writeln!(out, "    localparam logic [31:0] MAX_GRACE_DAYS        = 32'd{};", spec.max_grace_days).unwrap();
    writeln!(out, "    localparam logic [63:0] MAX_SAFE_AMOUNT       = 64'd{};", spec.max_safe_amount).unwrap();
    writeln!(out, "    typedef struct packed {{").unwrap();
    for f in spec.inputs.iter().rev() {
        writeln!(out, "        {};", f.ty.sv_decl(&f.name)).unwrap();
    }
    writeln!(out, "    }} fact_frame_t;").unwrap();
    writeln!(out, "    typedef struct packed {{").unwrap();
    for f in spec.outputs.iter().rev() {
        writeln!(out, "        {};", f.ty.sv_decl(&f.name)).unwrap();
    }
    writeln!(out, "    }} verdict_frame_t;").unwrap();
    writeln!(out, "endpackage").unwrap();
    out
}

/// Emit 0-cycle pure combinational golden reference netlist directly from lowered MIR.
fn emit_ref_comb_sv(spec: &MirModuleSpec) -> String {
    let mut out = String::new();
    writeln!(out, "// Auto-generated by mir2hdl: 0-cycle Combinational Golden Reference Netlist").unwrap();
    writeln!(out, "// Lowered directly from verified MIR-HW (with AnTT-proved multiply-shift /20)").unwrap();
    writeln!(out, "`default_nettype none\n").unwrap();

    writeln!(out, "module {}_ref_comb (", spec.module_name).unwrap();
    for f in &spec.inputs {
        writeln!(out, "    input  wire {:<20},", f.ty.sv_decl(&f.name).replace("logic ", "")).unwrap();
    }
    writeln!(out, "    input  wire [7:0]  in_parity8,").unwrap();
    writeln!(out, "    output logic       ref_fault,").unwrap();
    for (idx, f) in spec.outputs.iter().enumerate() {
        let comma = if idx + 1 == spec.outputs.len() { "" } else { "," };
        writeln!(out, "    output {}{}", f.ty.sv_decl(&f.name), comma).unwrap();
    }
    writeln!(out, ");\n").unwrap();

    writeln!(out, "    localparam logic [63:0] MAX_SAFE_AMOUNT = 64'd{};", spec.max_safe_amount).unwrap();
    writeln!(out, "    localparam logic [47:0] DIV20_MAGIC     = 48'd{};\n", DIV20_MAGIC).unwrap();

    // Parity & domain check matching crates/legal_ref_x86/src/lib.rs::compute_fact_parity8
    writeln!(out, "    wire [7:0] expected_parity8 =").unwrap();
    writeln!(out, "        {{6'd0, has_exemption, in_jurisdiction}} ^").unwrap();
    writeln!(out, "        amount_cents[7:0]   ^ amount_cents[15:8]  ^ amount_cents[23:16] ^ amount_cents[31:24] ^").unwrap();
    writeln!(out, "        amount_cents[39:32] ^ amount_cents[47:40] ^ amount_cents[55:48] ^ amount_cents[63:56] ^").unwrap();
    writeln!(out, "        delay_days[7:0]     ^ delay_days[15:8]    ^ delay_days[23:16]   ^ delay_days[31:24]   ^").unwrap();
    writeln!(out, "        8'hA5;").unwrap();
    writeln!(out, "    wire domain_violation = (amount_cents > MAX_SAFE_AMOUNT);").unwrap();
    writeln!(out, "    assign ref_fault = (in_parity8 != expected_parity8) || domain_violation;\n").unwrap();

    // Divider-free, multiplier-free 6-adder shift-add chain for 0xCCCC_CCCC_CCCD
    // Proved bit-exact to `amount_cents / 20` in `specs_antt/src/MirLoweringLemmas.antt`
    writeln!(out, "    wire [47:0] q48 = amount_cents[49:2];").unwrap();
    writeln!(out, "    wire [49:0] ref_a1 = {{1'b0, q48, 1'b0}} + {{2'd0, q48}};").unwrap();
    writeln!(out, "    wire [53:0] ref_a2 = {{ref_a1, 4'd0}} + {{4'd0, ref_a1}};").unwrap();
    writeln!(out, "    wire [61:0] ref_a3 = {{ref_a2, 8'd0}} + {{8'd0, ref_a2}};").unwrap();
    writeln!(out, "    wire [77:0] ref_a4 = {{ref_a3, 16'd0}} + {{16'd0, ref_a3}};").unwrap();
    writeln!(out, "    wire [93:0] ref_a5 = {{ref_a4, 16'd0}} + {{32'd0, ref_a3}};").unwrap();
    writeln!(out, "    /* verilator lint_off UNUSEDSIGNAL */").unwrap();
    writeln!(out, "    wire [95:0] prod96 = {{ref_a5, 2'd0}} + {{48'd0, q48}};").unwrap();
    writeln!(out, "    /* verilator lint_on UNUSEDSIGNAL */").unwrap();
    writeln!(out, "    wire [63:0] comb_surcharge_div20 = {{18'd0, prod96[95:50]}};\n").unwrap();

    // Latch-free If-Conversion MUX tree generated directly from spec.default_outputs & spec.rules
    writeln!(out, "    always_comb begin").unwrap();
    for (name, expr) in &spec.default_outputs {
        writeln!(out, "        {} = {};", name, emit_sv_expr(expr)).unwrap();
    }
    for (idx, rule) in spec.rules.iter().enumerate() {
        let kw = if idx == 0 { "if" } else { "end else if" };
        writeln!(out, "        {} ({}) begin // {}", kw, emit_sv_expr(&rule.condition), rule.label).unwrap();
        for (name, expr) in &rule.assignments {
            // The verified pilot ABI has exactly one nonzero surcharge.
            let value = if name == "penalty_surcharge_cents" && matches!(expr, MirExpr::MulShiftConst { .. }) {
                "comb_surcharge_div20".to_string()
            } else {
                emit_sv_expr(expr)
            };
            writeln!(out, "            {name} = {value};").unwrap();
        }
    }
    if !spec.rules.is_empty() {
        writeln!(out, "        end").unwrap();
    }
    writeln!(out, "        if (ref_fault) begin").unwrap();
    for f in &spec.outputs {
        writeln!(out, "            {} = {}'d0;", f.name, f.ty.bit_width()).unwrap();
    }
    writeln!(out, "        end").unwrap();
    writeln!(out, "    end\n").unwrap();

    writeln!(out, "endmodule").unwrap();
    writeln!(out, "`default_nettype wire").unwrap();
    out
}

/// Emit synthesizable K-stage pipelined RTL core (K = 1, 2, or 3) using the AnTT-proved
/// 6-adder shift-add expansion of 0xCCCC_CCCC_CCCD (0 dividers, 0 multipliers, 0 latches),
/// Valid-Ready backpressure, deterministic synchronous reset, parity+domain Fail-Safe, and inline SVA.
fn emit_pipelined_core_sv(spec: &MirModuleSpec) -> String {
    let k = spec.pipeline_stages;
    let _ = DIV20_MAGIC;

    let mut out = String::new();
    writeln!(out, "// Auto-generated by mir2hdl from verified Rattle MIR-HW").unwrap();
    writeln!(out, "// IEEE 1800-2017 Synthesizable SystemVerilog | Zero Latches | Zero Dividers | Zero Multipliers | Latency K = {}", k).unwrap();
    writeln!(out, "`default_nettype none\n").unwrap();

    writeln!(out, "module {} (", spec.module_name).unwrap();
    writeln!(out, "    input  wire        clk,").unwrap();
    writeln!(out, "    input  wire        rst,").unwrap();
    writeln!(out, "    input  wire        in_valid,").unwrap();
    writeln!(out, "    output wire        in_ready,").unwrap();
    for f in &spec.inputs {
        writeln!(out, "    input  wire {:<20},", f.ty.sv_decl(&f.name).replace("logic ", "")).unwrap();
    }
    writeln!(out, "    input  wire [7:0]  in_parity8,").unwrap();
    writeln!(out, "    output logic       out_valid,").unwrap();
    writeln!(out, "    input  wire        out_ready,").unwrap();
    writeln!(out, "    output logic       hw_fault_out,").unwrap();
    for (idx, f) in spec.outputs.iter().enumerate() {
        let comma = if idx + 1 == spec.outputs.len() { "" } else { "," };
        writeln!(out, "    output {}{}", f.ty.sv_decl(&f.name), comma).unwrap();
    }
    writeln!(out, ");\n").unwrap();

    writeln!(out, "    /* verilator lint_off UNUSEDPARAM */").unwrap();
    writeln!(out, "    localparam int PIPELINE_LATENCY = {};", k).unwrap();
    writeln!(out, "    /* verilator lint_on UNUSEDPARAM */").unwrap();
    writeln!(out, "    localparam logic [63:0] MAX_SAFE_AMOUNT = 64'd{};\n", spec.max_safe_amount).unwrap();

    // Global backpressure stall: freeze entire pipeline when output holds valid or fault beat and !out_ready
    writeln!(out, "    wire out_active = out_valid || hw_fault_out;").unwrap();
    writeln!(out, "    wire stall      = out_active && !out_ready;").unwrap();
    writeln!(out, "    assign in_ready = !stall;\n").unwrap();

    // Hardware Fail-Safe: input parity check + domain upper-bound check
    writeln!(out, "    wire [7:0] expected_parity8 =").unwrap();
    writeln!(out, "        {{6'd0, has_exemption, in_jurisdiction}} ^").unwrap();
    writeln!(out, "        amount_cents[7:0]   ^ amount_cents[15:8]  ^ amount_cents[23:16] ^ amount_cents[31:24] ^").unwrap();
    writeln!(out, "        amount_cents[39:32] ^ amount_cents[47:40] ^ amount_cents[55:48] ^ amount_cents[63:56] ^").unwrap();
    writeln!(out, "        delay_days[7:0]     ^ delay_days[15:8]    ^ delay_days[23:16]   ^ delay_days[31:24]   ^").unwrap();
    writeln!(out, "        8'hA5;").unwrap();
    writeln!(out, "    wire comb_fault = (in_parity8 != expected_parity8) || (amount_cents > MAX_SAFE_AMOUNT);\n").unwrap();

    // Stage-0 combinational rule classification (auto-lowered from MIR rules)
    writeln!(out, "    logic [7:0]  comb_modality;").unwrap();
    writeln!(out, "    logic [15:0] comb_clause_id;").unwrap();
    writeln!(out, "    logic        comb_need_surcharge;").unwrap();
    writeln!(out, "    always_comb begin").unwrap();
    writeln!(out, "        comb_modality       = 8'd0;").unwrap();
    writeln!(out, "        comb_clause_id      = 16'd100;").unwrap();
    writeln!(out, "        comb_need_surcharge = 1'b0;").unwrap();
    for (idx, rule) in spec.rules.iter().enumerate() {
        let kw = if idx == 0 { "if" } else { "end else if" };
        writeln!(out, "        {} ({}) begin // {}", kw, emit_sv_expr(&rule.condition), rule.label).unwrap();
        for (name, expr) in &rule.assignments {
            if name == "modality_code" {
                writeln!(out, "            comb_modality = {};", emit_sv_expr(expr)).unwrap();
            } else if name == "clause_id" {
                writeln!(out, "            comb_clause_id = {};", emit_sv_expr(expr)).unwrap();
            } else if name == "penalty_surcharge_cents" {
                if matches!(expr, MirExpr::MulShiftConst { .. } | MirExpr::DivConst { .. }) {
                    writeln!(out, "            comb_need_surcharge = 1'b1;").unwrap();
                } else {
                    writeln!(out, "            comb_need_surcharge = 1'b0;").unwrap();
                }
            }
        }
    }
    if !spec.rules.is_empty() {
        writeln!(out, "        end").unwrap();
    }
    writeln!(out, "    end\n").unwrap();

    // First half of AnTT-proved 6-adder shift-add expansion for q * 0xCCCC_CCCC_CCCD
    writeln!(out, "    wire [47:0] q48    = amount_cents[49:2];").unwrap();
    writeln!(out, "    wire [49:0] comb_a1 = {{1'b0, q48, 1'b0}} + {{2'd0, q48}};").unwrap();
    writeln!(out, "    wire [53:0] comb_a2 = {{comb_a1, 4'd0}} + {{4'd0, comb_a1}};").unwrap();
    writeln!(out, "    wire [61:0] comb_a3 = {{comb_a2, 8'd0}} + {{8'd0, comb_a2}};\n").unwrap();

    if k == 1 {
        writeln!(out, "    wire [77:0] comb_a4 = {{comb_a3, 16'd0}} + {{16'd0, comb_a3}};").unwrap();
        writeln!(out, "    wire [93:0] comb_a5 = {{comb_a4, 16'd0}} + {{32'd0, comb_a3}};").unwrap();
        writeln!(out, "    /* verilator lint_off UNUSEDSIGNAL */").unwrap();
        writeln!(out, "    wire [95:0] comb_prod96 = {{comb_a5, 2'd0}} + {{48'd0, q48}};").unwrap();
        writeln!(out, "    /* verilator lint_on UNUSEDSIGNAL */").unwrap();
        writeln!(out, "    wire [63:0] comb_surcharge = comb_need_surcharge ? {{18'd0, comb_prod96[95:50]}} : 64'd0;\n").unwrap();

        writeln!(out, "    always_ff @(posedge clk) begin").unwrap();
        writeln!(out, "        if (rst) begin").unwrap();
        writeln!(out, "            out_valid               <= 1'b0;").unwrap();
        writeln!(out, "            hw_fault_out            <= 1'b0;").unwrap();
        writeln!(out, "            modality_code           <= 8'd0;").unwrap();
        writeln!(out, "            clause_id               <= 16'd0;").unwrap();
        writeln!(out, "            penalty_surcharge_cents <= 64'd0;").unwrap();
        writeln!(out, "        end else if (!stall) begin").unwrap();
        writeln!(out, "            out_valid               <= in_valid && !comb_fault;").unwrap();
        writeln!(out, "            hw_fault_out            <= in_valid && comb_fault;").unwrap();
        writeln!(out, "            if (in_valid && !comb_fault) begin").unwrap();
        writeln!(out, "                modality_code           <= comb_modality;").unwrap();
        writeln!(out, "                clause_id               <= comb_clause_id;").unwrap();
        writeln!(out, "                penalty_surcharge_cents <= comb_surcharge;").unwrap();
        writeln!(out, "            end else begin").unwrap();
        writeln!(out, "                modality_code           <= 8'd0;").unwrap();
        writeln!(out, "                clause_id               <= 16'd0;").unwrap();
        writeln!(out, "                penalty_surcharge_cents <= 64'd0;").unwrap();
        writeln!(out, "            end").unwrap();
        writeln!(out, "        end").unwrap();
        writeln!(out, "    end\n").unwrap();
    } else if k == 2 {
        // K = 2 balanced pipeline: Stage 0 = classify + (a1,a2,a3); Stage 1 = (a4,a5,prod96) + output
        writeln!(out, "    // Pipeline Stage 0 Registers").unwrap();
        writeln!(out, "    logic        s0_valid;").unwrap();
        writeln!(out, "    logic        s0_fault;").unwrap();
        writeln!(out, "    logic [7:0]  s0_modality;").unwrap();
        writeln!(out, "    logic [15:0] s0_clause_id;").unwrap();
        writeln!(out, "    logic        s0_need_surcharge;").unwrap();
        writeln!(out, "    logic [47:0] s0_q48;").unwrap();
        writeln!(out, "    logic [61:0] s0_a3;\n").unwrap();

        writeln!(out, "    wire [77:0] s1_a4 = {{s0_a3, 16'd0}} + {{16'd0, s0_a3}};").unwrap();
        writeln!(out, "    wire [93:0] s1_a5 = {{s1_a4, 16'd0}} + {{32'd0, s0_a3}};").unwrap();
        writeln!(out, "    /* verilator lint_off UNUSEDSIGNAL */").unwrap();
        writeln!(out, "    wire [95:0] s1_prod96 = {{s1_a5, 2'd0}} + {{48'd0, s0_q48}};").unwrap();
        writeln!(out, "    /* verilator lint_on UNUSEDSIGNAL */").unwrap();
        writeln!(out, "    wire [63:0] s1_surcharge = s0_need_surcharge ? {{18'd0, s1_prod96[95:50]}} : 64'd0;\n").unwrap();

        writeln!(out, "    always_ff @(posedge clk) begin").unwrap();
        writeln!(out, "        if (rst) begin").unwrap();
        writeln!(out, "            s0_valid                <= 1'b0;").unwrap();
        writeln!(out, "            s0_fault                <= 1'b0;").unwrap();
        writeln!(out, "            s0_modality             <= 8'd0;").unwrap();
        writeln!(out, "            s0_clause_id            <= 16'd0;").unwrap();
        writeln!(out, "            s0_need_surcharge       <= 1'b0;").unwrap();
        writeln!(out, "            s0_q48                  <= 48'd0;").unwrap();
        writeln!(out, "            s0_a3                   <= 62'd0;").unwrap();
        writeln!(out, "            out_valid               <= 1'b0;").unwrap();
        writeln!(out, "            hw_fault_out            <= 1'b0;").unwrap();
        writeln!(out, "            modality_code           <= 8'd0;").unwrap();
        writeln!(out, "            clause_id               <= 16'd0;").unwrap();
        writeln!(out, "            penalty_surcharge_cents <= 64'd0;").unwrap();
        writeln!(out, "        end else if (!stall) begin").unwrap();
        writeln!(out, "            s0_valid                <= in_valid;").unwrap();
        writeln!(out, "            s0_fault                <= in_valid && comb_fault;").unwrap();
        writeln!(out, "            if (in_valid && !comb_fault) begin").unwrap();
        writeln!(out, "                s0_modality         <= comb_modality;").unwrap();
        writeln!(out, "                s0_clause_id        <= comb_clause_id;").unwrap();
        writeln!(out, "                s0_need_surcharge   <= comb_need_surcharge;").unwrap();
        writeln!(out, "                s0_q48              <= q48;").unwrap();
        writeln!(out, "                s0_a3               <= comb_a3;").unwrap();
        writeln!(out, "            end else begin").unwrap();
        writeln!(out, "                s0_modality         <= 8'd0;").unwrap();
        writeln!(out, "                s0_clause_id        <= 16'd0;").unwrap();
        writeln!(out, "                s0_need_surcharge   <= 1'b0;").unwrap();
        writeln!(out, "                s0_q48              <= 48'd0;").unwrap();
        writeln!(out, "                s0_a3               <= 62'd0;").unwrap();
        writeln!(out, "            end").unwrap();
        writeln!(out, "            out_valid               <= s0_valid && !s0_fault;").unwrap();
        writeln!(out, "            hw_fault_out            <= s0_fault;").unwrap();
        writeln!(out, "            if (s0_valid && !s0_fault) begin").unwrap();
        writeln!(out, "                modality_code           <= s0_modality;").unwrap();
        writeln!(out, "                clause_id               <= s0_clause_id;").unwrap();
        writeln!(out, "                penalty_surcharge_cents <= s1_surcharge;").unwrap();
        writeln!(out, "            end else begin").unwrap();
        writeln!(out, "                modality_code           <= 8'd0;").unwrap();
        writeln!(out, "                clause_id               <= 16'd0;").unwrap();
        writeln!(out, "                penalty_surcharge_cents <= 64'd0;").unwrap();
        writeln!(out, "            end").unwrap();
        writeln!(out, "        end").unwrap();
        writeln!(out, "    end\n").unwrap();
    } else {
        // K = 3 high-Fmax pipeline: Stage 0 = classify+(a1,a2,a3); Stage 1 = a4; Stage 2 = a5+prod96+output
        writeln!(out, "    logic        s0_valid, s0_fault, s0_need_surcharge;").unwrap();
        writeln!(out, "    logic [7:0]  s0_modality;").unwrap();
        writeln!(out, "    logic [15:0] s0_clause_id;").unwrap();
        writeln!(out, "    logic [47:0] s0_q48;").unwrap();
        writeln!(out, "    logic [61:0] s0_a3;\n").unwrap();

        writeln!(out, "    logic        s1_valid, s1_fault, s1_need_surcharge;").unwrap();
        writeln!(out, "    logic [7:0]  s1_modality;").unwrap();
        writeln!(out, "    logic [15:0] s1_clause_id;").unwrap();
        writeln!(out, "    logic [47:0] s1_q48;").unwrap();
        writeln!(out, "    logic [61:0] s1_a3;").unwrap();
        writeln!(out, "    logic [77:0] s1_a4;\n").unwrap();

        writeln!(out, "    wire [93:0] s2_a5 = {{s1_a4, 16'd0}} + {{32'd0, s1_a3}};").unwrap();
        writeln!(out, "    /* verilator lint_off UNUSEDSIGNAL */").unwrap();
        writeln!(out, "    wire [95:0] s2_prod96 = {{s2_a5, 2'd0}} + {{48'd0, s1_q48}};").unwrap();
        writeln!(out, "    /* verilator lint_on UNUSEDSIGNAL */").unwrap();
        writeln!(out, "    wire [63:0] s2_surcharge = s1_need_surcharge ? {{18'd0, s2_prod96[95:50]}} : 64'd0;\n").unwrap();

        writeln!(out, "    always_ff @(posedge clk) begin").unwrap();
        writeln!(out, "        if (rst) begin").unwrap();
        writeln!(out, "            s0_valid <= 1'b0; s0_fault <= 1'b0; s0_need_surcharge <= 1'b0;").unwrap();
        writeln!(out, "            s0_modality <= 8'd0; s0_clause_id <= 16'd0; s0_q48 <= 48'd0; s0_a3 <= 62'd0;").unwrap();
        writeln!(out, "            s1_valid <= 1'b0; s1_fault <= 1'b0; s1_need_surcharge <= 1'b0;").unwrap();
        writeln!(out, "            s1_modality <= 8'd0; s1_clause_id <= 16'd0; s1_q48 <= 48'd0; s1_a3 <= 62'd0; s1_a4 <= 78'd0;").unwrap();
        writeln!(out, "            out_valid <= 1'b0; hw_fault_out <= 1'b0;").unwrap();
        writeln!(out, "            modality_code <= 8'd0; clause_id <= 16'd0; penalty_surcharge_cents <= 64'd0;").unwrap();
        writeln!(out, "        end else if (!stall) begin").unwrap();
        writeln!(out, "            s0_valid <= in_valid; s0_fault <= in_valid && comb_fault;").unwrap();
        writeln!(out, "            if (in_valid && !comb_fault) begin").unwrap();
        writeln!(out, "                s0_modality <= comb_modality; s0_clause_id <= comb_clause_id; s0_need_surcharge <= comb_need_surcharge;").unwrap();
        writeln!(out, "                s0_q48 <= q48; s0_a3 <= comb_a3;").unwrap();
        writeln!(out, "            end else begin").unwrap();
        writeln!(out, "                s0_modality <= 8'd0; s0_clause_id <= 16'd0; s0_need_surcharge <= 1'b0; s0_q48 <= 48'd0; s0_a3 <= 62'd0;").unwrap();
        writeln!(out, "            end").unwrap();
        writeln!(out, "            s1_valid <= s0_valid; s1_fault <= s0_fault; s1_need_surcharge <= s0_need_surcharge;").unwrap();
        writeln!(out, "            s1_modality <= s0_modality; s1_clause_id <= s0_clause_id;").unwrap();
        writeln!(out, "            s1_q48 <= s0_q48; s1_a3 <= s0_a3; s1_a4 <= {{s0_a3, 16'd0}} + {{16'd0, s0_a3}};").unwrap();
        writeln!(out, "            out_valid <= s1_valid && !s1_fault;").unwrap();
        writeln!(out, "            hw_fault_out <= s1_fault;").unwrap();
        writeln!(out, "            if (s1_valid && !s1_fault) begin").unwrap();
        writeln!(out, "                modality_code <= s1_modality; clause_id <= s1_clause_id; penalty_surcharge_cents <= s2_surcharge;").unwrap();
        writeln!(out, "            end else begin").unwrap();
        writeln!(out, "                modality_code <= 8'd0; clause_id <= 16'd0; penalty_surcharge_cents <= 64'd0;").unwrap();
        writeln!(out, "            end").unwrap();
        writeln!(out, "        end").unwrap();
        writeln!(out, "    end\n").unwrap();
    }

    // Inline SVA formal properties (Step 058)
    writeln!(out, "    `ifdef FORMAL").unwrap();
    writeln!(out, "    logic f_past_valid;").unwrap();
    writeln!(out, "    initial f_past_valid = 1'b0;").unwrap();
    writeln!(out, "    always @(posedge clk) f_past_valid <= 1'b1;").unwrap();
    writeln!(out, "    always @(posedge clk) begin").unwrap();
    writeln!(out, "        if (f_past_valid && $past(rst)) begin").unwrap();
    writeln!(out, "            assert(!out_valid);").unwrap();
    writeln!(out, "            assert(!hw_fault_out);").unwrap();
    writeln!(out, "        end").unwrap();
    writeln!(out, "        if (f_past_valid && !$past(rst) && $past(out_active) && !$past(out_ready)) begin").unwrap();
    writeln!(out, "            assert(out_valid == $past(out_valid));").unwrap();
    writeln!(out, "            assert(hw_fault_out == $past(hw_fault_out));").unwrap();
    writeln!(out, "            assert(modality_code == $past(modality_code));").unwrap();
    writeln!(out, "            assert(clause_id == $past(clause_id));").unwrap();
    writeln!(out, "            assert(penalty_surcharge_cents == $past(penalty_surcharge_cents));").unwrap();
    writeln!(out, "        end").unwrap();
    writeln!(out, "        if (f_past_valid && out_valid) begin").unwrap();
    writeln!(out, "            assert(!hw_fault_out);").unwrap();
    writeln!(out, "        end").unwrap();
    writeln!(out, "    end").unwrap();
    writeln!(out, "    `endif\n").unwrap();

    writeln!(out, "endmodule").unwrap();
    writeln!(out, "`default_nettype wire").unwrap();
    out
}

/// Step 059: Standard AXI4-Stream (128-bit TDATA) + AXI4-Lite Status/Audit Wrapper
fn emit_axi_wrapper_sv(spec: &MirModuleSpec, _map: &RegisterBitMap) -> String {
    let mut out = String::new();
    writeln!(out, "// Auto-generated by mir2hdl (Step 059: AXI4-Stream + AXI4-Lite Control/Audit Wrapper)").unwrap();
    writeln!(out, "`default_nettype none\n").unwrap();
    writeln!(out, "module {}_axi_wrapper (", spec.module_name).unwrap();
    writeln!(out, "    input  wire         aclk,").unwrap();
    writeln!(out, "    input  wire         aresetn,").unwrap();
    writeln!(out, "    // AXI4-Stream Slave (FactFrame + Parity8 packed into 128-bit TDATA)").unwrap();
    writeln!(out, "    input  wire         s_axis_tvalid,").unwrap();
    writeln!(out, "    output wire         s_axis_tready,").unwrap();
    writeln!(out, "    /* verilator lint_off UNUSEDSIGNAL */").unwrap();
    writeln!(out, "    input  wire [127:0] s_axis_tdata,").unwrap();
    writeln!(out, "    /* verilator lint_on UNUSEDSIGNAL */").unwrap();
    writeln!(out, "    // Separate trusted local ingress supplies one verified fact word per request.").unwrap();
    writeln!(out, "    input  wire         verified_fact_valid,").unwrap();
    writeln!(out, "    output wire         verified_fact_ready,").unwrap();
    writeln!(out, "    input  wire [97:0]  verified_fact,").unwrap();
    writeln!(out, "    // AXI4-Stream Master (VerdictFrame + hw_fault_out packed into 128-bit TDATA)").unwrap();
    writeln!(out, "    output wire         m_axis_tvalid,").unwrap();
    writeln!(out, "    input  wire         m_axis_tready,").unwrap();
    writeln!(out, "    output wire [127:0] m_axis_tdata,").unwrap();
    writeln!(out, "    // Lightweight AXI4-Lite Read-Only Status/Audit Registers").unwrap();
    writeln!(out, "    /* verilator lint_off UNUSEDSIGNAL */").unwrap();
    writeln!(out, "    input  wire [4:0]   s_axil_araddr,").unwrap();
    writeln!(out, "    /* verilator lint_on UNUSEDSIGNAL */").unwrap();
    writeln!(out, "    input  wire         s_axil_arvalid,").unwrap();
    writeln!(out, "    output logic        s_axil_arready,").unwrap();
    writeln!(out, "    output logic [31:0] s_axil_rdata,").unwrap();
    writeln!(out, "    output logic        s_axil_rvalid,").unwrap();
    writeln!(out, "    input  wire         s_axil_rready").unwrap();
    writeln!(out, ");").unwrap();
    writeln!(out, "    wire rst = !aresetn;").unwrap();

    writeln!(out, "    wire core_in_ready;").unwrap();
    writeln!(out, "    wire request_valid = aresetn && s_axis_tvalid && verified_fact_valid;").unwrap();
    writeln!(out, "    assign s_axis_tready = aresetn && core_in_ready && verified_fact_valid;").unwrap();
    writeln!(out, "    assign verified_fact_ready = aresetn && core_in_ready && s_axis_tvalid;").unwrap();
    writeln!(out, "    wire        in_jurisdiction = verified_fact[0];").unwrap();
    writeln!(out, "    wire [63:0] amount_cents    = verified_fact[64:1];").unwrap();
    writeln!(out, "    wire [31:0] delay_days      = verified_fact[96:65];").unwrap();
    writeln!(out, "    wire        has_exemption   = verified_fact[97];").unwrap();
    writeln!(out, "    wire [7:0] expected_parity8 = {{6'd0, has_exemption, in_jurisdiction}} ^ 8'hA5").unwrap();
    for bit in (0..64).step_by(8) {
        writeln!(out, "        ^ amount_cents[{}:{bit}]", bit + 7).unwrap();
    }
    for bit in (0..32).step_by(8) {
        writeln!(out, "        ^ delay_days[{}:{bit}]{}", bit + 7, if bit == 24 { ";" } else { "" }).unwrap();
    }
    writeln!(out, "    wire transport_mismatch = s_axis_tdata[105:0] != {{expected_parity8, verified_fact}};").unwrap();
    writeln!(out, "    wire [7:0] in_parity8 = expected_parity8 ^ {{7'd0, transport_mismatch}};\n").unwrap();

    writeln!(out, "    wire        core_out_valid, core_hw_fault;").unwrap();
    writeln!(out, "    wire [7:0]  modality_code;").unwrap();
    writeln!(out, "    wire [15:0] clause_id;").unwrap();
    writeln!(out, "    wire [63:0] penalty_surcharge_cents;\n").unwrap();

    writeln!(out, "    {} u_core (", spec.module_name).unwrap();
    writeln!(out, "        .clk(aclk), .rst(rst),").unwrap();
    writeln!(out, "        .in_valid(request_valid), .in_ready(core_in_ready),").unwrap();
    writeln!(out, "        .in_jurisdiction(in_jurisdiction), .amount_cents(amount_cents),").unwrap();
    writeln!(out, "        .delay_days(delay_days), .has_exemption(has_exemption), .in_parity8(in_parity8),").unwrap();
    writeln!(out, "        .out_valid(core_out_valid), .out_ready(m_axis_tready), .hw_fault_out(core_hw_fault),").unwrap();
    writeln!(out, "        .modality_code(modality_code), .clause_id(clause_id),").unwrap();
    writeln!(out, "        .penalty_surcharge_cents(penalty_surcharge_cents)").unwrap();
    writeln!(out, "    );\n").unwrap();

    writeln!(out, "    assign m_axis_tvalid = core_out_valid || core_hw_fault;").unwrap();
    writeln!(out, "    assign m_axis_tdata  = {{39'd0, core_hw_fault, penalty_surcharge_cents, clause_id, modality_code}};\n").unwrap();

    writeln!(out, "    logic [31:0] fault_counter;").unwrap();
    writeln!(out, "    always_ff @(posedge aclk) begin").unwrap();
    writeln!(out, "        if (rst) begin").unwrap();
    writeln!(out, "            fault_counter  <= 32'd0;").unwrap();
    writeln!(out, "            s_axil_arready <= 1'b1;").unwrap();
    writeln!(out, "            s_axil_rvalid  <= 1'b0;").unwrap();
    writeln!(out, "            s_axil_rdata   <= 32'd0;").unwrap();
    writeln!(out, "        end else begin").unwrap();
    writeln!(out, "            if (core_hw_fault && m_axis_tready) fault_counter <= fault_counter + 32'd1;").unwrap();
    writeln!(out, "            if (s_axil_arvalid && s_axil_arready) begin").unwrap();
    writeln!(out, "                s_axil_rvalid  <= 1'b1;").unwrap();
    writeln!(out, "                s_axil_arready <= 1'b0;").unwrap();
    // Read-only configuration diagnostics. Device provenance stays outside this bus.
    let policy_revision = u32::from(spec.uses_frozen_pilot_policy());
    writeln!(out, "                case (s_axil_araddr[4:2])").unwrap();
    writeln!(out, "                    3'd0: s_axil_rdata <= 32'd{policy_revision};").unwrap();
    writeln!(out, "                    3'd1: s_axil_rdata <= 32'd{};", spec.pipeline_stages).unwrap();
    writeln!(out, "                    3'd2: s_axil_rdata <= 32'd{};", spec.threshold_high_amount as u32).unwrap();
    writeln!(out, "                    3'd3: s_axil_rdata <= 32'd{};", spec.threshold_high_amount >> 32).unwrap();
    writeln!(out, "                    3'd4: s_axil_rdata <= 32'd{};", spec.max_grace_days).unwrap();
    writeln!(out, "                    3'd5: s_axil_rdata <= 32'd{};", spec.max_safe_amount as u32).unwrap();
    writeln!(out, "                    3'd6: s_axil_rdata <= 32'd{};", spec.max_safe_amount >> 32).unwrap();
    writeln!(out, "                    default: s_axil_rdata <= fault_counter;").unwrap();
    writeln!(out, "                endcase").unwrap();
    writeln!(out, "            end else if (s_axil_rvalid && s_axil_rready) begin").unwrap();
    writeln!(out, "                s_axil_rvalid  <= 1'b0;").unwrap();
    writeln!(out, "                s_axil_arready <= 1'b1;").unwrap();
    writeln!(out, "            end").unwrap();
    writeln!(out, "        end").unwrap();
    writeln!(out, "    end").unwrap();
    writeln!(out, "endmodule").unwrap();
    writeln!(out, "`default_nettype wire").unwrap();
    out
}

/// Steps 084 & 089: Parameterizable Multi-Core Array + Power-On Built-In Self-Test (BIST)
fn emit_array_bist_sv(spec: &MirModuleSpec) -> String {
    let mut out = String::new();
    writeln!(out, "// Auto-generated by mir2hdl (Steps 084 & 089: Power-On BIST Gate + Multi-Core Parallel Ready)").unwrap();
    writeln!(out, "`default_nettype none\n").unwrap();
    writeln!(out, "module {}_bist_top (", spec.module_name).unwrap();
    writeln!(out, "    input  wire        clk,").unwrap();
    writeln!(out, "    input  wire        rst,").unwrap();
    writeln!(out, "    output logic       bist_done,").unwrap();
    writeln!(out, "    output logic       bist_pass,").unwrap();
    writeln!(out, "    input  wire        ext_in_valid,").unwrap();
    writeln!(out, "    output wire        ext_in_ready,").unwrap();
    writeln!(out, "    input  wire        ext_in_jurisdiction,").unwrap();
    writeln!(out, "    input  wire [63:0] ext_amount_cents,").unwrap();
    writeln!(out, "    input  wire [31:0] ext_delay_days,").unwrap();
    writeln!(out, "    input  wire        ext_has_exemption,").unwrap();
    writeln!(out, "    input  wire [7:0]  ext_in_parity8,").unwrap();
    writeln!(out, "    output wire        ext_out_valid,").unwrap();
    writeln!(out, "    input  wire        ext_out_ready,").unwrap();
    writeln!(out, "    output wire        ext_hw_fault_out,").unwrap();
    writeln!(out, "    output wire [7:0]  ext_modality_code,").unwrap();
    writeln!(out, "    output wire [15:0] ext_clause_id,").unwrap();
    writeln!(out, "    output wire [63:0] ext_penalty_surcharge_cents").unwrap();
    writeln!(out, ");").unwrap();
    let bist_amt: u64 = 20_000_000;
    let bist_dly: u32 = 31;
    let bist_par: u8 = 0x01u8
        ^ (bist_amt as u8)
        ^ ((bist_amt >> 8) as u8)
        ^ ((bist_amt >> 16) as u8)
        ^ ((bist_amt >> 24) as u8)
        ^ ((bist_amt >> 32) as u8)
        ^ ((bist_amt >> 40) as u8)
        ^ ((bist_amt >> 48) as u8)
        ^ ((bist_amt >> 56) as u8)
        ^ (bist_dly as u8)
        ^ ((bist_dly >> 8) as u8)
        ^ ((bist_dly >> 16) as u8)
        ^ ((bist_dly >> 24) as u8)
        ^ 0xA5u8;
    writeln!(out, "    // Power-On BIST ROM vector: Prohibited corner case (amount=20_000_000, delay=31 => mod=2, clause=205, surcharge=1_000_000)").unwrap();
    writeln!(out, "    localparam logic [63:0] BIST_AMT = 64'd{};", bist_amt).unwrap();
    writeln!(out, "    localparam logic [31:0] BIST_DLY = 32'd{};", bist_dly).unwrap();
    writeln!(out, "    localparam logic [7:0]  BIST_PAR = 8'h{:02X};", bist_par).unwrap();
    writeln!(out, "    logic [3:0] bist_cnt;").unwrap();
    writeln!(out, "    wire bist_launch = (!bist_done) && (bist_cnt == 4'd0);").unwrap();
    writeln!(out, "    wire service_open = bist_done && bist_pass;\n").unwrap();

    writeln!(out, "    wire        core_in_valid = service_open ? ext_in_valid : bist_launch;").unwrap();
    writeln!(out, "    wire        core_in_ready;").unwrap();
    writeln!(out, "    wire        core_in_jur   = service_open ? ext_in_jurisdiction : 1'b1;").unwrap();
    writeln!(out, "    wire [63:0] core_amt      = service_open ? ext_amount_cents    : BIST_AMT;").unwrap();
    writeln!(out, "    wire [31:0] core_dly      = service_open ? ext_delay_days      : BIST_DLY;").unwrap();
    writeln!(out, "    wire        core_exm      = service_open ? ext_has_exemption   : 1'b0;").unwrap();
    writeln!(out, "    wire [7:0]  core_par      = service_open ? ext_in_parity8      : BIST_PAR;").unwrap();
    writeln!(out, "    wire        core_out_valid, core_hw_fault;").unwrap();
    writeln!(out, "    wire [7:0]  core_mod;").unwrap();
    writeln!(out, "    wire [15:0] core_cid;").unwrap();
    writeln!(out, "    wire [63:0] core_sur;\n").unwrap();

    writeln!(out, "    {} u_core (", spec.module_name).unwrap();
    writeln!(out, "        .clk(clk), .rst(rst),").unwrap();
    writeln!(out, "        .in_valid(core_in_valid), .in_ready(core_in_ready),").unwrap();
    writeln!(out, "        .in_jurisdiction(core_in_jur), .amount_cents(core_amt),").unwrap();
    writeln!(out, "        .delay_days(core_dly), .has_exemption(core_exm), .in_parity8(core_par),").unwrap();
    writeln!(out, "        .out_valid(core_out_valid), .out_ready(service_open ? ext_out_ready : 1'b1),").unwrap();
    writeln!(out, "        .hw_fault_out(core_hw_fault),").unwrap();
    writeln!(out, "        .modality_code(core_mod), .clause_id(core_cid), .penalty_surcharge_cents(core_sur)").unwrap();
    writeln!(out, "    );\n").unwrap();

    writeln!(out, "    assign ext_in_ready              = service_open && core_in_ready;").unwrap();
    writeln!(out, "    assign ext_out_valid             = service_open && core_out_valid;").unwrap();
    writeln!(out, "    assign ext_hw_fault_out          = service_open && core_hw_fault;").unwrap();
    writeln!(out, "    assign ext_modality_code         = core_mod;").unwrap();
    writeln!(out, "    assign ext_clause_id             = core_cid;").unwrap();
    writeln!(out, "    assign ext_penalty_surcharge_cents = core_sur;\n").unwrap();

    writeln!(out, "    always_ff @(posedge clk) begin").unwrap();
    writeln!(out, "        if (rst) begin").unwrap();
    writeln!(out, "            bist_done <= 1'b0;").unwrap();
    writeln!(out, "            bist_pass <= 1'b0;").unwrap();
    writeln!(out, "            bist_cnt  <= 4'd0;").unwrap();
    writeln!(out, "        end else if (!bist_done) begin").unwrap();
    writeln!(out, "            bist_cnt <= bist_cnt + 4'd1;").unwrap();
    writeln!(out, "            if (core_out_valid) begin").unwrap();
    writeln!(out, "                bist_done <= 1'b1;").unwrap();
    writeln!(out, "                bist_pass <= (!core_hw_fault) && (core_mod == 8'd2) && (core_cid == 16'd205) && (core_sur == 64'd1_000_000);").unwrap();
    writeln!(out, "            end else if (bist_cnt == 4'd12) begin").unwrap();
    writeln!(out, "                bist_done <= 1'b1;").unwrap();
    writeln!(out, "                bist_pass <= 1'b0;").unwrap();
    writeln!(out, "            end").unwrap();
    writeln!(out, "        end").unwrap();
    writeln!(out, "    end").unwrap();
    writeln!(out, "endmodule").unwrap();
    writeln!(out, "`default_nettype wire").unwrap();
    out
}

/// Step 084: M-Core Parallel Spatial Array (4-core Round-Robin Dispatcher + In-Order Collector
/// AND 4-lane True Parallel SIMD Spatial Array for 4x linear board throughput scaling).
fn emit_multi_core_array_sv(spec: &MirModuleSpec) -> String {
    let mut out = String::new();
    writeln!(out, "// Auto-generated by mir2hdl (Step 084: Multi-Core Parallel Spatial Array)").unwrap();
    writeln!(out, "`default_nettype none").unwrap();
    writeln!(out, "/* verilator lint_off DECLFILENAME */\n").unwrap();

    // Module 1: 4-Core Round-Robin Dispatcher + Strict In-Order Collector
    writeln!(out, "module {}_rr_array (", spec.module_name).unwrap();
    writeln!(out, "    input  wire        clk,").unwrap();
    writeln!(out, "    input  wire        rst,").unwrap();
    writeln!(out, "    input  wire        in_valid,").unwrap();
    writeln!(out, "    output wire        in_ready,").unwrap();
    writeln!(out, "    input  wire        in_jurisdiction,").unwrap();
    writeln!(out, "    input  wire [63:0] amount_cents,").unwrap();
    writeln!(out, "    input  wire [31:0] delay_days,").unwrap();
    writeln!(out, "    input  wire        has_exemption,").unwrap();
    writeln!(out, "    input  wire [7:0]  in_parity8,").unwrap();
    writeln!(out, "    output wire        out_valid,").unwrap();
    writeln!(out, "    input  wire        out_ready,").unwrap();
    writeln!(out, "    output wire        hw_fault_out,").unwrap();
    writeln!(out, "    output wire [7:0]  modality_code,").unwrap();
    writeln!(out, "    output wire [15:0] clause_id,").unwrap();
    writeln!(out, "    output wire [63:0] penalty_surcharge_cents").unwrap();
    writeln!(out, ");").unwrap();
    writeln!(out, "    logic [1:0] wr_ptr;").unwrap();
    writeln!(out, "    logic [1:0] rd_ptr;").unwrap();
    writeln!(out, "    wire [3:0]  lane_in_valid;").unwrap();
    writeln!(out, "    wire [3:0]  lane_in_ready;").unwrap();
    writeln!(out, "    wire [3:0]  lane_out_valid;").unwrap();
    writeln!(out, "    wire [3:0]  lane_out_ready;").unwrap();
    writeln!(out, "    wire [3:0]  lane_hw_fault;").unwrap();
    writeln!(out, "    wire [7:0]  lane_mod [0:3];").unwrap();
    writeln!(out, "    wire [15:0] lane_cid [0:3];").unwrap();
    writeln!(out, "    wire [63:0] lane_sur [0:3];\n").unwrap();

    writeln!(out, "    assign in_ready = lane_in_ready[wr_ptr];").unwrap();
    writeln!(out, "    genvar g;").unwrap();
    writeln!(out, "    generate").unwrap();
    writeln!(out, "        for (g = 0; g < 4; g = g + 1) begin : gen_rr_lane").unwrap();
    writeln!(out, "            assign lane_in_valid[g]  = in_valid && (wr_ptr == g[1:0]);").unwrap();
    writeln!(out, "            assign lane_out_ready[g] = out_ready && (rd_ptr == g[1:0]);").unwrap();
    writeln!(out, "            {} u_lane (", spec.module_name).unwrap();
    writeln!(out, "                .clk(clk), .rst(rst),").unwrap();
    writeln!(out, "                .in_valid(lane_in_valid[g]), .in_ready(lane_in_ready[g]),").unwrap();
    writeln!(out, "                .in_jurisdiction(in_jurisdiction), .amount_cents(amount_cents),").unwrap();
    writeln!(out, "                .delay_days(delay_days), .has_exemption(has_exemption), .in_parity8(in_parity8),").unwrap();
    writeln!(out, "                .out_valid(lane_out_valid[g]), .out_ready(lane_out_ready[g]),").unwrap();
    writeln!(out, "                .hw_fault_out(lane_hw_fault[g]),").unwrap();
    writeln!(out, "                .modality_code(lane_mod[g]), .clause_id(lane_cid[g]),").unwrap();
    writeln!(out, "                .penalty_surcharge_cents(lane_sur[g])").unwrap();
    writeln!(out, "            );").unwrap();
    writeln!(out, "        end").unwrap();
    writeln!(out, "    endgenerate\n").unwrap();

    writeln!(out, "    assign out_valid               = lane_out_valid[rd_ptr];").unwrap();
    writeln!(out, "    assign hw_fault_out            = lane_hw_fault[rd_ptr];").unwrap();
    writeln!(out, "    assign modality_code           = lane_mod[rd_ptr];").unwrap();
    writeln!(out, "    assign clause_id               = lane_cid[rd_ptr];").unwrap();
    writeln!(out, "    assign penalty_surcharge_cents = lane_sur[rd_ptr];").unwrap();
    writeln!(out, "    wire out_fire = (out_valid || hw_fault_out) && out_ready;").unwrap();
    writeln!(out, "    wire in_fire  = in_valid && in_ready;\n").unwrap();

    writeln!(out, "    always_ff @(posedge clk) begin").unwrap();
    writeln!(out, "        if (rst) begin").unwrap();
    writeln!(out, "            wr_ptr <= 2'd0;").unwrap();
    writeln!(out, "            rd_ptr <= 2'd0;").unwrap();
    writeln!(out, "        end else begin").unwrap();
    writeln!(out, "            if (in_fire)  wr_ptr <= wr_ptr + 2'd1;").unwrap();
    writeln!(out, "            if (out_fire) rd_ptr <= rd_ptr + 2'd1;").unwrap();
    writeln!(out, "        end").unwrap();
    writeln!(out, "    end").unwrap();
    writeln!(out, "endmodule\n").unwrap();

    // Module 2: 4-Lane True Parallel Spatial SIMD Array (4 verdicts/cycle = 4x linear throughput!)
    writeln!(out, "module {}_simd4 (", spec.module_name).unwrap();
    writeln!(out, "    input  wire         clk,").unwrap();
    writeln!(out, "    input  wire         rst,").unwrap();
    writeln!(out, "    input  wire [3:0]   in_valid,").unwrap();
    writeln!(out, "    output wire [3:0]   in_ready,").unwrap();
    writeln!(out, "    input  wire [3:0]   in_jurisdiction,").unwrap();
    writeln!(out, "    input  wire [255:0] amount_cents_vec,").unwrap();
    writeln!(out, "    input  wire [127:0] delay_days_vec,").unwrap();
    writeln!(out, "    input  wire [3:0]   has_exemption,").unwrap();
    writeln!(out, "    input  wire [31:0]  in_parity8_vec,").unwrap();
    writeln!(out, "    output wire [3:0]   out_valid,").unwrap();
    writeln!(out, "    input  wire [3:0]   out_ready,").unwrap();
    writeln!(out, "    output wire [3:0]   hw_fault_out,").unwrap();
    writeln!(out, "    output wire [31:0]  modality_code_vec,").unwrap();
    writeln!(out, "    output wire [63:0]  clause_id_vec,").unwrap();
    writeln!(out, "    output wire [255:0] penalty_surcharge_vec").unwrap();
    writeln!(out, ");").unwrap();
    writeln!(out, "    genvar lane;").unwrap();
    writeln!(out, "    generate").unwrap();
    writeln!(out, "        for (lane = 0; lane < 4; lane = lane + 1) begin : gen_simd4").unwrap();
    writeln!(out, "            {} u_core (", spec.module_name).unwrap();
    writeln!(out, "                .clk(clk), .rst(rst),").unwrap();
    writeln!(out, "                .in_valid(in_valid[lane]), .in_ready(in_ready[lane]),").unwrap();
    writeln!(out, "                .in_jurisdiction(in_jurisdiction[lane]),").unwrap();
    writeln!(out, "                .amount_cents(amount_cents_vec[lane*64 +: 64]),").unwrap();
    writeln!(out, "                .delay_days(delay_days_vec[lane*32 +: 32]),").unwrap();
    writeln!(out, "                .has_exemption(has_exemption[lane]),").unwrap();
    writeln!(out, "                .in_parity8(in_parity8_vec[lane*8 +: 8]),").unwrap();
    writeln!(out, "                .out_valid(out_valid[lane]), .out_ready(out_ready[lane]),").unwrap();
    writeln!(out, "                .hw_fault_out(hw_fault_out[lane]),").unwrap();
    writeln!(out, "                .modality_code(modality_code_vec[lane*8 +: 8]),").unwrap();
    writeln!(out, "                .clause_id(clause_id_vec[lane*16 +: 16]),").unwrap();
    writeln!(out, "                .penalty_surcharge_cents(penalty_surcharge_vec[lane*64 +: 64])").unwrap();
    writeln!(out, "            );").unwrap();
    writeln!(out, "        end").unwrap();
    writeln!(out, "    endgenerate").unwrap();
    writeln!(out, "endmodule").unwrap();
    writeln!(out, "`default_nettype wire").unwrap();
    out
}

/// Steps 061-064: True Formal Miter Equivalence Circuit comparing 0-cycle ref_comb (delayed K cycles under identical stall)
/// against the K-stage pipelined RTL core over ALL 2^N inputs + unconstrained random backpressure `out_ready`.
fn emit_miter_equiv_sv(spec: &MirModuleSpec) -> String {
    let k = spec.pipeline_stages;
    let mut out = String::new();
    writeln!(out, "// Auto-generated by mir2hdl (Steps 061-064: Formal Miter Equivalence Certificate)").unwrap();
    writeln!(out, "// Proves bit-exact equivalence between ref_comb (delayed K={} cycles) and pipelined core", k).unwrap();
    writeln!(out, "// under arbitrary inputs, arbitrary rst, arbitrary parity/domain faults, and arbitrary out_ready backpressure.").unwrap();
    writeln!(out, "`default_nettype none\n").unwrap();

    writeln!(out, "module miter_equiv (").unwrap();
    writeln!(out, "    input  wire        clk,").unwrap();
    writeln!(out, "    input  wire        rst,").unwrap();
    writeln!(out, "    input  wire        in_valid,").unwrap();
    writeln!(out, "    input  wire        in_jurisdiction,").unwrap();
    writeln!(out, "    input  wire [63:0] amount_cents,").unwrap();
    writeln!(out, "    input  wire [31:0] delay_days,").unwrap();
    writeln!(out, "    input  wire        has_exemption,").unwrap();
    writeln!(out, "    input  wire [7:0]  in_parity8,").unwrap();
    writeln!(out, "    input  wire        out_ready").unwrap();
    writeln!(out, ");").unwrap();
    writeln!(out, "    localparam int K = {};\n", k).unwrap();

    // 1. Combinational Golden Reference
    writeln!(out, "    wire        ref_fault;").unwrap();
    writeln!(out, "    wire [7:0]  ref_mod;").unwrap();
    writeln!(out, "    wire [15:0] ref_cid;").unwrap();
    writeln!(out, "    wire [63:0] ref_sur;").unwrap();
    writeln!(out, "    {}_ref_comb u_ref (", spec.module_name).unwrap();
    writeln!(out, "        .in_jurisdiction(in_jurisdiction), .amount_cents(amount_cents),").unwrap();
    writeln!(out, "        .delay_days(delay_days), .has_exemption(has_exemption), .in_parity8(in_parity8),").unwrap();
    writeln!(out, "        .ref_fault(ref_fault), .modality_code(ref_mod),").unwrap();
    writeln!(out, "        .clause_id(ref_cid), .penalty_surcharge_cents(ref_sur)").unwrap();
    writeln!(out, "    );\n").unwrap();

    // 2. Pipelined DUT Core
    writeln!(out, "    wire        dut_in_ready, dut_out_valid, dut_hw_fault;").unwrap();
    writeln!(out, "    wire [7:0]  dut_mod;").unwrap();
    writeln!(out, "    wire [15:0] dut_cid;").unwrap();
    writeln!(out, "    wire [63:0] dut_sur;").unwrap();
    writeln!(out, "    {} u_dut (", spec.module_name).unwrap();
    writeln!(out, "        .clk(clk), .rst(rst),").unwrap();
    writeln!(out, "        .in_valid(in_valid), .in_ready(dut_in_ready),").unwrap();
    writeln!(out, "        .in_jurisdiction(in_jurisdiction), .amount_cents(amount_cents),").unwrap();
    writeln!(out, "        .delay_days(delay_days), .has_exemption(has_exemption), .in_parity8(in_parity8),").unwrap();
    writeln!(out, "        .out_valid(dut_out_valid), .out_ready(out_ready), .hw_fault_out(dut_hw_fault),").unwrap();
    writeln!(out, "        .modality_code(dut_mod), .clause_id(dut_cid), .penalty_surcharge_cents(dut_sur)").unwrap();
    writeln!(out, "    );\n").unwrap();

    // 3. Ideal K-cycle Reference Delay Line driven by exact same reset and stall (!dut_in_ready)
    writeln!(out, "    logic        sh_valid [0:K-1];").unwrap();
    writeln!(out, "    logic        sh_fault [0:K-1];").unwrap();
    writeln!(out, "    logic [7:0]  sh_mod   [0:K-1];").unwrap();
    writeln!(out, "    logic [15:0] sh_cid   [0:K-1];").unwrap();
    writeln!(out, "    logic [63:0] sh_sur   [0:K-1];").unwrap();
    writeln!(out, "    logic        seen_reset;").unwrap();
    writeln!(out, "    initial seen_reset = 1'b0;\n").unwrap();

    writeln!(out, "    integer i;").unwrap();
    writeln!(out, "    always_ff @(posedge clk) begin").unwrap();
    writeln!(out, "        if (rst) begin").unwrap();
    writeln!(out, "            seen_reset <= 1'b1;").unwrap();
    writeln!(out, "            for (i = 0; i < K; i = i + 1) begin").unwrap();
    writeln!(out, "                sh_valid[i] <= 1'b0;").unwrap();
    writeln!(out, "                sh_fault[i] <= 1'b0;").unwrap();
    writeln!(out, "                sh_mod[i]   <= 8'd0;").unwrap();
    writeln!(out, "                sh_cid[i]   <= 16'd0;").unwrap();
    writeln!(out, "                sh_sur[i]   <= 64'd0;").unwrap();
    writeln!(out, "            end").unwrap();
    writeln!(out, "        end else if (dut_in_ready) begin").unwrap();
    writeln!(out, "            sh_valid[0] <= in_valid && !ref_fault;").unwrap();
    writeln!(out, "            sh_fault[0] <= in_valid && ref_fault;").unwrap();
    writeln!(out, "            sh_mod[0]   <= (in_valid && !ref_fault) ? ref_mod : 8'd0;").unwrap();
    writeln!(out, "            sh_cid[0]   <= (in_valid && !ref_fault) ? ref_cid : 16'd0;").unwrap();
    writeln!(out, "            sh_sur[0]   <= (in_valid && !ref_fault) ? ref_sur : 64'd0;").unwrap();
    writeln!(out, "            for (i = 1; i < K; i = i + 1) begin").unwrap();
    writeln!(out, "                sh_valid[i] <= sh_valid[i-1];").unwrap();
    writeln!(out, "                sh_fault[i] <= sh_fault[i-1];").unwrap();
    writeln!(out, "                sh_mod[i]   <= sh_mod[i-1];").unwrap();
    writeln!(out, "                sh_cid[i]   <= sh_cid[i-1];").unwrap();
    writeln!(out, "                sh_sur[i]   <= sh_sur[i-1];").unwrap();
    writeln!(out, "            end").unwrap();
    writeln!(out, "        end").unwrap();
    writeln!(out, "    end\n").unwrap();

    // 4. Formal Miter Equivalence Assertions
    writeln!(out, "    `ifdef FORMAL").unwrap();
    writeln!(out, "    // Start from reset on cycle 0 so BMC explores all reachable post-reset behaviors").unwrap();
    writeln!(out, "    initial assume(rst);").unwrap();
    writeln!(out, "    always @(posedge clk) begin").unwrap();
    writeln!(out, "        if (seen_reset) begin").unwrap();
    writeln!(out, "            // Bit-exact Miter Equivalence: UNSAT iff zero difference across all 2^N inputs & backpressure").unwrap();
    writeln!(out, "            assert(dut_out_valid == sh_valid[K-1]);").unwrap();
    writeln!(out, "            assert(dut_hw_fault  == sh_fault[K-1]);").unwrap();
    writeln!(out, "            assert(dut_mod       == sh_mod[K-1]);").unwrap();
    writeln!(out, "            assert(dut_cid       == sh_cid[K-1]);").unwrap();
    writeln!(out, "            assert(dut_sur       == sh_sur[K-1]);").unwrap();
    writeln!(out, "            // Statutory domain invariants").unwrap();
    writeln!(out, "            if (dut_out_valid) begin").unwrap();
    writeln!(out, "                assert(dut_mod <= 8'd4);").unwrap();
    writeln!(out, "                assert(!dut_hw_fault);").unwrap();
    writeln!(out, "            end").unwrap();
    writeln!(out, "            // Fail-safe output zeroing on fault").unwrap();
    writeln!(out, "            if (dut_hw_fault) begin").unwrap();
    writeln!(out, "                assert(!dut_out_valid);").unwrap();
    writeln!(out, "                assert(dut_mod == 8'd0 && dut_cid == 16'd0 && dut_sur == 64'd0);").unwrap();
    writeln!(out, "            end").unwrap();
    writeln!(out, "        end").unwrap();
    writeln!(out, "    end").unwrap();
    writeln!(out, "    `endif").unwrap();
    writeln!(out, "endmodule").unwrap();
    writeln!(out, "`default_nettype wire").unwrap();
    out
}

fn emit_miter_equiv_sby(spec: &MirModuleSpec) -> String {
    let mut out = String::new();
    writeln!(out, "[tasks]").unwrap();
    writeln!(out, "bmc_miter").unwrap();
    writeln!(out, "prove_pdr").unwrap();
    writeln!(out, "").unwrap();
    writeln!(out, "[options]").unwrap();
    writeln!(out, "bmc_miter: mode bmc").unwrap();
    writeln!(out, "bmc_miter: depth 6").unwrap();
    writeln!(out, "prove_pdr: mode prove").unwrap();
    writeln!(out, "prove_pdr: depth 20").unwrap();
    writeln!(out, "").unwrap();
    writeln!(out, "[engines]").unwrap();
    writeln!(out, "bmc_miter: abc bmc3").unwrap();
    writeln!(out, "prove_pdr: abc pdr").unwrap();
    writeln!(out, "").unwrap();
    writeln!(out, "[script]").unwrap();
    writeln!(out, "read -formal -DFORMAL {}_ref_comb.sv", spec.module_name).unwrap();
    writeln!(out, "read -formal -DFORMAL {}.sv", spec.module_name).unwrap();
    writeln!(out, "read -formal -DFORMAL miter_equiv.sv").unwrap();
    writeln!(out, "prep -top miter_equiv").unwrap();
    writeln!(out, "").unwrap();
    writeln!(out, "[files]").unwrap();
    writeln!(out, "{}_ref_comb.sv", spec.module_name).unwrap();
    writeln!(out, "{}.sv", spec.module_name).unwrap();
    writeln!(out, "miter_equiv.sv").unwrap();
    out
}

fn emit_register_map_json(spec: &MirModuleSpec, map: &RegisterBitMap) -> String {
    let mut out = String::new();
    writeln!(out, "{{").unwrap();
    writeln!(out, "  \"module_name\": \"{}\",", spec.module_name).unwrap();
    writeln!(out, "  \"spec_version_tag\": \"{}\",", spec.policy_label()).unwrap();
    writeln!(out, "  \"pipeline_latency_cycles\": {},", spec.pipeline_stages).unwrap();
    writeln!(out, "  \"axil_policy_register_offsets\": {{\"policy_revision\": 0, \"pipeline_latency\": 4, \"threshold_low\": 8, \"threshold_high\": 12, \"grace_days\": 16, \"max_safe_low\": 20, \"max_safe_high\": 24, \"fault_count\": 28}},").unwrap();
    writeln!(out, "  \"input_total_bits\": {},", map.input_total_bits).unwrap();
    writeln!(out, "  \"output_total_bits\": {},", map.output_total_bits).unwrap();
    writeln!(out, "  \"inputs\": [").unwrap();
    for (i, f) in map.input_fields.iter().enumerate() {
        let comma = if i + 1 == map.input_fields.len() { "" } else { "," };
        writeln!(
            out,
            "    {{\"name\": \"{}\", \"width\": {}, \"lsb\": {}, \"msb\": {}}}{}",
            f.name, f.bit_width, f.lsb, f.msb, comma
        )
        .unwrap();
    }
    writeln!(out, "  ],").unwrap();
    writeln!(out, "  \"outputs\": [").unwrap();
    for (i, f) in map.output_fields.iter().enumerate() {
        let comma = if i + 1 == map.output_fields.len() { "" } else { "," };
        writeln!(
            out,
            "    {{\"name\": \"{}\", \"width\": {}, \"lsb\": {}, \"msb\": {}}}{}",
            f.name, f.bit_width, f.lsb, f.msb, comma
        )
        .unwrap();
    }
    writeln!(out, "  ]").unwrap();
    writeln!(out, "}}").unwrap();
    out
}

fn emit_mir_snapshot_json(spec: &MirModuleSpec) -> String {
    let mut out = String::new();
    writeln!(out, "{{").unwrap();
    writeln!(out, "  \"schema\": \"rattle-hw-mir-v1\",").unwrap();
    writeln!(out, "  \"module_name\": \"{}\",", spec.module_name).unwrap();
    writeln!(out, "  \"spec_version_tag\": \"{}\",", spec.policy_label()).unwrap();
    writeln!(out, "  \"pipeline_stages\": {},", spec.pipeline_stages).unwrap();
    writeln!(out, "  \"threshold_high_amount\": {},", spec.threshold_high_amount).unwrap();
    writeln!(out, "  \"max_grace_days\": {},", spec.max_grace_days).unwrap();
    writeln!(out, "  \"max_safe_amount\": {},", spec.max_safe_amount).unwrap();
    writeln!(out, "  \"synthesizability\": {{").unwrap();
    writeln!(out, "    \"heap_alloc\": {},", spec.contains_heap_alloc).unwrap();
    writeln!(out, "    \"unbounded_loop\": {},", spec.contains_unbounded_loop).unwrap();
    writeln!(out, "    \"extern_ffi\": {},", spec.contains_extern_ffi).unwrap();
    writeln!(out, "    \"recursion\": {}", spec.contains_recursion).unwrap();
    writeln!(out, "  }},").unwrap();
    writeln!(out, "  \"default_outputs\": {{").unwrap();
    for (i, (name, value)) in spec.default_outputs.iter().enumerate() {
        let comma = if i + 1 == spec.default_outputs.len() { "" } else { "," };
        writeln!(out, "    \"{name}\": \"{}\"{comma}", emit_sv_expr(value)).unwrap();
    }
    writeln!(out, "  }},").unwrap();
    writeln!(out, "  \"rules\": [").unwrap();
    for (i, rule) in spec.rules.iter().enumerate() {
        writeln!(out, "    {{\"label\": \"{}\", \"condition\": \"{}\", \"assignments\": {{",
            rule.label, emit_sv_expr(&rule.condition)).unwrap();
        for (j, (name, value)) in rule.assignments.iter().enumerate() {
            let comma = if j + 1 == rule.assignments.len() { "" } else { "," };
            writeln!(out, "      \"{name}\": \"{}\"{comma}", emit_sv_expr(value)).unwrap();
        }
        let comma = if i + 1 == spec.rules.len() { "" } else { "," };
        writeln!(out, "    }}}}{comma}").unwrap();
    }
    writeln!(out, "  ],").unwrap();
    writeln!(out, "  \"rule_count\": {}", spec.rules.len()).unwrap();
    writeln!(out, "}}").unwrap();
    out
}
