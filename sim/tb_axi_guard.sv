// SPDX-License-Identifier: LicenseRef-MITNC-1.1
module tb_axi_guard;
    logic clk = 1'b0;
    /* verilator lint_off BLKSEQ */
    always #5 clk = ~clk;
    /* verilator lint_on BLKSEQ */
    logic reset_n = 1'b0;
    logic request = 1'b0, verified_valid = 1'b0;
    logic [127:0] request_word = '0;
    logic [97:0] verified_fact = '0;
    wire request_ready, verified_ready, response_valid;
    wire [127:0] response_word;
    wire axil_ready, axil_valid;
    wire [31:0] axil_data;

    legal_engine_core_axi_wrapper dut (
        .aclk(clk), .aresetn(reset_n),
        .s_axis_tvalid(request), .s_axis_tready(request_ready), .s_axis_tdata(request_word),
        .verified_fact_valid(verified_valid), .verified_fact_ready(verified_ready),
        .verified_fact(verified_fact), .m_axis_tvalid(response_valid),
        .m_axis_tready(1'b1), .m_axis_tdata(response_word),
        .s_axil_araddr(5'd0), .s_axil_arvalid(1'b0), .s_axil_arready(axil_ready),
        .s_axil_rdata(axil_data), .s_axil_rvalid(axil_valid), .s_axil_rready(1'b1)
    );

    task automatic submit(input logic [127:0] word, input logic fault_expected);
        @(negedge clk);
        verified_valid = 1'b1;
        request_word = word;
        #1;
        if (!request_ready || !verified_ready) $fatal(1, "AXI verified pair did not handshake");
        @(negedge clk);
        verified_valid = 1'b0;
        @(posedge clk); #1;
        if (!response_valid || response_word[88] !== fault_expected || response_word[127:89] !== 39'd0)
            $fatal(1, "AXI guard result did not match the expected fault state");
        if (fault_expected && response_word[87:0] !== 88'd0)
            $fatal(1, "A disagreeing input returned a verdict");
        if (!fault_expected && (response_word[87:8] !== 80'd102 || response_word[7:0] !== 8'd3))
            $fatal(1, "Verified exempt verdict mismatch");
    endtask

    initial begin
        repeat (3) @(negedge clk);
        reset_n = 1'b1;
        request = 1'b1;
        request_word = {22'd0, 8'hA6, 98'd0};
        repeat (4) begin
            @(posedge clk); #1;
            if (request_ready || response_valid) $fatal(1, "Unverified input entered the core");
        end
        if (!axil_ready || axil_valid || axil_data !== 32'd0)
            $fatal(1, "Unexpected AXI status during idle");
        verified_fact = {1'b1, 32'd0, 64'd0, 1'b1};
        submit({22'd0, 8'hA6, verified_fact}, 1'b0);
        submit({22'd0, 8'hA6, 98'd0}, 1'b1);
        repeat (3) begin
            @(posedge clk); #1;
            if (request_ready || response_valid) $fatal(1, "A consumed verifier word was reused");
        end
        $display("[PASS] AXI guard binds each accepted frame to one verified fact word");
        $finish;
    end
endmodule
