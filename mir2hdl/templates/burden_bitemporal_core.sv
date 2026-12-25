// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Phase 2 & Phase 3 Core:
//   1. Stage-Indexed Burden of Proof & Statutory Presumption Resolver (`BurdenRule` ROM).
//   2. Bitemporal *Lex Mitior* Engine (`event_day` vs `eval_day` vs `cutover_day`).
//   3. Policy fixed in the reviewed build. A change requires a new image.

`default_nettype none

module burden_bitemporal_core (
  input  wire                       clk,
  input  wire                       rst_n,

  // Streaming Evaluation Port
  input  wire                       s_valid,
  output wire                       s_ready,
  input  wire       [1:0]           s_evidence,        // 2-bit dual-rail fact evidence
  input  wire       [31:0]          s_event_day,       // Effective date of conduct
  input  wire       [31:0]          s_eval_day,        // Adjudication / observation date
  // Independent one-shot context from the verified procedure router.
  input  wire                       procedure_valid,
  output wire                       procedure_ready,
  input  wire       [1:0]           procedure_evidence,
  input  wire       [31:0]          procedure_event_day,
  input  wire       [31:0]          procedure_eval_day,
  input  wire       [7:0]           procedure_stage,
  input  wire                       procedure_allow_lex_mitior,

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
  assign procedure_ready = s_valid && s_ready;
  wire procedure_bound = procedure_valid &&
                         ({procedure_evidence, procedure_event_day, procedure_eval_day} ==
                          {s_evidence, s_event_day, s_eval_day});

  localparam logic [63:0] OLD_FLAT_PENALTY = 64'd500_000;
  localparam logic [63:0] NEW_FLAT_PENALTY = 64'd300_000;
  localparam logic [31:0] CUTOVER_DAY = 32'd20_000;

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

    comb_ver       = 16'd0;
    comb_pen       = 64'd0;
    comb_mitigated = 1'b0;
    comb_review    = !procedure_bound;

    if (procedure_bound) begin
      // 1. Resolve Burden of Proof by Stage (Bill C-22 / Procedural Law Table)
      case (s_evidence)
        legal_pkg::EV_TRUE_ONLY:  comb_issue = legal_pkg::ISSUE_ESTABLISHED;
        legal_pkg::EV_FALSE_ONLY: comb_issue = legal_pkg::ISSUE_REBUTTED;
        legal_pkg::EV_BOTH:       comb_issue = legal_pkg::ISSUE_CONFLICT;
        default: begin // EV_NEITHER (Missing evidence)
          if (procedure_stage == 8'd1) begin
            // Stage 1: Ordinary claimant burden -> unproven claim is rebutted
            comb_issue      = legal_pkg::ISSUE_REBUTTED;
            comb_presump_id = 16'hA101;
          end else if (procedure_stage == 8'd2) begin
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
      if (s_eval_day < s_event_day) begin
        comb_review = 1'b1;
      end else if (s_event_day >= CUTOVER_DAY) begin
        comb_ver = 16'h0002;
        comb_pen = (comb_issue == legal_pkg::ISSUE_ESTABLISHED) ? NEW_FLAT_PENALTY : 64'd0;
      end else if ((s_eval_day >= CUTOVER_DAY) && procedure_allow_lex_mitior && (NEW_FLAT_PENALTY < OLD_FLAT_PENALTY)) begin
        comb_ver       = 16'h0002;
        comb_pen       = (comb_issue == legal_pkg::ISSUE_ESTABLISHED) ? NEW_FLAT_PENALTY : 64'd0;
        comb_mitigated = (comb_issue == legal_pkg::ISSUE_ESTABLISHED);
      end else begin
        comb_ver = 16'h0001;
        comb_pen = (comb_issue == legal_pkg::ISSUE_ESTABLISHED) ? OLD_FLAT_PENALTY : 64'd0;
      end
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

`ifdef FORMAL
  logic f_past_valid = 1'b0;
  always @(posedge clk) begin
    f_past_valid <= 1'b1;
    if (!f_past_valid)
      assume (!rst_n);
    if (f_past_valid && rst_n && $past(rst_n && s_valid && s_ready && !procedure_bound)) begin
      assert (m_valid && m_bitemporal_review_req && !m_retro_mitigated);
      assert (m_issue_outcome == legal_pkg::ISSUE_PENDING);
      assert ({m_presumption_id, m_applied_version, m_final_penalty} == 96'd0);
    end
  end
`endif

endmodule : burden_bitemporal_core

`default_nettype wire
