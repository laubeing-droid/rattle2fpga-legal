# Xilinx UltraScale+ Physical Timing Constraints Template (Step 081)
# Target: xcu250-figd2104-2L-e / xcu280-fsvh2892-2L-e @ 250 MHz (4.000 ns period)

create_clock -period 4.000 -name sys_clk [get_ports clk]

# Synchronous reset and AXI4-Stream I/O timing budgets
set_input_delay  -clock [get_clocks sys_clk] -max 1.200 [get_ports {rst in_valid in_jurisdiction amount_cents[*] delay_days[*] has_exemption in_parity8[*] out_ready}]
set_input_delay  -clock [get_clocks sys_clk] -min 0.200 [get_ports {rst in_valid in_jurisdiction amount_cents[*] delay_days[*] has_exemption in_parity8[*] out_ready}]

set_output_delay -clock [get_clocks sys_clk] -max 1.200 [get_ports {in_ready out_valid hw_fault_out modality_code[*] clause_id[*] penalty_surcharge_cents[*]}]
set_output_delay -clock [get_clocks sys_clk] -min 0.100 [get_ports {in_ready out_valid hw_fault_out modality_code[*] clause_id[*] penalty_surcharge_cents[*]}]

# Disable unsafe retiming across formal equivalence boundaries (Step 082)
set_property DONT_TOUCH true [get_cells -hier -filter {NAME =~ *u_core*}]
