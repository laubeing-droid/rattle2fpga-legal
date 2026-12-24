// sim/tb_bist_check.sv
// Step 089: Verifies Power-On Built-In Self-Test (BIST) locks service until passing golden ROM check,
// then verifies post-BIST external traffic flows cleanly.

module tb_bist_check;
    logic        clk = 1'b0;
    logic        rst = 1'b1;
    wire         bist_done, bist_pass;
    logic        ext_in_valid = 1'b0;
    wire         ext_in_ready;
    logic        ext_in_jurisdiction = 1'b0;
    logic [63:0] ext_amount_cents = 64'd0;
    logic [31:0] ext_delay_days = 32'd0;
    logic        ext_has_exemption = 1'b0;
    logic [7:0]  ext_in_parity8 = 8'd0;
    wire         ext_out_valid, ext_hw_fault_out;
    logic        ext_out_ready = 1'b1;
    wire [7:0]   ext_modality_code;
    wire [15:0]  ext_clause_id;
    wire [63:0]  ext_penalty_surcharge_cents;

    /* verilator lint_off BLKSEQ */
    always #5 clk = ~clk;
    /* verilator lint_on BLKSEQ */

    legal_engine_core_bist_top dut (
        .clk(clk), .rst(rst),
        .bist_done(bist_done), .bist_pass(bist_pass),
        .ext_in_valid(ext_in_valid), .ext_in_ready(ext_in_ready),
        .ext_in_jurisdiction(ext_in_jurisdiction), .ext_amount_cents(ext_amount_cents),
        .ext_delay_days(ext_delay_days), .ext_has_exemption(ext_has_exemption),
        .ext_in_parity8(ext_in_parity8),
        .ext_out_valid(ext_out_valid), .ext_out_ready(ext_out_ready),
        .ext_hw_fault_out(ext_hw_fault_out),
        .ext_modality_code(ext_modality_code), .ext_clause_id(ext_clause_id),
        .ext_penalty_surcharge_cents(ext_penalty_surcharge_cents)
    );

    initial begin
        repeat (3) @(posedge clk);
        if (ext_in_ready !== 1'b0) begin
            $display("[FAIL] External interface must be locked during reset/BIST!");
            $fatal(1);
        end
        rst = 1'b0;

        repeat (8) @(posedge clk);
        if (!bist_done || !bist_pass || !ext_in_ready) begin
            $display("[FAIL] Power-On BIST failed: done=%0b pass=%0b ready=%0b", bist_done, bist_pass, ext_in_ready);
            $fatal(1);
        end

        // Launch post-BIST external Exempt frame (in_jurisdiction=1, has_exemption=1, amt=0, dly=0 => par=0x03^0xA5=0xA6)
        @(negedge clk);
        ext_in_valid        = 1'b1;
        ext_in_jurisdiction = 1'b1;
        ext_has_exemption   = 1'b1;
        ext_amount_cents    = 64'd0;
        ext_delay_days      = 32'd0;
        ext_in_parity8      = 8'hA6;
        @(negedge clk);
        ext_in_valid        = 1'b0;

        @(posedge clk);
        #1;
        if (!ext_out_valid || ext_hw_fault_out || ext_modality_code !== 8'd3 ||
            ext_clause_id !== 16'd102 || ext_penalty_surcharge_cents !== 64'd0) begin
            $display("[FAIL] Post-BIST external verdict mismatch: valid=%0b fault=%0b mod=%0d cid=%0d sur=%0d",
                     ext_out_valid, ext_hw_fault_out, ext_modality_code, ext_clause_id, ext_penalty_surcharge_cents);
            $fatal(1);
        end
        $display("[PASS] Power-On BIST passed (bist_done=1, bist_pass=1) and post-BIST Exempt verdict matched!");
        $finish;
    end
endmodule
