// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Phase 3 Complete Stateful CTD Engine:
//   - 150-bit BRAM slot per obligation instance
//   - 1-stage RAW bypass forwarding for back-to-back same-entity events
//   - Consecutive sequences, duplicate suppression, and event dates bounded by trusted observation
//   - Monotonic `breached_ever` preservation (`CTD_CURED` never erases primary breach history)
//   - Two trusted ingress banks with independently reserved capacity.
//     NUM_SLOTS is the total address space (2**ADDR_BITS); each bank has
//     floor(MAX_ACTIVE_OBLIGATIONS/2) live slots.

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
  // Trusted ingress attaches this metadata atomically to each accepted event.
  // The gateway binds a principal to a bank and authorizes the slot, UID and transition.
  input  wire                        ingress_event_authorized,
  input  wire                        ingress_bank,
  input  wire  [ADDR_BITS-2:0]       ingress_slot_id,
  input  wire  [31:0]                ingress_obligation_uid,
  input  wire  [1:0]                 ingress_event_kind, // 0=breach, 1=cure, 2=audit, 3=close
  // The ingress supplies its current observed day, separately from the event's date.
  input  wire  [31:0]                ingress_as_of_day,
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

  localparam logic [15:0] BANK_QUOTA = 16'(MAX_ACTIVE_OBLIGATIONS / 2);
  wire [ADDR_BITS-1:0] slot_id = {ingress_bank, ingress_slot_id};
  localparam logic [31:0] TERMINAL_SEQ = 32'hffff_ffff;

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

  // [149] active | [148] history present | [147:145] phase | [144] breached ever
  // [143:112] cure start | [111:96] window | [95:64] sequence | [63:32] day | [31:0] UID
  logic [149:0] slot_bram [0:NUM_SLOTS-1];
  logic [15:0] active_count [0:1];

  logic fwd_valid;
  logic [ADDR_BITS-1:0] fwd_slot_id;
  logic [149:0] fwd_data;

  integer idx;
  logic [149:0] cur_slot, nxt_slot_packed;
  logic cur_valid, cur_seen, cur_breached_ever, nxt_valid, nxt_breached_ever;
  legal_pkg::ctd_phase_e cur_phase, nxt_phase;
  logic [31:0] cur_start_day, cur_last_seq, cur_last_day, cur_uid, nxt_start_day;
  logic [15:0] cur_window, nxt_window;
  logic same_uid, is_dup, stale_event, capacity_fault, write_slot;
  logic terminal_close, next_sequence, credible_day;
  legal_pkg::verdict_status_e comb_status;

  always_comb begin
    cur_slot = (fwd_valid && (fwd_slot_id == slot_id)) ? fwd_data : slot_bram[slot_id];

    cur_valid         = cur_slot[149];
    cur_seen          = cur_slot[148];
    cur_phase         = bits_to_ctd_phase(cur_slot[147:145]);
    cur_breached_ever = cur_slot[144];
    cur_start_day     = cur_slot[143:112];
    cur_window        = cur_slot[111:96];
    cur_last_seq      = cur_slot[95:64];
    cur_last_day      = cur_slot[63:32];
    cur_uid           = cur_slot[31:0];

    same_uid = ingress_event_authorized && cur_seen && (cur_uid == ingress_obligation_uid);
    is_dup = same_uid && (s_event_seq == cur_last_seq);
    stale_event = same_uid && !is_dup &&
                  ((s_event_seq < cur_last_seq) || (s_event_day < cur_last_day));
    terminal_close = cur_valid && same_uid &&
                     (ingress_event_kind == 2'd3) && (s_event_seq == TERMINAL_SEQ);
    next_sequence = same_uid ?
                    (cur_last_seq < TERMINAL_SEQ && (s_event_seq == cur_last_seq + 32'd1)) :
                    (s_event_seq == 32'd1);
    credible_day = s_event_day <= ingress_as_of_day;
    capacity_fault = (cur_valid && !same_uid) ||
                     (!cur_valid && (ingress_event_kind == 2'd0) && (active_count[ingress_bank] >= BANK_QUOTA));

    nxt_valid = cur_valid;
    nxt_phase = (cur_valid || same_uid) ? cur_phase : legal_pkg::CTD_PRIMARY_PENDING;
    nxt_breached_ever = same_uid && cur_breached_ever;
    nxt_start_day = cur_start_day;
    nxt_window = cur_window;
    write_slot = 1'b0;
    comb_status = legal_pkg::STATUS_UNIQUE;

    // A repeated sequence returns the stored result, including after close.
    // Review and rejected events leave the prior state and ordering watermark intact.
    if (!ingress_event_authorized) begin
      comb_status = legal_pkg::STATUS_INPUT_REJECTED;
      nxt_phase = legal_pkg::CTD_PRIMARY_PENDING;
    end else if (is_dup) begin
      comb_status = legal_pkg::STATUS_UNIQUE;
    end else if (stale_event) begin
      comb_status = legal_pkg::STATUS_PENDING_REVIEW;
    end else if ((s_event_seq == TERMINAL_SEQ) && (ingress_event_kind != 2'd3)) begin
      // A live obligation must retain a strictly newer sequence for closure.
      comb_status = legal_pkg::STATUS_INPUT_REJECTED;
    end else if (!credible_day) begin
      comb_status = legal_pkg::STATUS_INPUT_REJECTED;
    end else if (capacity_fault) begin
      comb_status = legal_pkg::STATUS_CAPACITY_EXCEEDED;
    end else if (!(next_sequence || terminal_close) || (!cur_valid && (ingress_event_kind != 2'd0))) begin
      comb_status = legal_pkg::STATUS_INPUT_REJECTED;
    end else begin
      write_slot = 1'b1;
      case (ingress_event_kind)
        2'd0: begin
          if (!cur_valid || (cur_phase == legal_pkg::CTD_PRIMARY_PENDING)) begin
            nxt_valid = 1'b1;
            nxt_phase = legal_pkg::CTD_CURE_PENDING;
            nxt_breached_ever = 1'b1;
            nxt_start_day = s_event_day;
            nxt_window = s_cure_window_days;
          end else if (cur_phase == legal_pkg::CTD_CURE_PENDING) begin
            nxt_phase = legal_pkg::CTD_ESCALATABLE;
          end
        end
        2'd1: begin
          if (cur_phase == legal_pkg::CTD_CURE_PENDING) begin
            if ((s_event_day - cur_start_day) <= {16'd0, cur_window})
              nxt_phase = legal_pkg::CTD_CURED;
            else
              nxt_phase = legal_pkg::CTD_ESCALATABLE;
          end
        end
        2'd2: begin
          if ((cur_phase == legal_pkg::CTD_CURE_PENDING) &&
              ((s_event_day - cur_start_day) > {16'd0, cur_window}))
            nxt_phase = legal_pkg::CTD_ESCALATABLE;
        end
        2'd3: begin
          nxt_valid = 1'b0;
          nxt_phase = legal_pkg::CTD_CLOSED;
        end
      endcase
    end

    nxt_slot_packed = {
      nxt_valid, 1'b1, nxt_phase, nxt_breached_ever, nxt_start_day, nxt_window,
      s_event_seq, s_event_day, ingress_obligation_uid
    };
  end

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      for (idx = 0; idx < NUM_SLOTS; idx = idx + 1) slot_bram[idx] <= '0;
      active_count[0]     <= 16'd0;
      active_count[1]     <= 16'd0;
      fwd_valid           <= 1'b0;
      fwd_slot_id         <= '0;
      fwd_data            <= '0;
      m_valid             <= 1'b0;
      m_status            <= legal_pkg::STATUS_NO_RULE;
      m_phase             <= legal_pkg::CTD_PRIMARY_PENDING;
      m_breached_ever     <= 1'b0;
      m_duplicate_ignored <= 1'b0;
    end else if (s_ready) begin
      m_valid <= s_valid;
      fwd_valid <= s_valid && write_slot;
      if (s_valid) begin
        m_status            <= comb_status;
        m_phase             <= nxt_phase;
        m_breached_ever     <= nxt_breached_ever;
        m_duplicate_ignored <= is_dup;
        if (write_slot) begin
          slot_bram[slot_id] <= nxt_slot_packed;
          fwd_slot_id         <= slot_id;
          fwd_data            <= nxt_slot_packed;
          if (nxt_valid && !cur_valid)
            active_count[ingress_bank] <= active_count[ingress_bank] + 16'd1;
          else if (cur_valid && !nxt_valid)
            active_count[ingress_bank] <= active_count[ingress_bank] - 16'd1;
        end
      end
    end
  end

`ifdef FORMAL
  // Reference admission for the current slot, independent of the implementation's status ordering.
  wire order_ok = !same_uid || ((s_event_seq > cur_last_seq) && (s_event_day >= cur_last_day));
  wire may_allocate = (ingress_event_kind == 2'd0) && (active_count[ingress_bank] < BANK_QUOTA);
  wire sequence_ok = (s_event_seq < TERMINAL_SEQ) || (ingress_event_kind == 2'd3);
  wire consecutive = same_uid ?
      ({1'b0, s_event_seq} == ({1'b0, cur_last_seq} + 33'd1)) : (s_event_seq == 32'd1);
  wire closure = cur_valid && same_uid && (s_event_seq == TERMINAL_SEQ) && (ingress_event_kind == 2'd3);
  wire admitted = ingress_event_authorized && sequence_ok && order_ok &&
                  (consecutive || closure) && (s_event_day <= ingress_as_of_day) &&
                  (cur_valid ? same_uid : may_allocate);
  reg past_valid = 1'b0;
  for (genvar bank = 0; bank < 2; bank = bank + 1) begin : check_bank
    reg [15:0] slots_in_use;
    integer local_slot;
    always @* begin
      slots_in_use = 16'd0;
      for (local_slot = 0; local_slot < NUM_SLOTS / 2; local_slot = local_slot + 1)
        slots_in_use = slots_in_use + {15'd0, slot_bram[bank * (NUM_SLOTS / 2) + local_slot][149]};
    end
    always @(posedge clk) begin
      if (rst_n) begin
        assert(active_count[bank] == slots_in_use);
        assert(active_count[bank] <= BANK_QUOTA);
      end
    end
  end

  always @(posedge clk) begin
    past_valid <= 1'b1;
    if (!past_valid) assume(!rst_n);
    if (rst_n) begin
      assert(!fwd_valid || fwd_data == slot_bram[fwd_slot_id]);
      assert(write_slot == admitted);
      if (cur_valid && same_uid && (ingress_event_kind == 2'd3) &&
          (s_event_seq == TERMINAL_SEQ) && (s_event_day >= cur_last_day) && (s_event_day <= ingress_as_of_day))
        assert(write_slot);
      if (past_valid && $past(rst_n && s_valid && s_ready)) begin
        assert(m_valid);
        assert(m_duplicate_ignored == $past(is_dup));
        if (!$past(ingress_event_authorized)) begin
          assert(m_status == legal_pkg::STATUS_INPUT_REJECTED);
          assert(m_phase == legal_pkg::CTD_PRIMARY_PENDING);
          assert(!m_breached_ever && !m_duplicate_ignored);
        end
        if ($past(stale_event)) begin
          assert(m_status == legal_pkg::STATUS_PENDING_REVIEW);
          assert(m_phase == $past(cur_phase));
          assert(m_breached_ever == $past(cur_breached_ever));
        end
      end
      cover(past_valid && m_valid && m_duplicate_ignored && (m_phase == legal_pkg::CTD_CLOSED));
      cover(past_valid && m_valid && (m_status == legal_pkg::STATUS_PENDING_REVIEW));
      cover(past_valid && active_count[0] == BANK_QUOTA && ingress_bank && admitted && !cur_valid);
      cover(past_valid && active_count[1] == BANK_QUOTA && !ingress_bank && admitted && !cur_valid);
      cover(past_valid && m_valid && (m_phase == legal_pkg::CTD_CLOSED) &&
            $past(rst_n && s_valid && s_ready && admitted && (s_event_seq == TERMINAL_SEQ)));
    end
  end

  for (genvar slot = 0; slot < NUM_SLOTS; slot = slot + 1) begin : check_slot
    always @(posedge clk) begin
      if (rst_n) begin
        assert(!slot_bram[slot][149] || (slot_bram[slot][148] &&
                                       slot_bram[slot][95:64] < TERMINAL_SEQ &&
                                       slot_bram[slot][63:32] >= slot_bram[slot][143:112]));
        if (past_valid && $past(rst_n)) begin
          if ($past(s_valid && s_ready && admitted && (slot_id == ADDR_BITS'(slot)))) begin
            assert(slot_bram[slot][149] == $past(ingress_event_kind != 2'd3));
            assert(slot_bram[slot][148]);
            assert(slot_bram[slot][95:0] == $past({s_event_seq, s_event_day, ingress_obligation_uid}));
            assert(slot_bram[slot][63:32] <= $past(ingress_as_of_day));
            if ($past(cur_valid && (ingress_event_kind != 2'd3)))
              assert({1'b0, slot_bram[slot][95:64]} == {1'b0, $past(cur_last_seq)} + 33'd1);
            if (!$past(same_uid))
              assert(slot_bram[slot][95:64] == 32'd1);
          end else begin
            assert(slot_bram[slot] == $past(slot_bram[slot]));
          end
        end
      end
    end
  end
`endif

endmodule : ctd_slot_fsm

`default_nettype wire
