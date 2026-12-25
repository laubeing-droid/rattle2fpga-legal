#!/usr/bin/env python3
"""
Step 068: Formal RTL Mutation Testing (20 Fault-Injection Mutants)
Elaborates each mutant with Yosys and requires a differential simulation witness.
Any tool failure aborts the run.
"""
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
GOLDEN_SV = ROOT / "rtl_out" / "legal_engine_core.sv"

MUTANTS: list[tuple[str, str, str]] = [
    ("M01_off_by_one_amount_prohibited", "(amount_cents >= 64'd10000000) && (delay_days > 32'd30)", "(amount_cents > 64'd10000000) && (delay_days > 32'd30)"),
    ("M02_off_by_one_delay_prohibited", "(delay_days > 32'd30)", "(delay_days >= 32'd30)"),
    ("M03_off_by_one_amount_obligated", "end else if ((amount_cents >= 64'd10000000))", "end else if ((amount_cents > 64'd10000000))"),
    ("M04_invert_jurisdiction", "if ((!in_jurisdiction))", "if ((in_jurisdiction))"),
    ("M05_drop_exemption_proviso", "end else if (has_exemption)", "end else if (1'b0)"),
    ("M06_corrupt_out_of_scope_code", "comb_modality = 8'd4;", "comb_modality = 8'd0;"),
    ("M07_corrupt_exempt_code", "comb_modality = 8'd3;", "comb_modality = 8'd1;"),
    ("M08_corrupt_prohibited_code", "comb_modality = 8'd2;", "comb_modality = 8'd1;"),
    ("M09_corrupt_obligated_code", "comb_modality = 8'd1;", "comb_modality = 8'd0;"),
    ("M10_corrupt_clause_205", "comb_clause_id = 16'd205;", "comb_clause_id = 16'd206;"),
    ("M11_corrupt_clause_201", "comb_clause_id = 16'd201;", "comb_clause_id = 16'd200;"),
    ("M12_corrupt_clause_102", "comb_clause_id = 16'd102;", "comb_clause_id = 16'd103;"),
    ("M13_disable_surcharge_flag", "comb_need_surcharge = 1'b1;", "comb_need_surcharge = 1'b0;"),
    ("M14_corrupt_shift_add_a1", "wire [49:0] comb_a1 = {1'b0, q48, 1'b0} + {2'd0, q48};", "wire [49:0] comb_a1 = {1'b0, q48, 1'b0} + 50'd1;"),
    ("M15_corrupt_shift_add_shift", "s1_prod96[95:50]", "s1_prod96[94:49]"),
    ("M16_corrupt_parity_magic", "8'hA5;", "8'hA4;"),
    ("M17_drop_domain_upper_guard", "|| (amount_cents > MAX_SAFE_AMOUNT)", "|| 1'b0"),
    ("M18_drop_backpressure_stall", "end else if (!stall) begin", "end else if (1'b1) begin"),
    ("M19_drop_failsafe_out_valid_mask", "out_valid               <= s0_valid && !s0_fault;", "out_valid               <= s0_valid;"),
    ("M20_corrupt_reset_valid", "out_valid               <= 1'b0;", "out_valid               <= 1'b1;"),
]


