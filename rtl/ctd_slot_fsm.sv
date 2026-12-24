// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Phase 3 Complete Stateful CTD Engine:
//   - 128-bit BRAM slot per obligation instance
//   - 1-stage RAW bypass forwarding for back-to-back same-entity events
//   - `event_seq` idempotence deduplication
//   - Monotonic `breached_ever` preservation (`CTD_CURED` never erases primary breach history)
//   - Explicit Capacity Exhaustion Guard (`MAX_ACTIVE_OBLIGATIONS`): refuses overwriting live slots!

`default_nettype none

module ctd_slot_fsm #(
  parameter int NUM_SLOTS              = 64,
  parameter int ADDR_BITS              = 6,
  parameter int MAX_ACTIVE_OBLIGATIONS = 60
) (
  input  wire                        clk,
  input  wire                        rst_n,

  input  wire                        s_valid,
  output wire                        s_ready,
  input  wire  [ADDR_BITS-1:0]       s_slot_id,
  input  wire  [31:0]                s_obligation_uid, // Bound instance UID prevents hash-collision overwrite!
  input  wire  [1:0]                 s_event_kind,     // 0=breach, 1=cure_performed, 2=audit_tick, 3=close
  input  wire  [31:0]                s_event_day,
  input  wire  [15:0]                s_cure_window_days,
  input  wire  [31:0]                s_event_seq,

  output logic                       m_valid,
  input  wire                        m_ready,
  output legal_pkg::verdict_status_e m_status,
  output legal_pkg::ctd_phase_e      m_phase,
  output logic                       m_breached_ever,
  output logic                       m_duplicate_ignored
);

  assign s_ready = !m_valid || m_ready;

  localparam logic [15:0] MAX_ACTIVE_U16 = MAX_ACTIVE_OBLIGATIONS[15:0];

  function automatic legal_pkg::ctd_phase_e bits_to_ctd_phase(input logic [2:0] b);
    case (b)
      3'd0:    bits_to_ctd_phase = legal_pkg::CTD_PRIMARY_PENDING;
      3'd1:    bits_to_ctd_phase = legal_pkg::CTD_BREACHED;
      3'd2:    bits_to_ctd_phase = legal_pkg::CTD_CURE_PENDING;
      3'd3:    bits_to_ctd_phase = legal_pkg::CTD_CURED;
      3'd4:    bits_to_ctd_phase = legal_pkg::CTD_ESCALATABLE;
      3'd5:    bits_to_ctd_phase = legal_pkg::CTD_REVIEW;
      3'd6:    bits_to_ctd_phase = legal_pkg::CTD_CLOSED;
      default: bits_to_ctd_phase = legal_pkg::CTD_PRIMARY_PENDING;
    endcase
  endfunction

  // 128-bit slot layout:
  // [127] active_valid | [126:124] phase | [123] breached_ever | [122:91] cure_start_day
  // [90:75] cure_window_days | [74:43] last_seq | [42:11] obligation_uid | [10:0] reserved
  logic [127:0] slot_bram [0:NUM_SLOTS-1];
  logic [15:0]  active_count;

  logic                 fwd_valid;
  logic [ADDR_BITS-1:0] fwd_slot_id;
  logic [127:0]         fwd_data;

  integer idx;
  /* verilator lint_off UNUSEDSIGNAL */
  logic [127:0]               cur_slot;
  /* verilator lint_on UNUSEDSIGNAL */
  logic [127:0]               nxt_slot_packed;
  logic                       cur_valid, cur_breached_ever, nxt_valid, nxt_breached_ever;
  legal_pkg::ctd_phase_e      cur_phase, nxt_phase;
  logic [31:0]                cur_start_day, cur_last_seq, cur_uid, nxt_start_day, nxt_last_seq, nxt_uid;
  logic [15:0]                cur_window, nxt_window;
  logic                       is_dup, capacity_fault, alloc_inc, close_dec;
  legal_pkg::verdict_status_e comb_status;

  always_comb begin
    cur_slot = (fwd_valid && (fwd_slot_id == s_slot_id)) ? fwd_data : slot_bram[s_slot_id];

    cur_valid         = cur_slot[127];
    cur_phase         = bits_to_ctd_phase(cur_slot[126:124]);
    cur_breached_ever = cur_slot[123];
    cur_start_day     = cur_slot[122:91];
    cur_window        = cur_slot[90:75];
    cur_last_seq      = cur_slot[74:43];
    cur_uid           = cur_slot[42:11];

    // Capacity / collision exhaustion: slot occupied by ANOTHER active obligation OR active_count at cap
    capacity_fault = (cur_valid && (cur_phase != legal_pkg::CTD_CLOSED) && (cur_uid != s_obligation_uid)) ||
                     (!cur_valid && (active_count >= MAX_ACTIVE_U16));

    is_dup            = !capacity_fault && cur_valid && (cur_uid == s_obligation_uid) && (s_event_seq == cur_last_seq);
    nxt_valid         = cur_valid;
    nxt_phase         = cur_valid ? cur_phase : legal_pkg::CTD_PRIMARY_PENDING;
    nxt_breached_ever = (cur_valid && (cur_uid == s_obligation_uid)) ? cur_breached_ever : 1'b0;
    nxt_start_day     = cur_valid ? cur_start_day : 32'd0;
    nxt_window        = cur_valid ? cur_window : 16'd0;
    nxt_last_seq      = cur_last_seq;
    nxt_uid           = cur_valid ? cur_uid : s_obligation_uid;
    alloc_inc         = 1'b0;
    close_dec         = 1'b0;
    comb_status       = legal_pkg::STATUS_UNIQUE;

    if (capacity_fault) begin
      comb_status = legal_pkg::STATUS_CAPACITY_EXCEEDED;
    end else if (!is_dup) begin
      nxt_last_seq = s_event_seq;
      if (!cur_valid || (cur_phase == legal_pkg::CTD_CLOSED && cur_uid != s_obligation_uid)) begin
        alloc_inc = !cur_valid;
        nxt_valid = 1'b1;
        nxt_uid   = s_obligation_uid;
      end

      if (cur_valid && (cur_uid == s_obligation_uid) && (s_event_day < cur_start_day)) begin
        nxt_phase   = legal_pkg::CTD_REVIEW;
        comb_status = legal_pkg::STATUS_PENDING_REVIEW;
      end else if (s_event_kind == 2'd0) begin
        if (!cur_valid || (cur_phase == legal_pkg::CTD_PRIMARY_PENDING) || (cur_phase == legal_pkg::CTD_CLOSED)) begin
          nxt_phase         = legal_pkg::CTD_CURE_PENDING;
          nxt_breached_ever = 1'b1;
          nxt_start_day     = s_event_day;
          nxt_window        = s_cure_window_days;
        end else if (cur_phase == legal_pkg::CTD_CURE_PENDING) begin
          nxt_phase         = legal_pkg::CTD_ESCALATABLE;
          nxt_breached_ever = 1'b1;
        end
      end else if (s_event_kind == 2'd1) begin
        if (cur_valid && (cur_phase == legal_pkg::CTD_CURE_PENDING)) begin
          if ((s_event_day - cur_start_day) <= {16'd0, cur_window}) begin
            nxt_phase         = legal_pkg::CTD_CURED;
            nxt_breached_ever = 1'b1; // Primary breach history preserved!
          end else begin
            nxt_phase         = legal_pkg::CTD_ESCALATABLE;
            nxt_breached_ever = 1'b1;
          end
        end
      end else if (s_event_kind == 2'd2) begin
        if (cur_valid && (cur_phase == legal_pkg::CTD_CURE_PENDING) &&
            ((s_event_day - cur_start_day) > {16'd0, cur_window})) begin
          nxt_phase         = legal_pkg::CTD_ESCALATABLE;
          nxt_breached_ever = 1'b1;
        end
      end else if (s_event_kind == 2'd3) begin
        if (cur_valid && (cur_phase != legal_pkg::CTD_CLOSED)) begin
          nxt_valid = 1'b0;
          nxt_phase = legal_pkg::CTD_CLOSED;
          close_dec = 1'b1;
        end
      end
    end

    nxt_slot_packed = {
      nxt_valid,
      nxt_phase,
      nxt_breached_ever,
      nxt_start_day,
      nxt_window,
      nxt_last_seq,
      nxt_uid,
      11'd0
    };
  end

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      for (idx = 0; idx < NUM_SLOTS; idx = idx + 1) slot_bram[idx] <= 128'd0;
      active_count        <= 16'd0;
      fwd_valid           <= 1'b0;
      fwd_slot_id         <= '0;
      fwd_data            <= 128'd0;
      m_valid             <= 1'b0;
      m_status            <= legal_pkg::STATUS_NO_RULE;
      m_phase             <= legal_pkg::CTD_PRIMARY_PENDING;
      m_breached_ever     <= 1'b0;
      m_duplicate_ignored <= 1'b0;
    end else if (s_ready) begin
      m_valid <= s_valid;
      if (s_valid) begin
        m_status            <= comb_status;
        m_phase             <= nxt_phase;
        m_breached_ever     <= nxt_breached_ever;
        m_duplicate_ignored <= is_dup;
        if (!capacity_fault) begin
          slot_bram[s_slot_id] <= nxt_slot_packed;
          fwd_valid            <= 1'b1;
          fwd_slot_id          <= s_slot_id;
          fwd_data             <= nxt_slot_packed;
          if (alloc_inc && !close_dec)      active_count <= active_count + 16'd1;
          else if (close_dec && !alloc_inc) active_count <= active_count - 16'd1;
        end else begin
          fwd_valid <= 1'b0;
        end
      end else begin
        fwd_valid <= 1'b0;
      end
    end
  end

endmodule : ctd_slot_fsm

`default_nettype wire
