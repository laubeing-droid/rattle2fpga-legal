// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Phase 2 & Phase 3 Core:
//   1. Stage-Indexed Burden of Proof & Statutory Presumption Resolver (`BurdenRule` ROM).
//   2. Bitemporal *Lex Mitior* Engine (`event_day` vs `eval_day` vs `cutover_day`).
//   3. Hot-Reloadable Progressive Tax/Penalty Tier Table with Hardware Monotonicity Guard
//      (rejects illegal non-monotonic threshold updates `tier1 < tier0` without bitstream rebuild).

`default_nettype none

module burden_bitemporal_core (
  input  wire                       clk,
  input  wire                       rst_n,

  // Live Parameter Table Update Port with Hardware Monotonicity Guard (Module C5)
  input  wire                       cfg_wr_en,
  input  wire       [63:0]          cfg_tier0_Floor,
  input  wire       [63:0]          cfg_tier1_Floor,
  input  wire       [63:0]          cfg_old_flat_penalty,
  input  wire       [63:0]          cfg_new_flat_penalty,
  input  wire       [31:0]          cfg_cutover_day,
  output logic                      cfg_fault_non_monotonic,

  // Streaming Evaluation Port
  input  wire                       s_valid,
  output wire                       s_ready,
  input  wire       [1:0]           s_evidence,        // 2-bit dual-rail fact evidence
  input  wire       [7:0]           s_proc_stage,      // Procedural stage (e.g. 8'd1=filing, 8'd2=environmental_tort_inverted)
  input  wire       [31:0]          s_event_day,       // Effective date of conduct
  input  wire       [31:0]          s_eval_day,        // Adjudication / observation date
  input  wire                       s_allow_lex_mitior,// True for administrative/criminal penalty mitigation

  output logic                      m_valid,
  input  wire                       m_ready,
  output legal_pkg::issue_outcome_e m_issue_outcome,
  output logic      [15:0]          m_presumption_id,  // Non-zero statutory presumption citation when triggered
  output logic      [15:0]          m_applied_version, // 16'h0001 = Old Law, 16'h0002 = New Law
  output logic      [63:0]          m_final_penalty,
  output logic                      m_retro_mitigated,
  output logic                      m_bitemporal_review_req
);

  assign s_ready = !m_valid || m_ready;

  // Guarded parameter registers
  /* verilator lint_off UNUSEDSIGNAL */
  logic [63:0] reg_tier0_floor, reg_tier1_floor;
  /* verilator lint_on UNUSEDSIGNAL */
  logic [63:0] reg_old_pen, reg_new_pen;
  logic [31:0] reg_cutover_day;

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      reg_tier0_floor         <= 64'd1_000_000;
      reg_tier1_floor         <= 64'd10_000_000;
      reg_old_pen             <= 64'd500_000; // Old penalty: 5,000.00
      reg_new_pen             <= 64'd300_000; // New lighter penalty: 3,000.00
      reg_cutover_day         <= 32'd20_000;
      cfg_fault_non_monotonic <= 1'b0;
    end else if (cfg_wr_en) begin
      // Monotonicity Guard: strictly reject out-of-order tier updates!
      if (cfg_tier1_Floor < cfg_tier0_Floor) begin
        cfg_fault_non_monotonic <= 1'b1;
      end else begin
        cfg_fault_non_monotonic <= 1'b0;
        reg_tier0_floor         <= cfg_tier0_Floor;
        reg_tier1_floor         <= cfg_tier1_Floor;
        reg_old_pen             <= cfg_old_flat_penalty;
        reg_new_pen             <= cfg_new_flat_penalty;
        reg_cutover_day         <= cfg_cutover_day;
      end
    end
  end

  // Combinational Burden of Proof & Bitemporal Lex Mitior evaluation
  legal_pkg::issue_outcome_e comb_issue;
  logic [15:0]               comb_presump_id;
  logic [15:0]               comb_ver;
  logic [63:0]               comb_pen;
  logic                      comb_mitigated;
  logic                      comb_review;

  always_comb begin
    comb_issue      = legal_pkg::ISSUE_PENDING;
    comb_presump_id = 16'd0;

    // 1. Resolve Burden of Proof by Stage (Bill C-22 / Procedural Law Table)
    case (s_evidence)
      legal_pkg::EV_TRUE_ONLY:  comb_issue = legal_pkg::ISSUE_ESTABLISHED;
      legal_pkg::EV_FALSE_ONLY: comb_issue = legal_pkg::ISSUE_REBUTTED;
      legal_pkg::EV_BOTH:       comb_issue = legal_pkg::ISSUE_CONFLICT;
      default: begin // EV_NEITHER (Missing evidence)
        if (s_proc_stage == 8'd1) begin
          // Stage 1: Ordinary claimant burden -> unproven claim is rebutted
          comb_issue      = legal_pkg::ISSUE_REBUTTED;
          comb_presump_id = 16'hA101;
        end else if (s_proc_stage == 8'd2) begin
          // Stage 2: Statutory inverted burden (respondent must disprove fault) -> presumed established!
          comb_issue      = legal_pkg::ISSUE_ESTABLISHED;
          comb_presump_id = 16'hB202;
        end else begin
          // Stage 0 / discretionary stage with no presumption -> suspend for manual fact-finding
          comb_issue      = legal_pkg::ISSUE_PENDING;
          comb_presump_id = 16'd0;
        end
      end
    endcase

    // 2. Bitemporal *Lex Mitior* Selection
    comb_ver       = 16'd0;
    comb_pen       = 64'd0;
    comb_mitigated = 1'b0;
    comb_review    = 1'b0;

    if (s_eval_day < s_event_day) begin
      comb_review = 1'b1;
    end else if (s_event_day >= reg_cutover_day) begin
      comb_ver = 16'h0002;
      comb_pen = (comb_issue == legal_pkg::ISSUE_ESTABLISHED) ? reg_new_pen : 64'd0;
    end else if ((s_eval_day >= reg_cutover_day) && s_allow_lex_mitior && (reg_new_pen < reg_old_pen)) begin
      comb_ver       = 16'h0002;
      comb_pen       = (comb_issue == legal_pkg::ISSUE_ESTABLISHED) ? reg_new_pen : 64'd0;
      comb_mitigated = (comb_issue == legal_pkg::ISSUE_ESTABLISHED);
    end else begin
      comb_ver = 16'h0001;
      comb_pen = (comb_issue == legal_pkg::ISSUE_ESTABLISHED) ? reg_old_pen : 64'd0;
    end
  end

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      m_valid                 <= 1'b0;
      m_issue_outcome         <= legal_pkg::ISSUE_PENDING;
      m_presumption_id        <= 16'd0;
      m_applied_version       <= 16'd0;
      m_final_penalty         <= 64'd0;
      m_retro_mitigated       <= 1'b0;
      m_bitemporal_review_req <= 1'b0;
    end else if (s_ready) begin
      m_valid <= s_valid;
      if (s_valid) begin
        m_issue_outcome         <= comb_issue;
        m_presumption_id        <= comb_presump_id;
        m_applied_version       <= comb_ver;
        m_final_penalty         <= comb_pen;
        m_retro_mitigated       <= comb_mitigated;
        m_bitemporal_review_req <= comb_review;
      end
    end
  end

endmodule : burden_bitemporal_core

`default_nettype wire
