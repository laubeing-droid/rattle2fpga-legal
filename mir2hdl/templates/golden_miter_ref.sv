// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// rtl/golden_miter_ref.sv — Unoptimized Wide-Arithmetic Golden Reference
`default_nettype none

module golden_miter_ref (
  input  wire        [63:0]          s_assets,
  input  wire        [63:0]          s_fee0,
  input  wire        [63:0]          s_fee1,
  output wire                        ref_must_petition,
  output wire        [63:0]          ref_rem_assets,

  input  wire        [1:0]           s_ev_jurisdiction,
  input  wire        [1:0]           s_ev_exemption,
  input  wire                        s_has_discretion_flag,
  input  wire        [63:0]          s_amount_cents,
  input  wire        [63:0]          s_delay_days,

  output legal_pkg::verdict_status_e ref_status,
  output legal_pkg::modality_e       ref_modality,
  output logic       [15:0]          ref_clause_id,
  output logic       [63:0]          ref_surcharge_cents,
  output logic       [4:0]           ref_summary5,
  output logic       [4:0]           ref_active_mask,
  output logic       [4:0]           ref_winner_mask
);

  wire [64:0] exact_fee_sum65 = {1'b0, s_fee0} + {1'b0, s_fee1};
  assign ref_must_petition    = ({1'b0, s_assets} < exact_fee_sum65);
  assign ref_rem_assets       = ref_must_petition ? 64'd0 : (s_assets - exact_fee_sum65[63:0]);

  logic ev_clash, ev_miss;
  wire j_yes = s_ev_jurisdiction == legal_pkg::EV_TRUE_ONLY;
  wire x_yes = s_ev_exemption == legal_pkg::EV_TRUE_ONLY;
  wire high_amount = s_amount_cents >= 64'd10_000_000;
  wire overdue = s_delay_days > 64'd30;

  always_comb begin
    ev_clash            = (s_ev_jurisdiction == legal_pkg::EV_BOTH) ||
                          (s_ev_exemption == legal_pkg::EV_BOTH);
    ev_miss             = (s_ev_jurisdiction == legal_pkg::EV_NEITHER) ||
                          ((s_ev_jurisdiction == legal_pkg::EV_TRUE_ONLY) && (s_ev_exemption == legal_pkg::EV_NEITHER));
    ref_status          = legal_pkg::STATUS_NO_RULE;
    ref_modality        = legal_pkg::MOD_NONE;
    ref_clause_id       = 16'd0;
    ref_surcharge_cents = 64'd0;
    ref_summary5        = 5'd0;
    ref_winner_mask     = 5'd0;
    ref_active_mask     = 5'd0;
    if ((s_amount_cents <= 64'd10_000_000_000_000) && (s_delay_days <= 64'd3650) &&
        !(ev_clash || ev_miss || s_has_discretion_flag)) begin
      ref_active_mask = {j_yes && !high_amount, j_yes && high_amount && !overdue,
                         j_yes && high_amount && overdue, j_yes && x_yes,
                         s_ev_jurisdiction == legal_pkg::EV_FALSE_ONLY};
    end

    if ((s_amount_cents > 64'd10_000_000_000_000) || (s_delay_days > 64'd3650)) begin
      ref_status   = legal_pkg::STATUS_INPUT_REJECTED;
      ref_summary5 = legal_pkg::YORUM_CONFLICT;
    end else if (ev_clash || ev_miss || s_has_discretion_flag) begin
      ref_status   = ev_clash ? legal_pkg::STATUS_CONFLICT : legal_pkg::STATUS_PENDING_REVIEW;
      ref_summary5 = (s_has_discretion_flag ? legal_pkg::YORUM_DISCRETION : 5'd0)
                   | (ev_miss               ? legal_pkg::YORUM_MISSING    : 5'd0)
                   | (ev_clash              ? legal_pkg::YORUM_CONFLICT   : 5'd0);
    end else if (s_ev_jurisdiction == legal_pkg::EV_FALSE_ONLY) begin
      ref_status = legal_pkg::STATUS_UNIQUE; ref_modality = legal_pkg::MOD_OUT_OF_SCOPE; ref_clause_id = 16'd0; ref_summary5 = legal_pkg::YORUM_SATISFIED;
      ref_winner_mask = 5'b00001;
    end else if (s_ev_exemption == legal_pkg::EV_TRUE_ONLY) begin
      ref_status = legal_pkg::STATUS_UNIQUE; ref_modality = legal_pkg::MOD_EXEMPT;       ref_clause_id = 16'd102; ref_summary5 = legal_pkg::YORUM_SATISFIED;
      ref_winner_mask = 5'b00010;
    end else if (s_amount_cents >= 64'd10_000_000) begin
      if (s_delay_days > 64'd30) begin
        ref_status = legal_pkg::STATUS_UNIQUE; ref_modality = legal_pkg::MOD_PROHIBITED; ref_clause_id = 16'd205;
        ref_winner_mask = 5'b00100;
        ref_surcharge_cents = s_amount_cents / 64'd20;
        ref_summary5 = legal_pkg::YORUM_VIOLATED;
      end else begin
        ref_status = legal_pkg::STATUS_UNIQUE; ref_modality = legal_pkg::MOD_OBLIGATED;  ref_clause_id = 16'd201;
        ref_winner_mask = 5'b01000;
        ref_summary5 = legal_pkg::YORUM_SATISFIED | legal_pkg::YORUM_VIOLATED;
      end
    end else begin
      ref_status = legal_pkg::STATUS_UNIQUE; ref_modality = legal_pkg::MOD_PERMITTED;    ref_clause_id = 16'd100; ref_summary5 = legal_pkg::YORUM_SATISFIED;
      ref_winner_mask = 5'b10000;
    end
  end

endmodule : golden_miter_ref

`default_nettype wire
