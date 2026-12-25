#!/usr/bin/env python3
"""Bind the checked policy, emitted hardware and package to their exact inputs."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
SPEC = ROOT / "specs_antt" / "src"


def exact(pattern, text, label):
    hits = re.findall(pattern, text, flags=re.MULTILINE)
    if len(hits) != 1:
        raise ValueError(f"Expected one {label}, found {len(hits)}")
    return hits[0]


def proof_value(source, name):
    return int(exact(rf"^{name} = ([0-9]+)$", source, name))


def validate_rule_projection(policy, mir):
    """Compare the supported AnTT verdict projection with emitted canonical MIR."""
    body = policy.split("eval_verdict_frame f =", 1)[1].split("\n--", 1)[0]
    records = re.findall(
        r"record \{ modality_code = (\d+); clause_id = (\d+); penalty_surcharge_cents = ([^}]+) \}",
        body,
    )
    if len(records) != 5:
        raise ValueError("Unexpected verdict records in the checked policy")
    exempt, prohibited, obligated, permitted, out_of_scope = records

    def fields(row):
        modality, clause, penalty = row
        if penalty not in {"0", "f.amount_cents / 20"}:
            raise ValueError("Unsupported surcharge expression in the checked policy")
        return {
            "modality_code": f"8'd{modality}",
            "clause_id": f"16'd{clause}",
            "penalty_surcharge_cents": "64'd0" if penalty == "0" else "(amount_cents / 64'd20)",
        }

    threshold = f"(amount_cents >= 64'd{mir['threshold_high_amount']})"
    overdue = f"(delay_days > 32'd{mir['max_grace_days']})"
    expected = [
        ("OutOfScope", "(!in_jurisdiction)", out_of_scope),
        ("Exempt", "has_exemption", exempt),
        ("Prohibited", f"({threshold} && {overdue})", prohibited),
        ("Obligated", threshold, obligated),
    ]
    rules = [{"label": label, "condition": condition, "assignments": fields(row)}
             for label, condition, row in expected]
    if mir["rules"] != rules or mir["default_outputs"] != fields(permitted):
        raise ValueError("Emitted MIR rule projection differs from the checked verdict")


def validate_arithmetic_bridge(generated):
    """Only admit the exact machine-checked width, multiplier and divisor."""
    lemmas = (SPEC / "MirLoweringLemmas.antt").read_text(encoding="utf-8")
    dag = (ROOT / "rtl/dag_verdict_core.sv").read_text(encoding="utf-8")
    miter = (ROOT / "sim/miter_full_top.sv").read_text(encoding="utf-8")
    core = (generated / "legal_engine_core.sv").read_text(encoding="utf-8")
    ref = (generated / "legal_engine_core_ref_comb.sv").read_text(encoding="utf-8")
    mir = json.loads((generated / "verified_legal_engine.mir.json").read_text(encoding="utf-8"))
    policy = (SPEC / "LegalClauseModel.antt").read_text(encoding="utf-8")

    checked_source = (ROOT / "crates/legal_engine/src/lib.rt").read_text(encoding="utf-8")
    independent_host = (ROOT / "crates/legal_ref_x86/src/lib.rs").read_text(encoding="utf-8")
    for name in ("threshold_high_amount", "max_grace_days", "max_safe_amount"):
        if mir[name] != proof_value(policy, name.upper()):
            raise ValueError(f"MIR {name} differs from the checked policy")
        for text, language in ((checked_source, "Rattle"), (independent_host, "x86 reference")):
            value = exact(rf"^pub const {name.upper()}: u(?:32|64)\s*=\s*([0-9_]+);$", text, language)
            if int(value.replace("_", "")) != mir[name]:
                raise ValueError(f"{language} {name} differs from the checked policy")
    if mir["spec_version_tag"] != "spec-v1.0-frozen":
        raise ValueError("Only the frozen policy qualifies for a release binding")
    validate_rule_projection(policy, mir)
    pilot_limit = proof_value(policy, "MAX_SAFE_AMOUNT")
    pilot_post = proof_value(lemmas, "DIV20_SHIFT_POW2")
    if pilot_limit >= 2**50 or pilot_post != 2**50:
        raise ValueError("Pilot dividend width or shift differs from the proof")
    # The specialized shift-add network implements its proved multiplier as a
    # fixed product of small factors, independently of the diagnostic constant.
    if proof_value(lemmas, "DIV20_MAGIC") != 3 * 17 * 257 * (65537 * 65536 + 1) * 4 + 1:
        raise ValueError("Pilot shift-add topology differs from DIV20_MAGIC")
    exact(r"^    wire \[47:0\] q48    = amount_cents\[49:2\];$", core, "pilot narrowing")
    if "[95:50]" not in core or "[95:50]" not in ref:
        raise ValueError("Pilot RTL changed the proved slice")

    width = proof_value(lemmas, "POW2_44")
    shift = proof_value(lemmas, "POW2_48")
    magic = proof_value(lemmas, "DIV20_MAGIC_48")
    modulus = proof_value(lemmas, "POW2_96")
    dag_magic = int(exact(r"amount_cents_narrow\} \* 96'h([0-9A-Fa-f_]+)", dag, "DAG multiplier").replace("_", ""), 16)
    miter_magic = int(exact(r"s_amt_a\[43:0\]\} \* 96'h([0-9A-Fa-f_]+)", miter, "miter multiplier").replace("_", ""), 16)
    domain = int(exact(r"if \(s_amt_a <= 64'd([0-9_]+)\) begin", miter, "miter domain").replace("_", ""))
    if (width, shift, modulus) != (2**44, 2**48, 2**96) or magic != dag_magic or magic != miter_magic or domain >= width:
        raise ValueError("DAG proof bridge differs from the checked certificate")
    exact(r"div20_prod96\[95:48\]", dag, "DAG quotient slice")
    exact(r"cert_div20_prod96\[95:48\]", miter, "miter quotient slice")
    exact(r"cert_div20_ref\s*=\s*s_amt_a / 64'd20;", miter, "wide reference divisor")
    if not re.search(r"div20_narrow96_exact\s*:\s*\(x : ℕ\) → x < POW2_44 → "
                     r"\(x \* DIV20_MAGIC_48\) / POW2_48 ≡ x / 20", lemmas):
        raise ValueError("The arithmetic theorem has changed")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--generated", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--bitstream", type=Path)
    args = parser.parse_args()
    validate_arithmetic_bridge(args.generated)
    proof = subprocess.run(
        ["bash", str(ROOT / "tools/check_antt.sh")], check=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    print(proof.stdout, end="")
    if not re.search(r"library checked together:.*0 not,", proof.stdout):
        raise ValueError("AnTT did not report a complete library check")
    groups = {
        "specification": [*SPEC.glob("*.antt"), ROOT / "specs_antt/antt-project.json"],
        "source_contract": [*ROOT.glob("contracts/*.*"), *ROOT.glob("crates/legal_engine/src/*.rt")],
        "generator": [*ROOT.glob("mir2hdl/src/*.rs"), *ROOT.glob("mir2hdl/templates/*.sv"),
                      ROOT / "mir2hdl/Cargo.toml", ROOT / "mir2hdl/Cargo.lock",
                      ROOT / "VENDOR_SNAPSHOT.lock", Path(__file__).resolve()],
        "verification": [*ROOT.glob("sim/*.sby"), *ROOT.glob("sim/miter*.sv")],
        "reference": [*ROOT.glob("crates/legal_ref_x86/src/*.rs"), ROOT / "rtl/golden_miter_ref.sv"],
        "generated": [p for p in args.generated.iterdir() if p.is_file() and p.suffix in {".sv", ".sby", ".json"} and p.resolve() != args.output.resolve()],
        "fullstack_rtl": list(ROOT.glob("rtl/*.sv")),
    }
    if args.bitstream:
        groups["bitstream"] = [args.bitstream]
    payload = {
        "schema": "rattle2fpga-release-binding-v1",
        "proof": "AnTT --no-cache",
        "sha256": {
            role: {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(paths)}
            for role, paths in groups.items()
        },
    }
    # The manifest binds the actual artifacts; deployment approval is external.
    args.output.write_text(json.dumps(payload, sort_keys=True, indent=2) + "\n", encoding="utf-8")
    print(f"[PASS] Checked certificate and artifact binding: {args.output}")


if __name__ == "__main__":
    main()
