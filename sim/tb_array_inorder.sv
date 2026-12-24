// sim/tb_array_inorder.sv
// Step 084: Verifies 4-core Round-Robin Dispatcher + In-Order Collector preserves strict FIFO packet
// ordering across 1,000 varied frames under chaotic backpressure, and verifies 4-lane SIMD parallel burst.

module tb_array_inorder;
    logic        clk = 1'b0;
    logic        rst = 1'b1;

    /* verilator lint_off BLKSEQ */
    always #5 clk = ~clk;
    /* verilator lint_on BLKSEQ */

    // --- DUT 1: 4-Core Round-Robin In-Order Array ---
    logic        rr_in_valid = 1'b0;
    wire         rr_in_ready;
    logic        rr_in_jur = 1'b0;
    logic [63:0] rr_amt = 64'd0;
    logic [31:0] rr_dly = 32'd0;
    logic        rr_exm = 1'b0;
    logic [7:0]  rr_par = 8'd0;
    wire         rr_out_valid, rr_hw_fault;
    logic        rr_out_ready = 1'b1;
    wire [7:0]   rr_mod;
    wire [15:0]  rr_cid;
    wire [63:0]  rr_sur;

    legal_engine_core_rr_array u_rr (
        .clk(clk), .rst(rst),
        .in_valid(rr_in_valid), .in_ready(rr_in_ready),
        .in_jurisdiction(rr_in_jur), .amount_cents(rr_amt),
        .delay_days(rr_dly), .has_exemption(rr_exm), .in_parity8(rr_par),
        .out_valid(rr_out_valid), .out_ready(rr_out_ready), .hw_fault_out(rr_hw_fault),
        .modality_code(rr_mod), .clause_id(rr_cid), .penalty_surcharge_cents(rr_sur)
    );

    // --- DUT 2: 4-Lane Parallel SIMD Spatial Array (4 frames/cycle) ---
    logic [3:0]   s4_in_valid = 4'b0;
    wire  [3:0]   s4_in_ready;
    logic [3:0]   s4_in_jur = 4'b0;
    logic [255:0] s4_amt_vec = 256'd0;
    logic [127:0] s4_dly_vec = 128'd0;
    logic [3:0]   s4_exm = 4'b0;
    logic [31:0]  s4_par_vec = 32'd0;
    wire  [3:0]   s4_out_valid, s4_hw_fault;
    logic [3:0]   s4_out_ready = 4'hF;
    wire  [31:0]  s4_mod_vec;
    wire  [63:0]  s4_cid_vec;
    wire  [255:0] s4_sur_vec;

    legal_engine_core_simd4 u_simd4 (
        .clk(clk), .rst(rst),
        .in_valid(s4_in_valid), .in_ready(s4_in_ready),
        .in_jurisdiction(s4_in_jur), .amount_cents_vec(s4_amt_vec),
        .delay_days_vec(s4_dly_vec), .has_exemption(s4_exm), .in_parity8_vec(s4_par_vec),
        .out_valid(s4_out_valid), .out_ready(s4_out_ready), .hw_fault_out(s4_hw_fault),
        .modality_code_vec(s4_mod_vec), .clause_id_vec(s4_cid_vec),
        .penalty_surcharge_vec(s4_sur_vec)
    );

    function automatic logic [7:0] calc_par(
        input logic j, input logic [63:0] a, input logic [31:0] d, input logic e
    );
        calc_par = {6'd0, e, j} ^
                   a[7:0] ^ a[15:8] ^ a[23:16] ^ a[31:24] ^
                   a[39:32] ^ a[47:40] ^ a[55:48] ^ a[63:56] ^
                   d[7:0] ^ d[15:8] ^ d[23:16] ^ d[31:24] ^ 8'hA5;
    endfunction

    // Unique traceable Prohibited amounts: 20_000_000 + 20 * seq => exact surcharge = 1_000_000 + seq
    int sent_cnt = 0;
    int recv_cnt = 0;
    int cycle_cnt = 0;
    localparam int TOTAL_FRAMES = 1000;

    initial begin
        repeat (4) @(posedge clk);
        @(negedge clk);
        rst = 1'b0;

        // 1. Test 4-Core Round-Robin In-Order Array with chaotic out_ready backpressure
        while (recv_cnt < TOTAL_FRAMES) begin
            @(negedge clk);
            // Chaotic backpressure pattern (stalls ~35% of cycles)
            rr_out_ready = ((cycle_cnt * 7 + 3) % 11) >= 4;

            if (sent_cnt < TOTAL_FRAMES) begin
                logic [63:0] amt_i;
                amt_i = 64'd20_000_000 + 64'd20 * 64'(sent_cnt);
                rr_in_valid = 1'b1;
                rr_in_jur   = 1'b1;
                rr_amt      = amt_i;
                rr_dly      = 32'd31;
                rr_exm      = 1'b0;
                rr_par      = calc_par(1'b1, amt_i, 32'd31, 1'b0);
            end else begin
                rr_in_valid = 1'b0;
            end

            #1;
            if (rr_in_valid && rr_in_ready) begin
                sent_cnt = sent_cnt + 1;
            end
            if ((rr_out_valid || rr_hw_fault) && rr_out_ready) begin
                logic [63:0] exp_sur;
                exp_sur = 64'd1_000_000 + 64'(recv_cnt);
                if (!rr_out_valid || rr_hw_fault || rr_mod !== 8'd2 || rr_cid !== 16'd205 || rr_sur !== exp_sur) begin
                    $display("[FAIL] RR-Array out-of-order or mismatch at seq=%0d: exp_sur=%0d got_sur=%0d mod=%0d cid=%0d",
                             recv_cnt, exp_sur, rr_sur, rr_mod, rr_cid);
                    $fatal(1);
                end
                recv_cnt = recv_cnt + 1;
            end
            @(posedge clk);
            cycle_cnt = cycle_cnt + 1;
            if (cycle_cnt > 10000) begin
                $display("[FAIL] Timeout waiting for RR-Array drain (sent=%0d recv=%0d)", sent_cnt, recv_cnt);
                $fatal(1);
            end
        end
        $display("[PASS] 4-Core Round-Robin In-Order Array verified: %0d/%0d frames in strict FIFO order under chaotic backpressure!",
                 recv_cnt, TOTAL_FRAMES);

        // 2. Test 4-Lane SIMD Spatial Array: 4 distinct statutory modalities in ONE clock cycle!
        @(negedge clk);
        s4_in_valid = 4'b1111;
        // Lane 0: OutOfScope (mod=4, cid=0, sur=0)
        // Lane 1: Exempt     (mod=3, cid=102, sur=0)
        // Lane 2: Prohibited (mod=2, cid=205, sur=1_000_000)
        // Lane 3: Obligated  (mod=1, cid=201, sur=0)
        s4_in_jur  = 4'b1110;
        s4_exm     = 4'b0010;
        s4_amt_vec = {64'd10_000_000, 64'd20_000_000, 64'd50_000_000, 64'd50_000_000};
        s4_dly_vec = {32'd30,         32'd31,         32'd40,         32'd40};
        s4_par_vec = {
            calc_par(1'b1, 64'd10_000_000, 32'd30, 1'b0),
            calc_par(1'b1, 64'd20_000_000, 32'd31, 1'b0),
            calc_par(1'b1, 64'd50_000_000, 32'd40, 1'b1),
            calc_par(1'b0, 64'd50_000_000, 32'd40, 1'b0)
        };
        #1;

        if (s4_in_ready !== 4'hF) begin
            $display("[FAIL] SIMD4 expected all 4 lanes ready");
            $fatal(1);
        end
        @(negedge clk);
        s4_in_valid = 4'b0000;

        @(posedge clk);
        #1;
        if (s4_out_valid !== 4'b1111 || s4_hw_fault !== 4'b0000 ||
            s4_mod_vec[7:0]   !== 8'd4 || s4_cid_vec[15:0]  !== 16'd0   || s4_sur_vec[63:0]    !== 64'd0 ||
            s4_mod_vec[15:8]  !== 8'd3 || s4_cid_vec[31:16] !== 16'd102 || s4_sur_vec[127:64]  !== 64'd0 ||
            s4_mod_vec[23:16] !== 8'd2 || s4_cid_vec[47:32] !== 16'd205 || s4_sur_vec[191:128] !== 64'd1_000_000 ||
            s4_mod_vec[31:24] !== 8'd1 || s4_cid_vec[63:48] !== 16'd201 || s4_sur_vec[255:192] !== 64'd0) begin
            $display("[FAIL] SIMD4 mismatch: valid=%b fault=%b mod=%h cid=%h sur=%h par_vec=%h lane0_par=%h lane0_exp=%h lane0_amt=%0d",
                     s4_out_valid, s4_hw_fault, s4_mod_vec, s4_cid_vec, s4_sur_vec,
                     s4_par_vec,
                     u_simd4.gen_simd4[0].u_core.in_parity8,
                     u_simd4.gen_simd4[0].u_core.expected_parity8,
                     u_simd4.gen_simd4[0].u_core.amount_cents);
            $fatal(1);
        end
        $display("[PASS] 4-Lane Parallel SIMD Spatial Array verified: 4 simultaneous verdicts in 1 clock cycle (4x throughput)!");
        $finish;
    end
endmodule
