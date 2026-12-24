#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MITNC-1.1
"""Module V2: Counterexample VCD Waveform -> Human-Readable Legal Case Brief Lifter."""

import re
import sys
from pathlib import Path

STATUS_MAP = {
    0: "STATUS_NO_RULE (无适用法条)",
    1: "STATUS_UNIQUE (唯一有效裁决)",
    2: "STATUS_CONFLICT (规范优先环冲突或正反证据冲突)",
    3: "STATUS_PENDING_REVIEW (开放结构裁量或关键要件缺证挂起)",
    4: "STATUS_INPUT_REJECTED (物理总线越界被 InputGuard 显式拦截)",
    5: "STATUS_CAPACITY_EXCEEDED (并发义务状态槽耗尽拒收)",
}

MOD_MAP = {
    0: "MOD_NONE (未决/零态保护)",
    1: "MOD_PERMITTED (允许)",
    2: "MOD_OBLIGATED (附随缴纳/披露义务)",
    3: "MOD_PROHIBITED (禁止)",
    4: "MOD_EXEMPT (法定但书豁免)",
    5: "MOD_OUT_OF_SCOPE (管辖域外)",
}

EV_MAP = {
    0: "缺证(Neither)",
    1: "支持(TrueOnly)",
    2: "反驳(FalseOnly)",
    3: "证据冲突(Both)",
}

_PREFERRED_SCOPES = (
    "miter_full_top.u_dag_a.",
    "tb_fullstack_parity.u_dag.",
    "miter_full_top.",
)


def _lookup(vals: dict[str, int], candidates: list[str], default: int = 0) -> int:
    # 1. Prefer canonical DAG DUT scopes over sibling modules (e.g. u_rob_faulty)
    for prefix in _PREFERRED_SCOPES:
        for key in candidates:
            full = prefix + key
            if full in vals:
                return vals[full]
    for key in candidates:
        for k, v in vals.items():
            if k.endswith(".u_dag_a." + key) or k.endswith(".u_dag." + key):
                return v
    # 2. Exact flat match (e.g., flat synthetic VCD)
    for key in candidates:
        if key in vals:
            return vals[key]
    # 3. Any scoped suffix fallback
    for key in candidates:
        suffix = "." + key
        for k, v in vals.items():
            if k.endswith(suffix):
                return v
    return default


def parse_last_vcd_frame(vcd_text: str) -> dict[str, int]:
    """Parse a VCD waveform (flat or hierarchical) and extract the active verdict frame."""
    scope_stack: list[str] = []
    id_to_names: dict[str, list[str]] = {}
    current: dict[str, int] = {}
    frames: list[tuple[int | None, dict[str, int]]] = []
    cur_time: int | None = None
    seen_values = False

    def flush_frame() -> None:
        if seen_values:
            frames.append((cur_time, dict(current)))

    for raw_line in vcd_text.splitlines():
        line = raw_line.strip()
        if not line:
            continue

        m_scope = re.match(r"^\$scope\s+\S+\s+(\S+)\s+\$end", line)
        if m_scope:
            scope_stack.append(m_scope.group(1))
            continue
        if line.startswith("$upscope"):
            if scope_stack:
                scope_stack.pop()
            continue

        m_var = re.match(r"^\$var\s+\S+\s+\d+\s+(\S+)\s+(\S+)", line)
        if m_var:
            sym, name = m_var.group(1), m_var.group(2)
            clean_name = name.split("[", 1)[0]
            names = id_to_names.setdefault(sym, [])
            if scope_stack:
                full_name = ".".join(scope_stack + [clean_name])
                if full_name not in names:
                    names.append(full_name)
            if clean_name not in names:
                names.append(clean_name)
            continue

        if line.startswith("#") and line[1:].isdigit():
            flush_frame()
            cur_time = int(line[1:])
            continue

        if line.startswith("$"):
            continue

        if line.startswith(("b", "B")):
            parts = line[1:].split()
            if len(parts) == 2 and parts[1] in id_to_names:
                raw_bits = parts[0].lower().replace("x", "0").replace("z", "0")
                if raw_bits and all(c in "01" for c in raw_bits):
                    val = int(raw_bits, 2)
                    for nm in id_to_names[parts[1]]:
                        current[nm] = val
                    seen_values = True
        elif len(line) >= 2 and line[0] in "01xXzZ" and line[1:] in id_to_names:
            val = 1 if line[0] == "1" else 0
            for nm in id_to_names[line[1:]]:
                current[nm] = val
            seen_values = True

    flush_frame()
    if not frames:
        return {}

    # Pick the last frame where the verdict output is active (non-zero status),
    # pairing registered outputs with the immediately preceding input cycle when present.
    chosen_idx = len(frames) - 1
    for i in range(len(frames) - 1, -1, -1):
        st = _lookup(frames[i][1], ["m_status", "dag_st_a", "dag_st"])
        if st != 0:
            chosen_idx = i
            break

    ts, chosen = frames[chosen_idx]
    merged = dict(chosen)
    if chosen_idx > 0 and len(frames) > 1:
        # In 1-cycle registered pipelines (like sby traces), inputs driving step t were sampled at step t-1.
        prev = frames[chosen_idx - 1][1]
        for sig in ("s_amount_cents", "s_amt_a", "s_delay_days", "s_delay_a",
                    "s_ev_jurisdiction", "s_ev_j_a", "s_ev_exemption", "s_ev_e_a"):
            for k, v in prev.items():
                if k == sig or k.endswith("." + sig):
                    merged[k] = v

    if ts is not None:
        merged["__vcd_timestamp__"] = ts
    return merged


