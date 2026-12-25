// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Three independent A/B policy lanes carry a verdict through dispatch, ROB and
// commit. The boundary voter requires two matching complete lane results.
// Common ingress, clock, reset, and the voter are outside the single-lane fault model.
`default_nettype none

module rob_ab_tmr_top (
  input  wire                        clk,
  input  wire                        rst_n,

  // Epoch Clock & Atomic Statute Cutover Configuration
  input  wire        [63:0]          current_epoch_sec,
  input  wire        [63:0]          cutover_epoch_sec,

  // Formal / Test Single-Event Upset (SEU) Fault Injection Port (0=none, 1=flip replica 0)
  input  wire                        seu_inject_en,
  input  wire        [2:0]           seu_inject_mod_mask,

  // Streaming Transaction Input
  input  wire                        s_valid,
  output wire                        s_ready,
  input  wire                        s_is_complex_audit, // 0 = 1-cycle Fast-Path, 1 = 3-cycle Slow-Path
  input  wire        [1:0]           s_ev_jurisdiction,
  input  wire        [1:0]           s_ev_exemption,
  input  wire        [63:0]          s_amount_cents,
  input  wire        [63:0]          s_delay_days,

  // Strictly In-Order Retired Master Output (TMR Protected)
  output logic                       m_valid,
  input  wire                        m_ready,
  output legal_pkg::verdict_status_e m_status,
  output legal_pkg::modality_e       m_modality,
  output logic       [15:0]          m_active_statute_slot, // 16'h000A = Slot-A, 16'h000B = Slot-B
  output logic                       m_tmr_seu_healed       // An agreed pair masked a lane disagreement.
);

  wire [2:0] lane_ready, lane_valid;
  legal_pkg::verdict_status_e lane_status [0:2];
  legal_pkg::modality_e lane_modality [0:2];
  wire [15:0] lane_slot [0:2];

  for (genvar lane = 0; lane < 3; lane = lane + 1) begin : replica
    // Preserve physical synthesis boundaries while allowing the formal engine to inline them.
`ifndef FORMAL
    (* keep = "true", keep_hierarchy = "yes", dont_touch = "true" *)
`endif
    rob_ab_lane u_lane (
      .clk(clk), .rst_n(rst_n),
      .current_epoch_sec(current_epoch_sec), .cutover_epoch_sec(cutover_epoch_sec),
      .s_valid(s_valid), .s_ready(lane_ready[lane]), .s_is_complex_audit(s_is_complex_audit),
      .s_ev_jurisdiction(s_ev_jurisdiction), .s_ev_exemption(s_ev_exemption),
      .s_amount_cents(s_amount_cents), .s_delay_days(s_delay_days),
      .m_valid(lane_valid[lane]), .m_ready(m_ready),
      .m_status(lane_status[lane]), .m_modality(lane_modality[lane]),
      .m_active_statute_slot(lane_slot[lane])
    );
  end

  wire [2:0] injected_mod = 3'(lane_modality[0]) ^
                             (seu_inject_en ? seu_inject_mod_mask : 3'd0);
  wire [23:0] lane0_raw = {lane_ready[0], lane_valid[0], lane_status[0], injected_mod, lane_slot[0]};
`ifdef FORMAL
  // Arbitrary interface error represents any fault confined to lane 0.
  (* anyseq *) logic [23:0] arbitrary_lane0;
  wire [23:0] lane0 = seu_inject_en ? arbitrary_lane0 : lane0_raw;
