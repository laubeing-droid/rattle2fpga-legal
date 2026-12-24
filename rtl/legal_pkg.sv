// SPDX-License-Identifier: LicenseRef-MITNC-1.1
`default_nettype none

package legal_pkg;

  typedef enum logic [2:0] {
    MOD_NONE         = 3'd0, // Strictly reserved invalid/unresolved state
    MOD_PERMITTED    = 3'd1,
    MOD_OBLIGATED    = 3'd2,
    MOD_PROHIBITED   = 3'd3,
    MOD_EXEMPT       = 3'd4,
    MOD_OUT_OF_SCOPE = 3'd5
  } modality_e;

  typedef enum logic [2:0] {
    STATUS_NO_RULE           = 3'd0,
    STATUS_UNIQUE            = 3'd1,
    STATUS_CONFLICT          = 3'd2,
    STATUS_PENDING_REVIEW    = 3'd3,
    STATUS_INPUT_REJECTED    = 3'd4,
    STATUS_CAPACITY_EXCEEDED = 3'd5
  } verdict_status_e;

  typedef enum logic [1:0] {
    ISSUE_PENDING     = 2'b00,
    ISSUE_ESTABLISHED = 2'b01,
    ISSUE_REBUTTED    = 2'b10,
    ISSUE_CONFLICT    = 2'b11
  } issue_outcome_e;

  /* verilator lint_off UNUSEDPARAM */
  localparam logic [1:0] EV_NEITHER    = 2'b00;
  localparam logic [1:0] EV_TRUE_ONLY  = 2'b01;
  localparam logic [1:0] EV_FALSE_ONLY = 2'b10;
  localparam logic [1:0] EV_BOTH       = 2'b11;

  localparam logic [4:0] YORUM_SATISFIED  = 5'b00001;
  localparam logic [4:0] YORUM_VIOLATED   = 5'b00010;
  localparam logic [4:0] YORUM_DISCRETION = 5'b00100;
  localparam logic [4:0] YORUM_MISSING    = 5'b01000;
  localparam logic [4:0] YORUM_CONFLICT   = 5'b10000;
  /* verilator lint_on UNUSEDPARAM */

  typedef enum logic [2:0] {
    CTD_PRIMARY_PENDING = 3'd0,
    CTD_BREACHED        = 3'd1,
    CTD_CURE_PENDING    = 3'd2,
    CTD_CURED           = 3'd3,
    CTD_ESCALATABLE     = 3'd4,
    CTD_REVIEW          = 3'd5,
    CTD_CLOSED          = 3'd6
  } ctd_phase_e;

endpackage : legal_pkg

`default_nettype wire