def render_legal_brief(vals: dict[str, int]) -> str:
    amt = _lookup(vals, ["s_amount_cents", "s_amt_a", "dag_amt"])
    delay = _lookup(vals, ["s_delay_days", "s_delay_a", "dag_delay"])
    ev_j = _lookup(vals, ["s_ev_jurisdiction", "s_ev_j_a", "dag_ev_j"])
    ev_e = _lookup(vals, ["s_ev_exemption", "s_ev_e_a", "dag_ev_e"])
    status = _lookup(vals, ["m_status", "dag_st_a", "dag_st"])
    mod = _lookup(vals, ["m_modality", "dag_mod_a", "dag_mod"])
    clause = _lookup(vals, ["m_clause_id", "dag_cid_a", "dag_cid"])
    surcharge = _lookup(vals, ["m_surcharge_cents", "dag_sur_a", "dag_sur"])
    sum5 = _lookup(vals, ["m_summary5", "dag_sum_a", "dag_sum"])
    ts = vals.get("__vcd_timestamp__")

    flags = []
    if sum5 & 0x01:
        flags.append("合规路径命中")
    if sum5 & 0x02:
        flags.append("禁止/附加费触发")
    if sum5 & 0x04:
        flags.append("开放结构人工裁量")
    if sum5 & 0x08:
        flags.append("关键事实缺失")
    if sum5 & 0x10:
        flags.append("规范/证据/边界冲突")

    ts_line = f"- **采样仿真时刻**：`#{ts}`\n" if ts is not None else ""
    return f"""# 形式化验证反例 / 波形还原《法学案例审查报告》

{ts_line}- **管辖权证据态**：`{EV_MAP.get(ev_j, str(ev_j))}` | **但书豁免证据态**：`{EV_MAP.get(ev_e, str(ev_e))}`
- **标的金额**：`{amt / 100:,.2f} 元` (`{amt}` 分) | **履行逾期天数**：`{delay} 天`
- **硬件裁决状态**：`{STATUS_MAP.get(status, str(status))}`
- **道义模态结论**：`{MOD_MAP.get(mod, str(mod))}`（援引条款号：`Clause #{clause}`）
- **核定附加金**：`{surcharge / 100:,.2f} 元` (`{surcharge}` 分)
- **5位 YorumOzeti5 解释摘要** (`0b{sum5:05b}`)：{", ".join(flags) if flags else "无"}
"""


def main(argv: list[str]) -> int:
    if len(argv) > 1:
        data = parse_last_vcd_frame(Path(argv[1]).read_text(encoding="utf-8"))
    else:
        # Built-in self-test synthetic VCD snapshot
        sample_vcd = """
        $var wire 2 ! s_ev_jurisdiction $end
        $var wire 2 " s_ev_exemption $end
        $var wire 64 # s_amount_cents $end
        $var wire 64 $ s_delay_days $end
        $var wire 3 % m_status $end
        $var wire 3 & m_modality $end
        $var wire 16 ' m_clause_id $end
        $var wire 64 ( m_surcharge_cents $end
        $var wire 5 ) m_summary5 $end
        #10
        b01 !
        b10 "
        b1011111010111100001000000 #
        b1111 $
        b001 %
        b010 &
        b11001100 '
        b100110001001011010000 (
        b00011 )
        """
        data = parse_last_vcd_frame(sample_vcd)
    print(render_legal_brief(data))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
