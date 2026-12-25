// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Phase 4 Module T8: Bounded 4-Node Beneficial Ownership & Concerted-Actor Graph Penetration.
// Computes 3-hop Boolean matrix transitive closure (saturating all simple paths & cycles in K_4)
// in 1 deterministic clock cycle with zero heap and zero unbounded traversal.

`default_nettype none

module ownership_penetration4_core (
  input  wire                        clk,
  input  wire                        rst_n,

  input  wire                        s_valid,
  output wire                        s_ready,
  input  wire  [15:0]                s_ctrl_adj16, // 4x4 control matrix: bit [i*4 + j] = entity i controls entity j
  input  wire  [15:0]                s_bps0,
  input  wire  [15:0]                s_bps1,
  input  wire  [15:0]                s_bps2,
  input  wire  [15:0]                s_bps3,
  input  wire  [7:0]                 s_root_entity,

  output logic                       m_valid,
  input  wire                        m_ready,
  output legal_pkg::verdict_status_e m_status,
  output legal_pkg::modality_e       m_modality,
  output logic [15:0]                m_aggregated_bps,
  output logic [3:0]                 m_concerted_mask,
  output logic                       m_cycle_detected
);

  // contracts/legal_clause_model.antt: mandatory disclosure from 500 bps.
  localparam logic [17:0] DISCLOSURE_THRESHOLD_BPS = 18'd500;

  assign s_ready = !m_valid || m_ready;

  wire [17:0] sum_all_bps = {2'd0, s_bps0} + {2'd0, s_bps1} + {2'd0, s_bps2} + {2'd0, s_bps3};
  wire oob = (s_root_entity >= 8'd4) || (s_bps0 > 16'd10000) || (s_bps1 > 16'd10000) ||
             (s_bps2 > 16'd10000) || (s_bps3 > 16'd10000) ||
             (sum_all_bps > 18'd10000);

  wire [3:0] row0 = s_ctrl_adj16[3:0];
  wire [3:0] row1 = s_ctrl_adj16[7:4];
  wire [3:0] row2 = s_ctrl_adj16[11:8];
  wire [3:0] row3 = s_ctrl_adj16[15:12];

  function automatic logic [3:0] expand_hop(
    input logic [3:0] mask,
    input logic [3:0] r0,
    input logic [3:0] r1,
    input logic [3:0] r2,
    input logic [3:0] r3
  );
    expand_hop = (mask[0] ? r0 : 4'b0000) |
                 (mask[1] ? r1 : 4'b0000) |
                 (mask[2] ? r2 : 4'b0000) |
                 (mask[3] ? r3 : 4'b0000);
  endfunction

  logic [3:0]                 seed, step1_edges, reach1, step2_edges, reach2, step3_edges, reach3;
  logic                       comb_cycle;
  logic [17:0]                comb_total_bps;
  legal_pkg::verdict_status_e comb_status;
  legal_pkg::modality_e       comb_mod;

  always_comb begin
    seed        = 4'b0001 << s_root_entity[1:0];
    step1_edges = expand_hop(seed,   row0, row1, row2, row3);
    reach1      = seed | step1_edges;
    step2_edges = expand_hop(reach1, row0, row1, row2, row3);
    reach2      = reach1 | step2_edges;
    step3_edges = expand_hop(reach2, row0, row1, row2, row3);
    reach3      = reach2 | step3_edges;

    // Non-trivial cycle return to root_entity along 1..4 directed edges
    comb_cycle  = ((expand_hop(step3_edges, row0, row1, row2, row3) | step1_edges | step2_edges | step3_edges) & seed) != 4'b0000;

    comb_total_bps = (reach3[0] ? {2'd0, s_bps0} : 18'd0) +
                     (reach3[1] ? {2'd0, s_bps1} : 18'd0) +
                     (reach3[2] ? {2'd0, s_bps2} : 18'd0) +
                     (reach3[3] ? {2'd0, s_bps3} : 18'd0);

    if (oob) begin
      comb_status    = legal_pkg::STATUS_INPUT_REJECTED;
      comb_mod       = legal_pkg::MOD_NONE;
      comb_total_bps = 18'd0;
    end else begin
      comb_status = legal_pkg::STATUS_UNIQUE;
      comb_mod    = (comb_total_bps >= DISCLOSURE_THRESHOLD_BPS) ? legal_pkg::MOD_OBLIGATED : legal_pkg::MOD_PERMITTED;
    end
  end

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      m_valid          <= 1'b0;
      m_status         <= legal_pkg::STATUS_NO_RULE;
      m_modality       <= legal_pkg::MOD_NONE;
      m_aggregated_bps <= 16'd0;
      m_concerted_mask <= 4'd0;
      m_cycle_detected <= 1'b0;
    end else if (s_ready) begin
      m_valid <= s_valid;
      if (s_valid) begin
        m_status         <= comb_status;
        m_modality       <= comb_mod;
        m_aggregated_bps <= comb_total_bps[15:0];
        m_concerted_mask <= oob ? 4'd0 : reach3;
        m_cycle_detected <= !oob && comb_cycle;
      end
    end
  end

`ifdef FORMAL
  logic f_past_valid = 1'b0;
  always @(posedge clk) begin
    f_past_valid <= 1'b1;
    if (!f_past_valid)
      assume (!rst_n);
    if (f_past_valid && rst_n && $past(rst_n && s_valid && s_ready)) begin
      assert (m_valid);
      if ($past(oob)) begin
        assert (m_status == legal_pkg::STATUS_INPUT_REJECTED && m_modality == legal_pkg::MOD_NONE);
        assert ({m_aggregated_bps, m_concerted_mask, m_cycle_detected} == 21'd0);
      end else begin
        assert (m_status == legal_pkg::STATUS_UNIQUE && m_aggregated_bps <= 16'd10000);
        assert ((m_modality == legal_pkg::MOD_OBLIGATED) == (m_aggregated_bps >= 16'd500));
      end
    end
  end
`endif

endmodule : ownership_penetration4_core

`default_nettype wire
