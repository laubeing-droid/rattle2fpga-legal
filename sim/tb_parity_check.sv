// sim/tb_parity_check.sv
// 第八阶段模板：x86 参考输出 vs RTL 周期精确流式握手与反压对账测试台

`timescale 1ns/1ps

module tb_parity_check;
    logic        clk = 1'b0;
    logic        rst = 1'b1;
    always #2.0 clk = ~clk; // 250 MHz target clock

    logic        in_valid;
    wire         in_ready;
    logic        in_jurisdiction;
    logic [63:0] amount_cents;
    logic [31:0] delay_days;
    logic        has_exemption;

    wire         out_valid;
    logic        out_ready;
    wire  [7:0]  modality_code;
    wire  [15:0] clause_id;
    wire  [63:0] penalty_surcharge_cents;

    legal_engine_core dut (
        .clk(clk),
        .rst(rst),
        .in_valid(in_valid),
        .in_ready(in_ready),
        .in_jurisdiction(in_jurisdiction),
        .amount_cents(amount_cents),
        .delay_days(delay_days),
        .has_exemption(has_exemption),
        .out_valid(out_valid),
        .out_ready(out_ready),
        .modality_code(modality_code),
        .clause_id(clause_id),
        .penalty_surcharge_cents(penalty_surcharge_cents)
    );

    initial begin
        in_valid = 1'b0;
        out_ready = 1'b1;
        in_jurisdiction = 1'b0;
        amount_cents = 64'd0;
        delay_days = 32'd0;
        has_exemption = 1'b0;

        repeat (4) @(posedge clk);
        rst = 1'b0;

        // Corner Case 1: High amount + overdue > 30 days -> Prohibited (code 2, clause 205, 5% surcharge)
        @(posedge clk);
        in_valid <= 1'b1;
        in_jurisdiction <= 1'b1;
        amount_cents <= 64'd20_000_000;
        delay_days <= 32'd31;
        has_exemption <= 1'b0;

        @(posedge clk);
        in_valid <= 1'b0;

        @(posedge clk);
        if (!out_valid || modality_code !== 8'd2 || clause_id !== 16'd205 || penalty_surcharge_cents !== 64'd1_000_000) begin
            $display("[FAIL] Parity mismatch on Prohibited corner case! got mod=%0d clause=%0d surcharge=%0d",
                     modality_code, clause_id, penalty_surcharge_cents);
            $fatal(1);
        end else begin
            $display("[PASS] Corner case 1 matched x86 Rattle reference output exactly.");
        end

        $finish;
    end
endmodule
