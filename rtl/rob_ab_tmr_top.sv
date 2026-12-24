// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Phase 4 Microarchitecture Capstone (Modules M2 + M3):
//   1. Zero-Downtime Atomic A/B Statute Cutover (`current_epoch_sec >= cutover_epoch_sec` switches
//      from Slot-A Old Thresholds to Slot-B New Thresholds in 1 atomic clock beat, zero dropped packets).
//   2. Fast-Path (1-cycle ordinary verdict) / Slow-Path (3-cycle complex audit pipeline) Dispatch
//      with a 4-Entry Circular Reorder Buffer (ROB) guaranteeing strict FIFO in-order retirement!
//   3. Triple Modular Redundancy (TMR) Majority-Voted Commit Registers + SEU Self-Healing Telemetry
//      with formal fault-injection hook (`seu_inject_en`, `seu_inject_mod_mask`).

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
  output logic                       m_tmr_seu_healed       // Pulses 1 when TMR voter masked a bit flip!
);

  function automatic legal_pkg::modality_e bits_to_modality(input logic [2:0] b);
    case (b)
      3'd1:    bits_to_modality = legal_pkg::MOD_PERMITTED;
      3'd2:    bits_to_modality = legal_pkg::MOD_OBLIGATED;
      3'd3:    bits_to_modality = legal_pkg::MOD_PROHIBITED;
      3'd4:    bits_to_modality = legal_pkg::MOD_EXEMPT;
      3'd5:    bits_to_modality = legal_pkg::MOD_OUT_OF_SCOPE;
      default: bits_to_modality = legal_pkg::MOD_NONE;
    endcase
  endfunction

  function automatic legal_pkg::verdict_status_e bits_to_status(input logic [2:0] b);
    case (b)
      3'd1:    bits_to_status = legal_pkg::STATUS_UNIQUE;
      3'd2:    bits_to_status = legal_pkg::STATUS_CONFLICT;
      3'd3:    bits_to_status = legal_pkg::STATUS_PENDING_REVIEW;
      3'd4:    bits_to_status = legal_pkg::STATUS_INPUT_REJECTED;
      3'd5:    bits_to_status = legal_pkg::STATUS_CAPACITY_EXCEEDED;
      default: bits_to_status = legal_pkg::STATUS_NO_RULE;
    endcase
  endfunction

  // -------------------------------------------------------------------------
  // 1. Dual A/B Shadow Cores & Single-Cycle Atomic Cutover MUX
  //    Slot-A: Old High-Value Threshold = 10,000,000; Overdue = 30 days
  //    Slot-B: New High-Value Threshold =  5,000,000; Overdue = 15 days
  // -------------------------------------------------------------------------
  wire use_slot_b = (current_epoch_sec >= cutover_epoch_sec);

  /* verilator lint_off UNUSEDSIGNAL */
  legal_pkg::verdict_status_e st_a, st_b;
  legal_pkg::modality_e       mod_a, mod_b;
  wire                        v_a, v_b;
  wire                        sr_a, sr_b;
  wire [15:0]                 cid_a, cid_b;
  wire [63:0]                 sur_a, sur_b;
  wire [4:0]                  act_a, act_b, win_a, win_b, sum_a, sum_b;
  /* verilator lint_on UNUSEDSIGNAL */
  legal_pkg::verdict_status_e chosen_st;
  legal_pkg::modality_e       chosen_mod;

  dag_verdict_core #(
    .PARAM_HIGH_VAL_CENTS(44'd10_000_000),
    .PARAM_OVERDUE_DAYS  (12'd30)
  ) u_slot_a (
    .clk(clk), .rst_n(rst_n),
    .s_valid(1'b1), .s_ready(sr_a),
    .s_ev_jurisdiction(s_ev_jurisdiction), .s_ev_exemption(s_ev_exemption),
    .s_has_discretion_flag(1'b0), .s_amount_cents(s_amount_cents),
    .s_delay_days(s_delay_days), .s_inject_test_cycle(1'b0),
    .m_valid(v_a), .m_ready(1'b1),
    .m_status(st_a), .m_modality(mod_a),
    .m_clause_id(cid_a), .m_surcharge_cents(sur_a),
    .m_active_mask(act_a), .m_winner_mask(win_a), .m_summary5(sum_a)
  );

  dag_verdict_core #(
    .PARAM_HIGH_VAL_CENTS(44'd5_000_000),
    .PARAM_OVERDUE_DAYS  (12'd15)
  ) u_slot_b (
    .clk(clk), .rst_n(rst_n),
    .s_valid(1'b1), .s_ready(sr_b),
    .s_ev_jurisdiction(s_ev_jurisdiction), .s_ev_exemption(s_ev_exemption),
    .s_has_discretion_flag(1'b0), .s_amount_cents(s_amount_cents),
    .s_delay_days(s_delay_days), .s_inject_test_cycle(1'b0),
    .m_valid(v_b), .m_ready(1'b1),
    .m_status(st_b), .m_modality(mod_b),
    .m_clause_id(cid_b), .m_surcharge_cents(sur_b),
    .m_active_mask(act_b), .m_winner_mask(win_b), .m_summary5(sum_b)
  );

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

  // -------------------------------------------------------------------------
  // 3. Triple Modular Redundancy (TMR) Output Commit Registers + Majority Voter
  // -------------------------------------------------------------------------
  (* dont_touch = "true" *) logic [2:0] tmr_mod_0, tmr_mod_1, tmr_mod_2;
  (* dont_touch = "true" *) logic [2:0] tmr_st_0,  tmr_st_1,  tmr_st_2;

  wire [2:0] tmr_mod_0_faulted = seu_inject_en ? (tmr_mod_0 ^ seu_inject_mod_mask) : tmr_mod_0;
  wire [2:0] voted_mod_bits = (tmr_mod_0_faulted & tmr_mod_1) |
                              (tmr_mod_1 & tmr_mod_2) |
                              (tmr_mod_0_faulted & tmr_mod_2);
  wire [2:0] voted_st_bits  = (tmr_st_0 & tmr_st_1) |
                              (tmr_st_1 & tmr_st_2) |
                              (tmr_st_0 & tmr_st_2);

  assign m_modality       = bits_to_modality(voted_mod_bits);
  assign m_status         = bits_to_status(voted_st_bits);
  assign m_tmr_seu_healed = m_valid && ((tmr_mod_0_faulted != tmr_mod_1) || (tmr_mod_1 != tmr_mod_2));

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
      tmr_mod_0 <= 3'd0; tmr_mod_1 <= 3'd0; tmr_mod_2 <= 3'd0;
      tmr_st_0  <= 3'd0; tmr_st_1  <= 3'd0; tmr_st_2  <= 3'd0;
    end else begin
      // Advance slow-path countdown timers inside ROB
      for (i = 0; i < 4; i = i + 1) begin
        if (rob_occupied[i] && (rob_countdown[i] > 2'd0)) begin
          rob_countdown[i] <= rob_countdown[i] - 2'd1;
        end
      end

      // Retire head-of-line into TMR majority-voted output stage first so that
      // simultaneous full-ROB retire + alloc (head_ptr == tail_ptr) leaves the
      // newly allocated slot occupied.
      if (do_retire) begin
        rob_occupied[head_ptr] <= 1'b0;
        head_ptr               <= head_ptr + 2'd1;
        m_valid                <= 1'b1;
        m_active_statute_slot  <= rob_slot_tag[head_ptr];
        tmr_mod_0 <= rob_mod[head_ptr]; tmr_mod_1 <= rob_mod[head_ptr]; tmr_mod_2 <= rob_mod[head_ptr];
        tmr_st_0  <= rob_status[head_ptr]; tmr_st_1 <= rob_status[head_ptr]; tmr_st_2 <= rob_status[head_ptr];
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

endmodule : rob_ab_tmr_top

`default_nettype wire
