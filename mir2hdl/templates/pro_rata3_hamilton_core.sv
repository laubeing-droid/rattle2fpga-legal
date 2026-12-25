// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Proof Anchor: `RattleLegalBridge.sum3_floor_exact_dust_bound`
// Dual-mode 3-creditor pro-rata allocator:
//   - `HAMILTON_AUTHORIZED == 1'b0` (Default): outputs exact `(payout0..2, rounding_dust, surplus)`
//   - `HAMILTON_AUTHORIZED == 1'b1` (Dedicated authorized instance): 3-wire stable parallel comparator network distributes
//     `rounding_dust` (< 3) by largest remainder (tie-break: index 0 > 1 > 2), setting `dust = 0`.
//   - Full-width `InputGuard` bounds inputs to `<= 10^12` (< 2^40) so `paid * claim_i` fits in 80 bits (< 96-bit).

`default_nettype none

module pro_rata3_hamilton_core #(
  // Build-time policy. Only a trusted dispatcher can route cases to an authorized instance.
  parameter bit HAMILTON_AUTHORIZED = 1'b0
) (
  input  wire         clk,
  input  wire         rst_n,

  input  wire         s_valid,
  output wire         s_ready,
  input  wire  [63:0] s_pool,
  input  wire  [63:0] s_claim0,
  input  wire  [63:0] s_claim1,
  input  wire  [63:0] s_claim2,

  output logic        m_valid,
  input  wire         m_ready,
  output logic        m_input_rejected,
  output logic [63:0] m_payout0,
  output logic [63:0] m_payout1,
  output logic [63:0] m_payout2,
  output logic [63:0] m_rounding_dust,
  output logic [63:0] m_surplus
);

  assign s_ready = !m_valid || m_ready;

  localparam logic [63:0] MAX_CLAIM_BOUND = 64'd1_000_000_000_000; // 10^12 (< 2^40)

  wire oob = (s_pool > MAX_CLAIM_BOUND) || (s_claim0 > MAX_CLAIM_BOUND) ||
             (s_claim1 > MAX_CLAIM_BOUND) || (s_claim2 > MAX_CLAIM_BOUND);

  logic        comb_rej;
  logic [63:0] comb_p0, comb_p1, comb_p2, comb_dust, comb_surplus;
  logic [63:0] w_total, paid;
  logic [95:0] num0, num1, num2, w96;
  /* verilator lint_off UNUSEDSIGNAL */
  logic [95:0] q0_full, q1_full, q2_full;
  logic [95:0] r0_full, r1_full, r2_full;
  /* verilator lint_on UNUSEDSIGNAL */
  logic [63:0] q0, q1, q2, r0, r1, r2, dust;
  logic        beat01, beat02, beat12;
  logic [1:0]  rank0, rank1, rank2;

  always_comb begin
    comb_rej     = oob;
    comb_p0      = 64'd0;
    comb_p1      = 64'd0;
    comb_p2      = 64'd0;
    comb_dust    = 64'd0;
    comb_surplus = 64'd0;

    w_total      = 64'd0;
    paid         = 64'd0;
    w96          = 96'd1;
    num0         = 96'd0;
    num1         = 96'd0;
    num2         = 96'd0;
    q0_full      = 96'd0;
    q1_full      = 96'd0;
    q2_full      = 96'd0;
    r0_full      = 96'd0;
    r1_full      = 96'd0;
    r2_full      = 96'd0;
    q0           = 64'd0;
    q1           = 64'd0;
    q2           = 64'd0;
    r0           = 64'd0;
    r1           = 64'd0;
    r2           = 64'd0;
    dust         = 64'd0;
    beat01       = 1'b0;
    beat02       = 1'b0;
    beat12       = 1'b0;
    rank0        = 2'd0;
    rank1        = 2'd0;
    rank2        = 2'd0;

    if (!oob) begin
      w_total = s_claim0 + s_claim1 + s_claim2; // <= 3 * 10^12 (< 2^42, zero overflow)

      if (w_total == 64'd0) begin
        comb_surplus = s_pool;
      end else begin
        paid         = (s_pool < w_total) ? s_pool : w_total;
        comb_surplus = s_pool - paid;

        w96     = {32'd0, w_total};
        num0    = {32'd0, paid} * {32'd0, s_claim0};
        num1    = {32'd0, paid} * {32'd0, s_claim1};
        num2    = {32'd0, paid} * {32'd0, s_claim2};

        q0_full = num0 / w96;
        q1_full = num1 / w96;
        q2_full = num2 / w96;

        r0_full = num0 % w96;
        r1_full = num1 % w96;
        r2_full = num2 % w96;

        q0      = q0_full[63:0];
        q1      = q1_full[63:0];
        q2      = q2_full[63:0];

        r0      = r0_full[63:0];
        r1      = r1_full[63:0];
        r2      = r2_full[63:0];

        dust    = paid - (q0 + q1 + q2); // Strictly 0, 1, or 2

        if (!HAMILTON_AUTHORIZED || (dust == 64'd0)) begin
          comb_p0   = q0;
          comb_p1   = q1;
          comb_p2   = q2;
          comb_dust = dust;
        end else begin
          // 3-wire stable parallel rank comparator network (index 0 > 1 > 2 on ties)
          beat01 = (r0 >= r1);
          beat02 = (r0 >= r2);
          beat12 = (r1 >= r2);

          rank0  = (beat01 ? 2'd0 : 2'd1) + (beat02 ? 2'd0 : 2'd1);
          rank1  = (beat01 ? 2'd1 : 2'd0) + (beat12 ? 2'd0 : 2'd1);
          rank2  = (beat02 ? 2'd1 : 2'd0) + (beat12 ? 2'd1 : 2'd0);

          comb_p0   = q0 + (({62'd0, rank0} < dust) ? 64'd1 : 64'd0);
          comb_p1   = q1 + (({62'd0, rank1} < dust) ? 64'd1 : 64'd0);
          comb_p2   = q2 + (({62'd0, rank2} < dust) ? 64'd1 : 64'd0);
          comb_dust = 64'd0;
        end
      end
    end
  end

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      m_valid          <= 1'b0;
      m_input_rejected <= 1'b0;
      m_payout0        <= 64'd0;
      m_payout1        <= 64'd0;
      m_payout2        <= 64'd0;
      m_rounding_dust  <= 64'd0;
      m_surplus        <= 64'd0;
    end else if (s_ready) begin
      m_valid <= s_valid;
      if (s_valid) begin
        m_input_rejected <= comb_rej;
        m_payout0        <= comb_p0;
        m_payout1        <= comb_p1;
        m_payout2        <= comb_p2;
        m_rounding_dust  <= comb_dust;
        m_surplus        <= comb_surplus;
      end
    end
  end

`ifdef FORMAL
  always_comb begin
    if (!comb_rej) begin
      assert ((comb_p0 + comb_p1 + comb_p2 + comb_dust + comb_surplus) == s_pool);
      assert (comb_dust < 64'd3);
      if (HAMILTON_AUTHORIZED && ((s_claim0 + s_claim1 + s_claim2) > 64'd0)) begin
        assert (comb_dust == 64'd0);
      end
    end
  end
`endif

endmodule : pro_rata3_hamilton_core

`default_nettype wire
