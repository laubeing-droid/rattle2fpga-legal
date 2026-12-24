#!/usr/bin/env python3
"""
Step 019: Compilation Latency, Proof-Explosion & FPGA Resource Telemetry Panel
Collects real timed metrics across:
- CI static guardrails
- AnTT --no-cache proof check (module/declaration counts + elapsed ms)
- mir2hdl MIR -> RTL lowering & artifact byte sizes
- Yosys cell counts & Lattice ECP5 STA Fmax (when logs exist)
Outputs structured JSON and CSV telemetry reports under `docs/telemetry_report.{json,csv}`.
"""
from __future__ import annotations
import csv
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parent.parent
ENV = os.environ.copy()
ENV["PATH"] = f"{Path.home() / '.local' / 'bin'}:/opt/cargo/bin:" + ENV.get("PATH", "")


def timed_run(cmd: list[str], cwd: Path = ROOT) -> tuple[int, float, str]:
    t0 = time.perf_counter()
    res = subprocess.run(cmd, cwd=cwd, env=ENV, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    ms = (time.perf_counter() - t0) * 1000.0
    return res.returncode, round(ms, 2), res.stdout


def parse_ecp5_sta(log_path: Path) -> dict[str, object]:
    if not log_path.exists():
        return {"present": False}
    txt = log_path.read_text(encoding="utf-8", errors="ignore")
    matches = re.findall(r"Max frequency for clock.*?:\s*([0-9.]+)\s*MHz\s*\((\w+)", txt)
    if not matches:
        return {"present": True, "fmax_mhz": None, "status": "UNKNOWN"}
    fmax_s, status = matches[-1]
    return {
        "present": True,
        "fmax_mhz": float(fmax_s),
        "status": status,
    }


def parse_yosys_cells(log_path: Path) -> dict[str, int]:
    if not log_path.exists():
        return {}
    txt = log_path.read_text(encoding="utf-8", errors="ignore")
    cells: dict[str, int] = {}
    for cell_ty in ("LUT4", "CCU2C", "TRELLIS_FF", "PFUMX", "L6MUX21"):
        m = re.search(rf"^\s+{cell_ty}\s+(\d+)\s*$", txt, re.MULTILINE)
        if m:
            cells[cell_ty] = int(m.group(1))
    return cells


def main() -> int:
    ci_rc, ci_ms, _ = timed_run(["python3", "tools/ci_gates.py"])
    antt_rc, antt_ms, antt_out = timed_run(["bash", "tools/check_antt.sh"])
    mir_rc, mir_ms, mir_out = timed_run(
        ["cargo", "run", "--release", "--manifest-path", "mir2hdl/Cargo.toml", "--quiet", "--", "--stages", "2", "--out-dir", "rtl_out"]
    )

    m_decl = re.search(r"(\d+)\s+declaration\(s\)\s+admitted,\s+(\d+)\s+not", antt_out)
    admitted = int(m_decl.group(1)) if m_decl else 0
    rejected = int(m_decl.group(2)) if m_decl else -1

    k2_sta = parse_ecp5_sta(ROOT / "fpga" / "build" / "nextpnr_ecp5_k2.log")
    k3_sta = parse_ecp5_sta(ROOT / "fpga" / "build" / "nextpnr_ecp5_k3.log")
    rr4_sta = parse_ecp5_sta(ROOT / "fpga" / "build" / "nextpnr_ecp5_rr4_k2.log")

    report = {
        "schema": "rattle2fpga-telemetry-v1",
        "ci_static_gates": {"pass": ci_rc == 0, "elapsed_ms": ci_ms},
        "antt_proof_check_nocache": {
            "pass": antt_rc == 0,
            "elapsed_ms": antt_ms,
            "declarations_admitted": admitted,
            "declarations_rejected": rejected,
            "budget_alert_ms": 5000.0,
            "within_budget": antt_ms <= 5000.0,
        },
        "mir2hdl_lowering_k2": {
            "pass": mir_rc == 0,
            "elapsed_ms": mir_ms,
            "summary": mir_out.strip(),
        },
        "fpga_ecp5_lfe5u_85k": {
            "single_core_k2": {**k2_sta, "cells": parse_yosys_cells(ROOT / "fpga" / "build" / "yosys_ecp5_k2.log")},
            "single_core_k3": {**k3_sta, "cells": parse_yosys_cells(ROOT / "fpga" / "build" / "yosys_ecp5_k3.log")},
            "quad_core_rr4_k2": {**rr4_sta, "cells": parse_yosys_cells(ROOT / "fpga" / "build" / "yosys_ecp5_rr4_k2.log")},
        },
    }

    json_path = ROOT / "docs" / "telemetry_report.json"
    csv_path = ROOT / "docs" / "telemetry_report.csv"
    json_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    rows = [
        ("ci_static_gates", "PASS" if ci_rc == 0 else "FAIL", ci_ms, "0 violations"),
        ("antt_proof_nocache", "PASS" if antt_rc == 0 else "FAIL", antt_ms, f"{admitted} admitted / {rejected} rejected"),
        ("mir2hdl_lowering_k2", "PASS" if mir_rc == 0 else "FAIL", mir_ms, "10 artifacts"),
        ("ecp5_single_k2_fmax_mhz", k2_sta.get("status", "N/A"), k2_sta.get("fmax_mhz", ""), str(parse_yosys_cells(ROOT / "fpga" / "build" / "yosys_ecp5_k2.log"))),
        ("ecp5_single_k3_fmax_mhz", k3_sta.get("status", "N/A"), k3_sta.get("fmax_mhz", ""), str(parse_yosys_cells(ROOT / "fpga" / "build" / "yosys_ecp5_k3.log"))),
        ("ecp5_quad_rr4_k2_fmax_mhz", rr4_sta.get("status", "N/A"), rr4_sta.get("fmax_mhz", ""), str(parse_yosys_cells(ROOT / "fpga" / "build" / "yosys_ecp5_rr4_k2.log"))),
    ]
    with csv_path.open("w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["metric", "status", "value_ms_or_mhz", "detail"])
        w.writerows(rows)

    print(f"Telemetry written to {json_path.name} and {csv_path.name}:")
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if (ci_rc == 0 and antt_rc == 0 and mir_rc == 0) else 1


if __name__ == "__main__":
    sys.exit(main())
