// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// rtl/dag_verdict_core.sv — InputGuard + Narrowing + CSE + Static Priority DAG + 96-bit /20 + YorumOzeti5
`default_nettype none

module dag_verdict_core #(
  parameter logic [43:0] PARAM_HIGH_VAL_CENTS = 44'd10_000_000,
  parameter logic [11:0] PARAM_OVERDUE_DAYS   = 12'd30
) (
  input  wire                        clk,
  input  wire                        rst_n,
  input  wire                        s_valid,
  output wire                        s_ready,
  input  wire        [1:0]           s_ev_jurisdiction,
  input  wire        [1:0]           s_ev_exemption,
  input  wire                        s_has_discretion_flag,
  input  wire        [63:0]          s_amount_cents,
  input  wire        [63:0]          s_delay_days,
  input  wire                        s_inject_test_cycle,

  output logic                       m_valid,
  input  wire                        m_ready,
  output legal_pkg::verdict_status_e m_status,
  output legal_pkg::modality_e       m_modality,
  output logic       [15:0]          m_clause_id,
  output logic       [63:0]          m_surcharge_cents,
  output logic       [4:0]           m_active_mask,
  output logic       [4:0]           m_winner_mask,
  output logic       [4:0]           m_summary5
);

  assign s_ready = !m_valid || m_ready;

  // 1. Full-width physical InputGuard
  wire fault_input_oob = (s_amount_cents > 64'd10_000_000_000_000) || (s_delay_days > 64'd3650);

  // 2. Contract-narrowed internal signals (saved 72 bits)
  wire [43:0] amount_cents_narrow = s_amount_cents[43:0];
  wire [11:0] delay_days_narrow   = s_delay_days[11:0];

  // 3. CSE-deduplicated shared atomic predicates (synthesized once across all 5 rules!)
  wire cse_pred_j_true   = (s_ev_jurisdiction == legal_pkg::EV_TRUE_ONLY);
  wire cse_pred_high_val = (amount_cents_narrow >= PARAM_HIGH_VAL_CENTS);
  wire cse_pred_overdue  = (delay_days_narrow > PARAM_OVERDUE_DAYS);

  wire any_missing  = (s_ev_jurisdiction == legal_pkg::EV_NEITHER) ||
                      (cse_pred_j_true && (s_ev_exemption == legal_pkg::EV_NEITHER));
  wire any_ev_clash = (s_ev_jurisdiction == legal_pkg::EV_BOTH) ||
                      (s_ev_exemption == legal_pkg::EV_BOTH);

  /* verilator lint_off UNUSEDSIGNAL */
  wire [95:0] div20_prod96   = {52'd0, amount_cents_narrow} * 96'h0000_0000_0000_0CCC_CCCC_CCCD;
  /* verilator lint_on UNUSEDSIGNAL */
  wire [63:0] div20_quotient = {16'd0, div20_prod96[95:48]};

  logic [4:0]                 comb_active, comb_winners;
  logic [4:0]                 dom0, dom1, dom2, dom3, dom4;
  logic                       comb_winners_onehot;
  legal_pkg::verdict_status_e comb_status;
  legal_pkg::modality_e       comb_modality;
  logic [15:0]                comb_clause_id;
  logic [63:0]                comb_surcharge;
  logic [4:0]                 comb_summary5;

  always_comb begin
    comb_active         = 5'd0;
    comb_winners        = 5'd0;
    comb_winners_onehot = 1'b0;
    comb_status         = legal_pkg::STATUS_NO_RULE;
    comb_modality       = legal_pkg::MOD_NONE;
    comb_clause_id      = 16'd0;
    comb_surcharge      = 64'd0;
    comb_summary5       = 5'd0;

    dom0 = 5'b00000;
    dom1 = 5'b00001;
    dom2 = s_inject_test_cycle ? 5'b01011 : 5'b00011;
    dom3 = 5'b00111;
    dom4 = 5'b01111;

    if (fault_input_oob) begin
      comb_status   = legal_pkg::STATUS_INPUT_REJECTED;
      comb_summary5 = legal_pkg::YORUM_CONFLICT;
    end else if (any_ev_clash || any_missing || s_has_discretion_flag) begin
      comb_status   = any_ev_clash ? legal_pkg::STATUS_CONFLICT : legal_pkg::STATUS_PENDING_REVIEW;
      comb_summary5 = (s_has_discretion_flag ? legal_pkg::YORUM_DISCRETION : 5'd0)
                    | (any_missing           ? legal_pkg::YORUM_MISSING    : 5'd0)
                    | (any_ev_clash          ? legal_pkg::YORUM_CONFLICT   : 5'd0);
    end else begin
      comb_active[0] = (s_ev_jurisdiction == legal_pkg::EV_FALSE_ONLY);
      comb_active[1] = cse_pred_j_true && (s_ev_exemption == legal_pkg::EV_TRUE_ONLY);
      comb_active[2] = cse_pred_j_true && cse_pred_high_val && cse_pred_overdue;
      comb_active[3] = cse_pred_j_true && cse_pred_high_val && !cse_pred_overdue;
      comb_active[4] = cse_pred_j_true && !cse_pred_high_val;

      comb_winners[0] = comb_active[0] && ((comb_active & dom0) == 5'd0);
      comb_winners[1] = comb_active[1] && ((comb_active & dom1) == 5'd0);
      comb_winners[2] = comb_active[2] && ((comb_active & dom2) == 5'd0);
      comb_winners[3] = comb_active[3] && ((comb_active & dom3) == 5'd0);
      comb_winners[4] = comb_active[4] && ((comb_active & dom4) == 5'd0);

      comb_winners_onehot = (comb_winners != 5'd0) && ((comb_winners & (comb_winners - 5'd1)) == 5'd0);

      if (comb_active == 5'd0) begin
        comb_status   = legal_pkg::STATUS_NO_RULE;
        comb_summary5 = legal_pkg::YORUM_CONFLICT;
      end else if (!comb_winners_onehot) begin
        comb_status   = legal_pkg::STATUS_CONFLICT;
        comb_summary5 = legal_pkg::YORUM_CONFLICT;
      end else begin
        comb_status = legal_pkg::STATUS_UNIQUE;
        unique case (comb_winners)
          5'b00001: begin comb_modality = legal_pkg::MOD_OUT_OF_SCOPE; comb_clause_id = 16'd101; comb_summary5 = legal_pkg::YORUM_SATISFIED; end
          5'b00010: begin comb_modality = legal_pkg::MOD_EXEMPT;       comb_clause_id = 16'd102; comb_summary5 = legal_pkg::YORUM_SATISFIED; end
          5'b00100: begin comb_modality = legal_pkg::MOD_PROHIBITED;   comb_clause_id = 16'd205; comb_summary5 = legal_pkg::YORUM_VIOLATED;  end
          5'b01000: begin
            comb_modality  = legal_pkg::MOD_OBLIGATED;
            comb_clause_id = 16'd204;
            comb_surcharge = div20_quotient;
            comb_summary5  = legal_pkg::YORUM_SATISFIED | legal_pkg::YORUM_VIOLATED;
          end
          5'b10000: begin comb_modality = legal_pkg::MOD_PERMITTED;    comb_clause_id = 16'd100; comb_summary5 = legal_pkg::YORUM_SATISFIED; end
          default:  begin comb_status = legal_pkg::STATUS_CONFLICT;    comb_modality  = legal_pkg::MOD_NONE; comb_summary5 = legal_pkg::YORUM_CONFLICT; end
        endcase
      end
    end
  end

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      m_valid <= 1'b0; m_status <= legal_pkg::STATUS_NO_RULE; m_modality <= legal_pkg::MOD_NONE;
      m_clause_id <= 16'd0; m_surcharge_cents <= 64'd0;
      m_active_mask <= 5'd0; m_winner_mask <= 5'd0; m_summary5 <= 5'd0;
    end else if (s_ready) begin
      m_valid <= s_valid;
      if (s_valid) begin
        m_status <= comb_status; m_modality <= comb_modality; m_clause_id <= comb_clause_id;
        m_surcharge_cents <= comb_surcharge; m_active_mask <= comb_active;
        m_winner_mask <= comb_winners; m_summary5 <= comb_summary5;
      end
    end
  end

endmodule : dag_verdict_core

`default_nettype wire
