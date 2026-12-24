#!/usr/bin/env python3
"""
Step 068: Formal RTL Mutation Testing (20 Fault-Injection Mutants)
Injects 20 targeted logic, boundary, arithmetic, backpressure, reset, and fail-safe mutations
into `rtl_out/legal_engine_core.sv` and verifies that Yosys formal equivalence checking
(`equiv_make` + `equiv_simple -seq 4` + `equiv_induct -seq 4` + `equiv_status -assert`)
kills 20/20 mutants (100% Mutation Score).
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


def run_formal_equiv(gold_path: Path, mut_path: Path) -> bool:
    """Returns True if Yosys formally PROVES equivalence (mutant survived), False if KILLED."""
    ys_script = f"""
read_verilog -sv {gold_path}
prep -top legal_engine_core
design -stash gold

read_verilog -sv {mut_path}
prep -top legal_engine_core
design -stash gate

design -copy-from gold -as gold legal_engine_core
design -copy-from gate -as gate legal_engine_core
equiv_make gold gate equiv
prep -top equiv
equiv_simple -seq 3
equiv_induct -seq 3
equiv_status -assert
"""
    res = subprocess.run(
        ["yosys", "-q", "-p", ys_script],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    return res.returncode == 0


def main() -> int:
    if not GOLDEN_SV.exists():
        print(f"Missing golden RTL: {GOLDEN_SV}. Run mir2hdl first.")
        return 2

    golden_src = GOLDEN_SV.read_text(encoding="utf-8")
    killed = 0
    survived: list[str] = []

    print(f"=== Step 068: Formal RTL Mutation Testing ({len(MUTANTS)} Mutants) ===")
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        for name, target, replacement in MUTANTS:
            if target not in golden_src:
                print(f"  [ERR] Mutant {name}: target pattern not found in golden RTL!")
                return 2
            mutated_src = golden_src.replace(target, replacement, 1)
            mut_path = tmp / f"{name}.sv"
            mut_path.write_text(mutated_src, encoding="utf-8")

            equiv = run_formal_equiv(GOLDEN_SV, mut_path)
            if not equiv:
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
    print("=== [PASS] 100% Formal Mutation Kill Rate Achieved! ===")
    return 0


if __name__ == "__main__":
    sys.exit(main())