`else
  wire [23:0] lane0 = lane0_raw;
`endif
  wire [23:0] lane1 = {lane_ready[1], lane_valid[1], lane_status[1], lane_modality[1], lane_slot[1]};
  wire [23:0] lane2 = {lane_ready[2], lane_valid[2], lane_status[2], lane_modality[2], lane_slot[2]};
  wire matches01 = lane0 == lane1;
  wire matches02 = lane0 == lane2;
  wire matches12 = lane1 == lane2;

  // Select a healthy typed lane whenever lane 0 participates in the vote.
  wire choose1 = matches12 || matches01;
  wire choose2 = !choose1 && matches02;
  assign s_ready = (choose1 && lane_ready[1]) || (choose2 && lane_ready[2]);
  assign m_valid = (choose1 && lane_valid[1]) || (choose2 && lane_valid[2]);
  assign m_status = choose1 ? lane_status[1] : choose2 ? lane_status[2] : legal_pkg::STATUS_CONFLICT;
  assign m_modality = choose1 ? lane_modality[1] : choose2 ? lane_modality[2] : legal_pkg::MOD_NONE;
  assign m_active_statute_slot = choose1 ? lane_slot[1] : choose2 ? lane_slot[2] : 16'd0;
  assign m_tmr_seu_healed = (choose1 || choose2) && !(matches01 && matches02 && matches12);
endmodule : rob_ab_tmr_top

