// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// sim/tb_fullstack_parity.sv — Cycle-Accurate Verilator Regression for ALL 7 P0-P4 RTL Cores:
//   1. petition2_core              (P0 overflow-free bankruptcy fee check)
//   2. dag_verdict_core            (P0/P1 InputGuard + narrowed 44b/12b + CSE + DAG + 96b /20 + YorumOzeti5)
//   3. burden_bitemporal_core      (P2/P3 stage burden presumption + bitemporal Lex Mitior + immutable policy)
//   4. pro_rata3_hamilton_core     (P2/P4 base dust/surplus conservation + Hamilton parallel rank network)
//   5. ctd_slot_fsm                (P3 150-bit BRAM slot + RAW bypass + idempotence + capacity exhaustion guard)
//   6. ownership_penetration4_core (P4 4x4 3-hop beneficial ownership penetration & cycle detection)
//   7. rob_ab_tmr_top              (P4 fast/slow ROB in-order retirement + atomic A/B cutover + TMR SEU healing)

`default_nettype none

module tb_fullstack_parity;
  import legal_pkg::*;

  logic clk = 1'b0;
  initial forever #2 clk = ~clk;
  logic rst_n;

  // -------------------------------------------------------------------------
  // 1. P0 petition2_core
  // -------------------------------------------------------------------------
  logic        pet_sv, pet_sr, pet_mv, pet_must;
  logic [63:0] pet_a, pet_f0, pet_f1, pet_rem;
  petition2_core u_pet (
    .clk             (clk),
    .rst_n           (rst_n),
    .s_valid         (pet_sv),
    .s_ready         (pet_sr),
    .s_assets        (pet_a),
    .s_fee0          (pet_f0),
    .s_fee1          (pet_f1),
    .m_valid         (pet_mv),
    .m_ready         (1'b1),
    .m_must_petition (pet_must),
    .m_rem_assets    (pet_rem)
  );

  // -------------------------------------------------------------------------
  // 2. P0/P1 dag_verdict_core (InputGuard + Narrowing + CSE + DAG + /20 + YorumOzeti5)
  // -------------------------------------------------------------------------
  logic            dag_sv, dag_sr, dag_mv, dag_disc, dag_inj_cyc;
  logic [1:0]      dag_ev_j, dag_ev_e;
  logic [63:0]     dag_amt, dag_delay, dag_sur;
  verdict_status_e dag_st;
  modality_e       dag_mod;
  logic [15:0]     dag_cid;
  logic [4:0]      dag_act, dag_win, dag_sum;
  dag_verdict_core u_dag (
    .clk                   (clk),
    .rst_n                 (rst_n),
    .s_valid               (dag_sv),
    .s_ready               (dag_sr),
    .s_ev_jurisdiction     (dag_ev_j),
    .s_ev_exemption        (dag_ev_e),
    .s_has_discretion_flag (dag_disc),
    .s_amount_cents        (dag_amt),
    .s_delay_days          (dag_delay),
    .s_inject_test_cycle   (dag_inj_cyc),
    .m_valid               (dag_mv),
    .m_ready               (1'b1),
    .m_status              (dag_st),
    .m_modality            (dag_mod),
    .m_clause_id           (dag_cid),
    .m_surcharge_cents     (dag_sur),
    .m_active_mask         (dag_act),
    .m_winner_mask         (dag_win),
    .m_summary5            (dag_sum)
  );

  // -------------------------------------------------------------------------
  // 3. P2/P3 burden_bitemporal_core
  // -------------------------------------------------------------------------
  logic           bb_sv, bb_sr, bb_mv, bb_mitigated, bb_rev, bb_context_valid, bb_context_ready, bb_mitior;
  logic [63:0]    bb_pen;
  logic [1:0]     bb_ev;
  logic [7:0]     bb_stage;
  logic [31:0]    bb_ev_day, bb_eval_day, bb_verified_event_day;
  issue_outcome_e bb_out;
  logic [15:0]    bb_presump, bb_ver;
  burden_bitemporal_core u_bb (
    .clk                     (clk),
    .rst_n                   (rst_n),
    .s_valid                 (bb_sv),
    .s_ready                 (bb_sr),
    .s_evidence              (bb_ev),
    .s_event_day             (bb_ev_day),
    .s_eval_day              (bb_eval_day),
    .procedure_valid         (bb_context_valid),
    .procedure_ready         (bb_context_ready),
    .procedure_evidence      (bb_ev),
    .procedure_event_day     (bb_verified_event_day),
    .procedure_eval_day      (bb_eval_day),
    .procedure_stage         (bb_stage),
    .procedure_allow_lex_mitior (bb_mitior),
    .m_valid                 (bb_mv),
    .m_ready                 (1'b1),
    .m_issue_outcome         (bb_out),
    .m_presumption_id        (bb_presump),
    .m_applied_version       (bb_ver),
    .m_final_penalty         (bb_pen),
    .m_retro_mitigated       (bb_mitigated),
    .m_bitemporal_review_req (bb_rev)
  );

  // -------------------------------------------------------------------------
  // 4. P2/P4 pro_rata3_hamilton_core
  // -------------------------------------------------------------------------
  logic        pr_sv, pr_sr, pr_mv, pr_rej;
  logic [63:0] pr_pool, pr_c0, pr_c1, pr_c2, pr_p0, pr_p1, pr_p2, pr_dust, pr_surp;
  pro_rata3_hamilton_core u_pr (
    .clk              (clk),
    .rst_n            (rst_n),
    .s_valid          (pr_sv),
    .s_ready          (pr_sr),
    .s_pool           (pr_pool),
    .s_claim0         (pr_c0),
    .s_claim1         (pr_c1),
    .s_claim2         (pr_c2),
    .m_valid          (pr_mv),
    .m_ready          (1'b1),
    .m_input_rejected (pr_rej),
    .m_payout0        (pr_p0),
    .m_payout1        (pr_p1),
    .m_payout2        (pr_p2),
    .m_rounding_dust  (pr_dust),
    .m_surplus        (pr_surp)
  );

  logic pr_auth_sr, pr_auth_mv, pr_auth_rej;
  logic [63:0] pr_auth_p0, pr_auth_p1, pr_auth_p2, pr_auth_dust, pr_auth_surp;
  pro_rata3_hamilton_authorized_core u_pr_authorized (
    .clk(clk), .rst_n(rst_n), .s_valid(pr_sv), .s_ready(pr_auth_sr),
    .s_pool(pr_pool), .s_claim0(pr_c0), .s_claim1(pr_c1), .s_claim2(pr_c2),
    .m_valid(pr_auth_mv), .m_ready(1'b1), .m_input_rejected(pr_auth_rej),
    .m_payout0(pr_auth_p0), .m_payout1(pr_auth_p1), .m_payout2(pr_auth_p2),
    .m_rounding_dust(pr_auth_dust), .m_surplus(pr_auth_surp)
  );

  // -------------------------------------------------------------------------
  // 5. P3 ctd_slot_fsm
  // -------------------------------------------------------------------------
  logic            ctd_sv, ctd_sr, ctd_mv, ctd_be, ctd_dup, ctd_authorized, ctd_bank;
  logic [1:0]      ctd_slot;
  logic [31:0]     ctd_uid, ctd_day, ctd_seq;
  logic [1:0]      ctd_kind;
  verdict_status_e ctd_st;
  ctd_phase_e      ctd_ph;
  ctd_slot_fsm #(
    .NUM_SLOTS              (8),
    .ADDR_BITS              (3),
    .MAX_ACTIVE_OBLIGATIONS (4)
  ) u_ctd (
    .clk                 (clk),
    .rst_n               (rst_n),
    .s_valid             (ctd_sv),
    .s_ready             (ctd_sr),
    .ingress_event_authorized (ctd_authorized),
    .ingress_bank        (ctd_bank),
    .ingress_slot_id     (ctd_slot),
    .ingress_obligation_uid (ctd_uid),
    .ingress_event_kind  (ctd_kind),
    .ingress_as_of_day   (32'd50),
    .s_event_day         (ctd_day),
    .s_cure_window_days  (16'd5),
    .s_event_seq         (ctd_seq),
    .m_valid             (ctd_mv),
    .m_ready             (1'b1),
    .m_status            (ctd_st),
    .m_phase             (ctd_ph),
    .m_breached_ever     (ctd_be),
    .m_duplicate_ignored (ctd_dup)
  );

  // -------------------------------------------------------------------------
  // 6. P4 ownership_penetration4_core
  // -------------------------------------------------------------------------
  logic            own_sv, own_sr, own_mv, own_cyc;
  logic [15:0]     own_adj, own_tot, own_bps2;
  logic [7:0]      own_root;
  verdict_status_e own_st;
  modality_e       own_mod;
  logic [3:0]      own_mask;
  ownership_penetration4_core u_own (
    .clk              (clk),
    .rst_n            (rst_n),
    .s_valid          (own_sv),
    .s_ready          (own_sr),
    .s_ctrl_adj16     (own_adj),
    .s_bps0           (16'd200),
    .s_bps1           (16'd150),
    .s_bps2           (own_bps2),
    .s_bps3           (16'd9000),
    .s_root_entity    (own_root),
    .m_valid          (own_mv),
    .m_ready          (1'b1),
    .m_status         (own_st),
    .m_modality       (own_mod),
    .m_aggregated_bps (own_tot),
    .m_concerted_mask (own_mask),
    .m_cycle_detected (own_cyc)
  );

  // -------------------------------------------------------------------------
  // 7. P4 rob_ab_tmr_top
  // -------------------------------------------------------------------------
  logic            rob_sv, rob_sr, rob_mv, rob_complex, rob_seu_en, rob_healed;
  logic [63:0]     rob_epoch, rob_amt, rob_cutover;
  logic            rob_epoch_valid, rob_cutover_valid;
  verdict_status_e rob_st;
  modality_e       rob_mod;
  logic [15:0]     rob_slot_tag;
  rob_ab_tmr_top u_rob (
    .clk                   (clk),
    .rst_n                 (rst_n),
    .policy_cutover_valid  (rob_cutover_valid),
    .policy_cutover_epoch_sec (rob_cutover),
    .trusted_epoch_valid   (rob_epoch_valid),
    .trusted_epoch_sec     (rob_epoch),
    .seu_inject_en         (rob_seu_en),
    .seu_inject_mod_mask   (3'b111),
    .s_valid               (rob_sv),
    .s_ready               (rob_sr),
    .s_is_complex_audit    (rob_complex),
    .s_ev_jurisdiction     (EV_TRUE_ONLY),
    .s_ev_exemption        (EV_FALSE_ONLY),
    .s_amount_cents        (rob_amt),
    .s_delay_days          (64'd10),
    .m_valid               (rob_mv),
    .m_ready               (1'b1),
    .m_status              (rob_st),
    .m_modality            (rob_mod),
    .m_active_statute_slot (rob_slot_tag),
    .m_tmr_seu_healed      (rob_healed)
  );

  initial begin
    rst_n = 1'b0;
    pet_sv = 1'b0; pet_a = 64'd0; pet_f0 = 64'd0; pet_f1 = 64'd0;
    dag_sv = 1'b0; dag_ev_j = EV_NEITHER; dag_ev_e = EV_NEITHER;
    dag_disc = 1'b0; dag_amt = 64'd0; dag_delay = 64'd0; dag_inj_cyc = 1'b0;
    bb_sv = 1'b0; bb_ev = EV_NEITHER; bb_stage = 8'd0; bb_ev_day = 32'd0; bb_eval_day = 32'd0;
    bb_context_valid = 1'b0; bb_verified_event_day = 32'd0; bb_mitior = 1'b0;
    pr_sv = 1'b0; pr_pool = 64'd0; pr_c0 = 64'd0; pr_c1 = 64'd0; pr_c2 = 64'd0;
    ctd_authorized = 1'b1; ctd_bank = 1'b0;
    ctd_sv = 1'b0; ctd_slot = 2'd0; ctd_uid = 32'd0; ctd_kind = 2'd0; ctd_day = 32'd0; ctd_seq = 32'd0;
    own_sv = 1'b0; own_adj = 16'd0; own_bps2 = 16'd200; own_root = 8'd0;
    rob_sv = 1'b0; rob_seu_en = 1'b0; rob_epoch = 64'd0; rob_complex = 1'b0; rob_amt = 64'd0;
    rob_epoch_valid = 1'b0; rob_cutover_valid = 1'b0; rob_cutover = 64'd1_700_000_000;

    repeat (3) @(posedge clk);
    @(negedge clk);
    rst_n = 1'b1;
    @(posedge clk); #1;

    if (!pet_sr || !dag_sr || !bb_sr || !pr_sr || !pr_auth_sr || !ctd_sr || !own_sr)
      $fatal(1, "One or more cores failed to assert s_ready after reset");
    if (rob_sr)
      $fatal(1, "ROB accepted facts without a trusted schedule and clock");

    // -----------------------------------------------------------------------
    // [1/7] P0 petition2_core: 2^64-1 wrap trap + exact remaining assets
    // -----------------------------------------------------------------------
    @(negedge clk);
    pet_a  = 64'hFFFF_FFFF_FFFF_FFFF;
    pet_f0 = 64'hFFFF_FFFF_FFFF_FFFF;
    pet_f1 = 64'd1;
    pet_sv = 1'b1;
    @(posedge clk); #1;
    if (!pet_mv || !pet_must || pet_rem !== 64'd0)
      $fatal(1, "P0 petition2 wrap check failed");

    @(negedge clk);
    pet_a  = 64'd1000;
    pet_f0 = 64'd400;
    pet_f1 = 64'd350;
    pet_sv = 1'b1;
    @(posedge clk); #1;
    if (!pet_mv || pet_must || pet_rem !== 64'd250)
      $fatal(1, "P0 petition2 sufficient-assets check failed");
    @(negedge clk);
    pet_sv = 1'b0;

    // -----------------------------------------------------------------------
    // [2/7] P0/P1 dag_verdict_core: InputGuard, /20 surcharge, Exemption, Conflict
    // -----------------------------------------------------------------------
    // 2a. High-value obligated with contract clause and zero surcharge
    @(negedge clk);
    dag_ev_j    = EV_TRUE_ONLY;
    dag_ev_e    = EV_FALSE_ONLY;
    dag_disc    = 1'b0;
    dag_amt     = 64'd25_000_000;
    dag_delay   = 64'd15;
    dag_inj_cyc = 1'b0;
    dag_sv      = 1'b1;
    @(posedge clk); #1;
    if (!dag_mv || dag_st !== STATUS_UNIQUE || dag_mod !== MOD_OBLIGATED ||
        dag_cid !== 16'd201 || dag_sur !== 64'd0 ||
        dag_act !== 5'b01000 || dag_win !== 5'b01000 ||
        dag_sum !== (YORUM_SATISFIED | YORUM_VIOLATED))
      $fatal(1, "P0/P1 dag_verdict_core obligated contract output check failed");

    // 2b. High-value prohibited with exact /20 surcharge (25,000,000 / 20 = 1,250,000)
    @(negedge clk);
    dag_delay = 64'd31;
    dag_sv    = 1'b1;
    @(posedge clk); #1;
    if (!dag_mv || dag_st !== STATUS_UNIQUE || dag_mod !== MOD_PROHIBITED ||
        dag_cid !== 16'd205 || dag_sur !== 64'd1_250_000 ||
        dag_act !== 5'b00100 || dag_win !== 5'b00100 ||
        dag_sum !== YORUM_VIOLATED)
      $fatal(1, "P0/P1 dag_verdict_core prohibited contract output check failed");

    // 2c. InputGuard OOB rejection (> 10^13 cents)
    @(negedge clk);
    dag_amt = 64'd10_000_000_000_001;
    dag_sv  = 1'b1;
    @(posedge clk); #1;
    if (!dag_mv || dag_st !== STATUS_INPUT_REJECTED || dag_mod !== MOD_NONE || dag_sum !== YORUM_CONFLICT)
      $fatal(1, "P0/P1 dag_verdict_core InputGuard OOB check failed");

    // 2d. Evidence clash -> STATUS_CONFLICT + MOD_NONE
    @(negedge clk);
    dag_amt  = 64'd100;
    dag_ev_j = EV_BOTH;
    dag_sv   = 1'b1;
    @(posedge clk); #1;
    if (!dag_mv || dag_st !== STATUS_CONFLICT || dag_mod !== MOD_NONE || dag_sum !== YORUM_CONFLICT)
      $fatal(1, "P0/P1 dag_verdict_core evidence conflict check failed");
    @(negedge clk);
    dag_sv = 1'b0;

    // -----------------------------------------------------------------------
    // [3/7] P2/P3 burden_bitemporal_core: Fixed Policy + Inverted Burden + Lex Mitior
    // -----------------------------------------------------------------------
    @(negedge clk);
    bb_ev       = EV_NEITHER;
    bb_stage    = 8'd2;
    bb_ev_day   = 32'd19_990;
    bb_eval_day = 32'd20_005;
    bb_sv       = 1'b1;
    @(posedge clk); #1;
    if (!bb_mv || bb_out !== ISSUE_PENDING || !bb_rev || bb_presump != 0 ||
        bb_ver != 0 || bb_mitigated || bb_pen != 0)
      $fatal(1, "Bitemporal core decided a case without a verified procedure");

    @(negedge clk);
    bb_verified_event_day = bb_ev_day + 32'd1;
    bb_context_valid = 1'b1;
    bb_mitior = 1'b1;
    if (!bb_context_ready)
      $fatal(1, "Bitemporal context did not join the case frame");
    @(posedge clk); #1;
    if (!bb_mv || bb_out !== ISSUE_PENDING || !bb_rev || bb_pen != 0)
      $fatal(1, "A procedure for different case facts was accepted");

    @(negedge clk);
    bb_verified_event_day = bb_ev_day;
    @(posedge clk); #1;
    if (!bb_mv || bb_out !== ISSUE_ESTABLISHED || bb_presump !== 16'hB202 ||
        bb_ver !== 16'h0002 || !bb_mitigated || bb_pen !== 64'd300_000 || bb_rev)
      $fatal(1, "P2/P3 Burden or Bitemporal Lex Mitior failed");

    @(negedge clk);
    bb_mitior = 1'b0;
    @(posedge clk); #1;
    if (!bb_mv || bb_out !== ISSUE_ESTABLISHED || bb_ver !== 16'h0001 ||
        bb_mitigated || bb_pen !== 64'd500_000 || bb_rev)
      $fatal(1, "Mitigation was applied without trusted eligibility");
    @(negedge clk);
    bb_sv = 1'b0;

    // -----------------------------------------------------------------------
    // [4/7] P2/P4 pro_rata3_hamilton_core: Base Dust vs Authorized Hamilton Mode
    // -----------------------------------------------------------------------
    @(negedge clk);
    pr_pool = 64'd100;
    pr_c0   = 64'd100;
    pr_c1   = 64'd100;
    pr_c2   = 64'd100;
    pr_sv   = 1'b1;
    @(posedge clk); #1;
    if (!pr_mv || pr_rej || pr_p0 !== 64'd33 || pr_p1 !== 64'd33 || pr_p2 !== 64'd33 ||
        pr_dust !== 64'd1 || pr_surp !== 64'd0)
      $fatal(1, "P2 Base pro-rata dust mismatch");

    if (!pr_auth_mv || pr_auth_rej || pr_auth_p0 !== 64'd34 || pr_auth_p1 !== 64'd33 ||
        pr_auth_p2 !== 64'd33 || pr_auth_dust !== 64'd0 || pr_auth_surp !== 64'd0)
      $fatal(1, "P4 Hamilton pro-rata remainder ranking mismatch");
    @(negedge clk);
    pr_sv = 1'b0;

    // -----------------------------------------------------------------------
    // [5/7] P3 ctd_slot_fsm: RAW Bypass + Cure Preservation + Idempotence + Capacity Guard
    // -----------------------------------------------------------------------
    // 5a. Slot 0 breach -> back-to-back cure (RAW forwarding!) -> duplicate seq ignored
    @(negedge clk); ctd_slot = 2'd0; ctd_uid = 32'h101; ctd_kind = 2'd0; ctd_day = 32'd10; ctd_seq = 32'd1; ctd_sv = 1'b1;
    @(posedge clk);
    @(negedge clk); ctd_slot = 2'd0; ctd_uid = 32'h101; ctd_kind = 2'd1; ctd_day = 32'd12; ctd_seq = 32'd2; ctd_sv = 1'b1;
    @(posedge clk);
    @(negedge clk); ctd_slot = 2'd0; ctd_uid = 32'h101; ctd_kind = 2'd1; ctd_day = 32'd12; ctd_seq = 32'd2; ctd_sv = 1'b1;
    @(posedge clk); #1;
    if (!ctd_mv || ctd_st !== STATUS_UNIQUE || ctd_ph !== CTD_CURED || !ctd_be || !ctd_dup)
      $fatal(1, "P3 CTD RAW cure/breached_ever/idempotence check failed");

    // 5b. Fill slot 1 (cap=2 now reached), then slot 2 must fail with STATUS_CAPACITY_EXCEEDED
    // Closing and retransmitting an accepted event return the same obligation result.
    @(negedge clk); ctd_kind = 2'd2; ctd_day = 32'd13; ctd_seq = 32'd4;
    @(posedge clk); #1;
    if (!ctd_mv || ctd_st !== STATUS_INPUT_REJECTED || ctd_ph !== CTD_CURED)
      $fatal(1, "CTD sequence gap changed the state");
    @(negedge clk); ctd_day = 32'd51; ctd_seq = 32'd3;
    @(posedge clk); #1;
    if (!ctd_mv || ctd_st !== STATUS_INPUT_REJECTED || ctd_ph !== CTD_CURED)
      $fatal(1, "CTD observation date rejection changed the state");
    @(negedge clk); ctd_kind = 2'd3; ctd_day = 32'd13; ctd_seq = 32'd3;
    @(posedge clk); #1;
    if (!ctd_mv || ctd_st !== STATUS_UNIQUE || ctd_ph !== CTD_CLOSED || !ctd_be || ctd_dup)
      $fatal(1, "P3 CTD close did not retain breach history");

    @(negedge clk);
    @(posedge clk); #1;
    if (!ctd_mv || ctd_st !== STATUS_UNIQUE || ctd_ph !== CTD_CLOSED || !ctd_be || !ctd_dup)
      $fatal(1, "P3 CTD close retransmission did not retain its accepted result");

    // A later breach begins a new cure window for the same obligation.
    @(negedge clk); ctd_kind = 2'd0; ctd_day = 32'd20; ctd_seq = 32'd4;
    @(posedge clk); #1;
    if (!ctd_mv || ctd_st !== STATUS_UNIQUE || ctd_ph !== CTD_CURE_PENDING || !ctd_be || ctd_dup)
      $fatal(1, "P3 CTD failed to reopen on a newer breach");

    @(negedge clk); ctd_slot = 2'd1; ctd_uid = 32'h102; ctd_kind = 2'd0; ctd_day = 32'd10; ctd_seq = 32'd1; ctd_sv = 1'b1;
    @(posedge clk);
    @(negedge clk); ctd_slot = 2'd2; ctd_uid = 32'h103; ctd_kind = 2'd0; ctd_day = 32'd10; ctd_seq = 32'd1; ctd_sv = 1'b1;
    @(posedge clk); #1;
    if (!ctd_mv || ctd_st !== STATUS_CAPACITY_EXCEEDED)
      $fatal(1, "P3 CTD failed to reject capacity overflow");
    @(negedge clk);
    ctd_bank = 1'b1;
    @(posedge clk); #1;
    if (!ctd_mv || ctd_st !== STATUS_UNIQUE || ctd_ph !== CTD_CURE_PENDING)
      $fatal(1, "CTD reserved bank capacity mismatch");

    @(negedge clk); ctd_authorized = 1'b0;
    @(posedge clk); #1;
    if (!ctd_mv || ctd_st !== STATUS_INPUT_REJECTED || ctd_ph !== CTD_PRIMARY_PENDING || ctd_be || ctd_dup)
      $fatal(1, "CTD unauthorized ingress must return neutral rejection");

    @(negedge clk);
    ctd_sv = 1'b0;

    // -----------------------------------------------------------------------
    // [6/7] P4 ownership_penetration4_core: 0->1->2->0 cycle, 200+150+200 = 550 bps
    // -----------------------------------------------------------------------
    @(negedge clk);
    own_adj = 16'b0000_0001_0100_0010;
    own_sv  = 1'b1;
    @(posedge clk); #1;
    if (!own_mv || own_st !== STATUS_UNIQUE || own_mod !== MOD_OBLIGATED ||
        own_tot !== 16'd550 || own_mask !== 4'b0111 || !own_cyc)
      $fatal(1, "P4 Ownership penetration or cycle detection failed");
    @(negedge clk); own_bps2 = 16'd149;
    @(posedge clk); #1;
    if (!own_mv || own_st !== STATUS_UNIQUE || own_mod !== MOD_PERMITTED || own_tot !== 16'd499)
      $fatal(1, "P4 ownership immediately below the disclosure threshold");
    @(negedge clk); own_bps2 = 16'd150;
    @(posedge clk); #1;
    if (!own_mv || own_st !== STATUS_UNIQUE || own_mod !== MOD_OBLIGATED || own_tot !== 16'd500)
      $fatal(1, "P4 ownership exactly at the disclosure threshold");
    @(negedge clk); own_root = 8'd4;
    @(posedge clk); #1;
    if (!own_mv || own_st !== STATUS_INPUT_REJECTED || own_mod !== MOD_NONE ||
        own_tot != 0 || own_mask != 0 || own_cyc)
      $fatal(1, "P4 ownership accepted an invalid root");
    @(negedge clk); own_root = 8'd0; own_bps2 = 16'd9800;
    @(posedge clk); #1;
    if (!own_mv || own_st !== STATUS_INPUT_REJECTED || own_mod !== MOD_NONE || own_tot != 0)
      $fatal(1, "P4 ownership accepted holdings above the aggregate limit");
    @(negedge clk);
    own_sv = 1'b0;

    // -----------------------------------------------------------------------
    // [7/7] P4 rob_ab_tmr_top: Slow->Fast In-Order ROB + Atomic A/B Cutover + TMR SEU Healing
    // -----------------------------------------------------------------------
    @(negedge clk);
    rob_cutover_valid = 1'b1;
    rob_sv = 1'b1;
    @(posedge clk); #1;
    if (rob_sr || rob_mv)
      $fatal(1, "ROB admitted a case before receiving trusted time");

    // Tx1 deliberately repeats the configuration port with a different value.
    // The original schedule must still select Slot A.
    @(negedge clk);
    rob_cutover = 64'd1;
    rob_epoch_valid = 1'b1;
    rob_seu_en  = 1'b1;
    rob_epoch   = 64'd1_699_999_999;
    rob_complex = 1'b1;
    rob_amt     = 64'd6_000_000;
    rob_sv      = 1'b1;
    @(posedge clk);

    // Tx2: Fast-Path, AT cutover epoch -> Slot-B (threshold 5M -> 6M is MOD_OBLIGATED)
    @(negedge clk);
    rob_epoch   = 64'd1_700_000_000;
    rob_complex = 1'b0;
    rob_amt     = 64'd6_000_000;
    rob_sv      = 1'b1;
    @(posedge clk);

    // Tx3: once the trusted cutover has happened, a lower timestamp cannot reopen A.
    @(negedge clk);
    rob_epoch   = 64'd1_699_999_999;
    rob_cutover_valid = 1'b0;
    @(posedge clk);

    @(negedge clk);
    rob_sv      = 1'b0;

    // Wait for Tx1 (Slow-Path) to retire FIRST despite Tx2 being Fast-Path, AND verify TMR healed 3-bit SEU flip!
    wait (rob_mv == 1'b1);
    #1;
    if (rob_st !== STATUS_UNIQUE || rob_slot_tag !== 16'h000A || rob_mod !== MOD_PERMITTED || !rob_healed)
      $fatal(1, "P4 ROB out-of-order hazard or TMR SEU healing failed on Tx1!");

    @(posedge clk);
    #1;
    if (!rob_mv || rob_st !== STATUS_UNIQUE || rob_slot_tag !== 16'h000B || rob_mod !== MOD_OBLIGATED || !rob_healed)
      $fatal(1, "P4 Atomic A/B cutover or ROB retirement failed on Tx2!");

    @(posedge clk); #1;
    if (!rob_mv || rob_slot_tag !== 16'h000B || rob_mod !== MOD_OBLIGATED)
      $fatal(1, "ROB rolled the policy back after cutover");

    $display("[PASS] FULL-STACK P0-P4 PARITY COMPLETE (7/7 cores: petition2, dag_verdict+/20, burden_bitemporal, pro_rata3_hamilton, ctd_slot_fsm, ownership_penetration4, rob_ab_tmr_top)!");
    $finish;
  end

endmodule : tb_fullstack_parity

`default_nettype wire
