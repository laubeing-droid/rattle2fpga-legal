// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// rtl/petition2_core.sv — Overflow-Free 64-bit Bankruptcy Fee Insufficiency Engine
`default_nettype none

module petition2_core (
  input  wire         clk,
  input  wire         rst_n,
  input  wire         s_valid,
  output wire         s_ready,
  input  wire  [63:0] s_assets,
  input  wire  [63:0] s_fee0,
  input  wire  [63:0] s_fee1,
  output logic        m_valid,
  input  wire         m_ready,
  output logic        m_must_petition,
  output logic [63:0] m_rem_assets
);

  assign s_ready = !m_valid || m_ready;

  logic        comb_lt_first;
  logic [63:0] comb_rem_after_fee0;
  logic        comb_must_petition;
  logic [63:0] comb_rem_final;

  always_comb begin
    comb_lt_first       = (s_assets < s_fee0);
    comb_rem_after_fee0 = comb_lt_first ? 64'd0 : (s_assets - s_fee0);
    comb_must_petition  = comb_lt_first ? 1'b1 : (comb_rem_after_fee0 < s_fee1);
    comb_rem_final      = comb_must_petition ? 64'd0 : (comb_rem_after_fee0 - s_fee1);
  end

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      m_valid         <= 1'b0;
      m_must_petition <= 1'b0;
      m_rem_assets    <= 64'd0;
    end else if (s_ready) begin
      m_valid <= s_valid;
      if (s_valid) begin
        m_must_petition <= comb_must_petition;
        m_rem_assets    <= comb_rem_final;
      end
    end
  end

endmodule : petition2_core

`default_nettype wire