BENCH = r'''
module mutation_tb;
  reg clk = 0;
  always #5 clk = !clk;
  reg rst = 1, in_valid = 0, out_ready = 1, jurisdiction = 0, exemption = 0;
  reg [63:0] amount = 0;
  reg [31:0] delay_days = 0;
  reg [7:0] parity = 0;
  wire [90:0] reference, candidate;
  gold_core gold(clk, rst, in_valid, reference[90], jurisdiction, amount, delay_days,
                 exemption, parity, reference[89], out_ready, reference[88],
                 reference[87:80], reference[79:64], reference[63:0]);
  candidate_core mutant(clk, rst, in_valid, candidate[90], jurisdiction, amount, delay_days,
                        exemption, parity, candidate[89], out_ready, candidate[88],
                        candidate[87:80], candidate[79:64], candidate[63:0]);

  integer cycle;
  integer byte_index;
  reg [63:0] random_word = 64'hcaf2341bbeae0295;
  initial begin
    for (cycle = 0; cycle < 512; cycle = cycle + 1) begin
      @(negedge clk);
      rst = cycle == 0 || cycle == 63;
      in_valid = cycle % 8 != 7;
      out_ready = cycle % 5 != 0;
      jurisdiction = cycle % 4 != 0;
      exemption = cycle % 4 == 1;
      random_word = random_word ^ (random_word << 13);
      random_word = random_word ^ (random_word >> 7);
      random_word = random_word ^ (random_word << 17);
      case ((cycle / 4) % 6)
        0: amount = 64'd10000000;
        1: amount = 64'd9999999;
        2: amount = 64'd10000001;
        3: amount = 64'd1000000000000001;
        4: amount = 64'd0;
        default: amount = random_word % 64'd1000000000000001;
      endcase
      delay_days = (cycle / 24) % 2 == 0 ? 32'd31 : 32'd30;
      parity = {6'd0, exemption, jurisdiction} ^ 8'hA5;
      for (byte_index = 0; byte_index < 8; byte_index = byte_index + 1)
        parity = parity ^ amount[byte_index * 8 +: 8];
      for (byte_index = 0; byte_index < 4; byte_index = byte_index + 1)
        parity = parity ^ delay_days[byte_index * 8 +: 8];
      if (cycle % 13 == 9) parity = parity ^ 8'd1;
      @(posedge clk); #1;
      if (reference !== candidate) begin
        if ((^reference === 1'bx) || (^candidate === 1'bx))
          $fatal(1, "Unknown output during mutation test");
        $display("MUTATION_RESULT MISMATCH %0d", cycle);
        $finish;
      end
    end
    $display("MUTATION_RESULT MATCH");
    $finish;
  end
endmodule
'''


def run_checked(command, tmp):
    result = subprocess.run(command, cwd=tmp, capture_output=True, text=True, timeout=120)
    if result.returncode:
        raise RuntimeError(f"Tool {command[0]} failed:\n{result.stdout}\n{result.stderr}")
    return result.stdout


def has_counterexample(tmp: Path, gold: Path, gate: Path) -> bool:
    run_checked(["yosys", "-Q", "-T", "-p",
                 f"read_verilog -sv -noautowire {gate.name}; hierarchy -check -top candidate_core; proc; check -assert"], tmp)
    run_checked(["iverilog", "-g2012", "-s", "mutation_tb", "-o", "mutation_tb",
                 gold.name, gate.name, "bench.sv"], tmp)
    output = run_checked(["vvp", "mutation_tb"], tmp)
    lines = [line for line in output.splitlines() if line.startswith("MUTATION_RESULT ")]
    if lines == ["MUTATION_RESULT MATCH"]:
        return False
    if len(lines) == 1 and lines[0].removeprefix("MUTATION_RESULT MISMATCH ").isdigit():
        return True
    raise RuntimeError(f"Missing or inconsistent simulation result for {gate.name}:\n{output}")


def main() -> int:
    if not GOLDEN_SV.exists():
        print(f"Missing golden RTL: {GOLDEN_SV}. Run mir2hdl first.")
        return 2

    golden_src = GOLDEN_SV.read_text(encoding="utf-8")
    killed = 0
    survived: list[str] = []

    print(f"=== Step 068: RTL Mutation Counterexamples ({len(MUTANTS)} Mutants) ===")
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        gold = tmp / "gold.sv"
        gold.write_text(golden_src.replace("module legal_engine_core (", "module gold_core (", 1), encoding="utf-8")
        (tmp / "bench.sv").write_text(BENCH, encoding="utf-8")
        control = tmp / "control.sv"
        control.write_text(golden_src.replace("module legal_engine_core (", "module candidate_core (", 1), encoding="utf-8")
        if has_counterexample(tmp, gold, control):
            raise RuntimeError("The unmodified control disagrees with itself")
        for name, target, replacement in MUTANTS:
            if target not in golden_src:
                print(f"  [ERR] Mutant {name}: target pattern not found in golden RTL!")
                return 2
            mutated_src = golden_src.replace(target, replacement, 1)
            mut_path = tmp / f"{name}.sv"
            mut_path.write_text(mutated_src.replace("module legal_engine_core (", "module candidate_core (", 1), encoding="utf-8")

            if has_counterexample(tmp, gold, mut_path):
                killed += 1
                print(f"  [KILLED]   {name}")
            else:
                survived.append(name)
                print(f"  [SURVIVED] {name}")

    score = 100.0 * killed / len(MUTANTS)
    print(f"=== Mutation Score: {killed}/{len(MUTANTS)} ({score:.1f}%) ===")
    if survived:
        print("FAILED: Surviving mutants:", ", ".join(survived))
        return 1
    print("=== [PASS] All mutants produced a checked simulation mismatch! ===")
    return 0


if __name__ == "__main__":
    sys.exit(main())