/* verilator lint_off DECLFILENAME */
module rob_ab_lane (
  input  wire                        clk,
  input  wire                        rst_n,

  // Epoch Clock & Atomic Statute Cutover Configuration
  input  wire        [63:0]          current_epoch_sec,
  input  wire        [63:0]          cutover_epoch_sec,

  // Streaming Transaction Input
  input  wire                        s_valid,
  output wire                        s_ready,
  input  wire                        s_is_complex_audit, // 0 = 1-cycle Fast-Path, 1 = 3-cycle Slow-Path
  input  wire        [1:0]           s_ev_jurisdiction,
  input  wire        [1:0]           s_ev_exemption,
  input  wire        [63:0]          s_amount_cents,
  input  wire        [63:0]          s_delay_days,

  // Strictly In-Order Retired Master Output (TMR Protected)
  output logic                       m_valid,
  input  wire                        m_ready,
  output legal_pkg::verdict_status_e m_status,
  output legal_pkg::modality_e       m_modality,
  output logic       [15:0]          m_active_statute_slot // 16'h000A = Slot-A, 16'h000B = Slot-B
);
/* verilator lint_on DECLFILENAME */
  wire use_slot_b = (current_epoch_sec >= cutover_epoch_sec);

  legal_pkg::verdict_status_e chosen_st;
  legal_pkg::modality_e chosen_mod;

  // Combinational single-beat evaluation for immediate ROB tag dispatch
  wire oob = (s_amount_cents > 64'd10_000_000_000_000) || (s_delay_days > 64'd3650);
  wire [43:0] thresh_amt  = use_slot_b ? 44'd5_000_000 : 44'd10_000_000;
  wire [11:0] thresh_days = use_slot_b ? 12'd15        : 12'd30;

  always_comb begin
    if (oob) begin
      chosen_st  = legal_pkg::STATUS_INPUT_REJECTED;
      chosen_mod = legal_pkg::MOD_NONE;
    end else if ((s_ev_jurisdiction == legal_pkg::EV_BOTH) || (s_ev_exemption == legal_pkg::EV_BOTH)) begin
      chosen_st  = legal_pkg::STATUS_CONFLICT;
      chosen_mod = legal_pkg::MOD_NONE;
    end else if ((s_ev_jurisdiction == legal_pkg::EV_NEITHER) ||
                 ((s_ev_jurisdiction == legal_pkg::EV_TRUE_ONLY) && (s_ev_exemption == legal_pkg::EV_NEITHER))) begin
      chosen_st  = legal_pkg::STATUS_PENDING_REVIEW;
      chosen_mod = legal_pkg::MOD_NONE;
    end else if (s_ev_jurisdiction == legal_pkg::EV_FALSE_ONLY) begin
      chosen_st  = legal_pkg::STATUS_UNIQUE;
      chosen_mod = legal_pkg::MOD_OUT_OF_SCOPE;
    end else if (s_ev_exemption == legal_pkg::EV_TRUE_ONLY) begin
      chosen_st  = legal_pkg::STATUS_UNIQUE;
      chosen_mod = legal_pkg::MOD_EXEMPT;
    end else if (s_amount_cents[43:0] >= thresh_amt) begin
      chosen_st  = legal_pkg::STATUS_UNIQUE;
      chosen_mod = (s_delay_days[11:0] > thresh_days) ? legal_pkg::MOD_PROHIBITED : legal_pkg::MOD_OBLIGATED;
    end else begin
      chosen_st  = legal_pkg::STATUS_UNIQUE;
      chosen_mod = legal_pkg::MOD_PERMITTED;
    end
  end

  // -------------------------------------------------------------------------
  // 2. 4-Entry Circular Reorder Buffer (ROB) with Fast (0-wait) & Slow (2-wait) Paths
  //    Even if a Fast-Path transaction arrives 1 beat AFTER a Slow-Path transaction
  //    and finishes early, ROB retires head-of-line strictly in arrival order!
  // -------------------------------------------------------------------------
  logic                       rob_occupied [0:3];
  logic [1:0]                 rob_countdown[0:3]; // 0 = ready to retire!
  legal_pkg::verdict_status_e rob_status   [0:3];
  legal_pkg::modality_e       rob_mod      [0:3];
  logic [15:0]                rob_slot_tag [0:3];

  logic [1:0] head_ptr, tail_ptr;
  logic [2:0] rob_count;

  wire out_can_accept = !m_valid || m_ready;
  wire head_ready     = (rob_count > 3'd0) && rob_occupied[head_ptr] && (rob_countdown[head_ptr] == 2'd0);
  wire do_retire      = head_ready && out_can_accept;

  assign s_ready      = (rob_count < 3'd4) || do_retire;
  wire do_alloc       = s_valid && s_ready;

  integer i;
  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      for (i = 0; i < 4; i = i + 1) begin
        rob_occupied[i]  <= 1'b0;
        rob_countdown[i] <= 2'd0;
        rob_status[i]    <= legal_pkg::STATUS_NO_RULE;
        rob_mod[i]       <= legal_pkg::MOD_NONE;
        rob_slot_tag[i]  <= 16'd0;
      end
      head_ptr              <= 2'd0;
      tail_ptr              <= 2'd0;
      rob_count             <= 3'd0;
      m_valid               <= 1'b0;
      m_active_statute_slot <= 16'd0;
      m_status               <= legal_pkg::STATUS_NO_RULE;
      m_modality             <= legal_pkg::MOD_NONE;
    end else begin
      // Advance slow-path countdown timers inside ROB
      for (i = 0; i < 4; i = i + 1) begin
        if (rob_occupied[i] && (rob_countdown[i] > 2'd0)) begin
          rob_countdown[i] <= rob_countdown[i] - 2'd1;
        end
      end

      // Retire head-of-line into the lane output stage first so that
      // simultaneous full-ROB retire + alloc (head_ptr == tail_ptr) leaves the
      // newly allocated slot occupied.
      if (do_retire) begin
        rob_occupied[head_ptr] <= 1'b0;
        head_ptr               <= head_ptr + 2'd1;
        m_valid                <= 1'b1;
        m_active_statute_slot  <= rob_slot_tag[head_ptr];
        m_modality             <= rob_mod[head_ptr];
        m_status               <= rob_status[head_ptr];
      end else if (out_can_accept) begin
        m_valid <= 1'b0;
      end

      // Allocate incoming transaction at tail_ptr
      if (do_alloc) begin
        rob_occupied[tail_ptr]  <= 1'b1;
        rob_countdown[tail_ptr] <= s_is_complex_audit ? 2'd2 : 2'd0; // Slow=3 beats total, Fast=1 beat
        rob_status[tail_ptr]    <= chosen_st;
        rob_mod[tail_ptr]       <= chosen_mod;
        rob_slot_tag[tail_ptr]  <= use_slot_b ? 16'h000B : 16'h000A;
        tail_ptr                <= tail_ptr + 2'd1;
      end

      case ({do_alloc, do_retire})
        2'b10: rob_count <= rob_count + 3'd1;
        2'b01: rob_count <= rob_count - 3'd1;
        default: rob_count <= rob_count;
      endcase
    end
  end

endmodule : rob_ab_lane

`default_nettype wire
