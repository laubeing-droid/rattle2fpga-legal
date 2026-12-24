# rattle2fpga-legal

**中国成文法规则的硬件级形式化验证与可信计算工程**

[![License: MITNC-1.1](https://img.shields.io/badge/License-MITNC--1.1-blue.svg)](./LICENSE)
[![AnTT Specs: 200/200 Verified](https://img.shields.io/badge/AnTT%20(--no--cache)-200%2F200%20Verified-brightgreen.svg)](./specs_antt/src/Lib.antt)
[![SymbiYosys: 5/5 PASS](https://img.shields.io/badge/SymbiYosys%20(Miter%20%2B%20CT%20%2B%20TMR)-5%2F5%20PASS-brightgreen.svg)](./sim/equiv_check.sby)
[![Verilator Parity: 7/7 Cores](https://img.shields.io/badge/P0--P4%20Verilator%20Parity-7%2F7%20PASS-brightgreen.svg)](./sim/tb_fullstack_parity.sv)
[![Mutation Kill: 100%](https://img.shields.io/badge/RTL%20Mutation%20Kill-20%2F20%20(100%25)-brightgreen.svg)](./tools/mutation_test.py)
[![ECP5 STA: 227.12 MHz](https://img.shields.io/badge/ECP5%20Post--Route%20STA-227.12%20MHz%20PASS-success.svg)](./docs/TCB_Verification_Certificate_Whitepaper.md)

`rattle2fpga-legal` 面向具有确定计算条件的法律规则，探索从数学规格、可验证程序到 FPGA 数字电路的完整技术路径。项目以数学证明贯通法律规则与数字电路，探索法律计算从法条到硬件电路的全链路可信验证，为未来数字法治基础设施奠定硬件级技术基础。

> **硅之运算，法之衡平。**

---

## 一、什么是法律规则的硬件级形式化验证？为什么这件事至关重要？

- **从“软件验证”延伸到“硅片电路”**：以 Lean 4、AnTT、Rattle 为代表的交互式定理证明与契约编程语言，已经证明可以把成文法中的刚性条件、阈值与顺位转译为数学命题并由机器穷尽检验；而 `rattle2fpga-legal` 进一步将证明链条从编译器中间表示（**MIR**）直接降级为周期精确的 **SystemVerilog RTL** 与可烧录 **FPGA 比特流**，确保硬件门级电路在物理时钟周期内与法条数学规约逐比特一致，且彻底消除运行时内存越界、算术溢出、浮点漂移与软件长尾抖动。
- **严格的法学边界克制**：本项目仅面向成文法与合规规范中**具有明确构成要件、数值门槛、法定顺位、期间计算与程序条件**的确定性规则。凡“情节严重”“合理期限”“显失公平”等需要法官结合个案情理衡平裁量的开放条款，一律保留给人类裁判者，**机器绝不越界替法官判案**。
- **四条核心工程铁律（Phase 0 – Phase 4 全栈基线）**：
  1. **零模态隔离**：`3'd0` 永远保留为 `MOD_NONE`（无效/未决），绝不把默认零值、规则冲突或越界坏输入静默坍缩为 `MOD_PERMITTED`（`3'd1`）。
  2. **物理边界显式拒收（`InputGuard`）+ 内部契约窄化**：芯片入口先用全宽 64 位硬件比较器拦截越界脏输入（显式置位 `STATUS_INPUT_REJECTED`），再在守卫后方安全窄化内部数据通路（金额 `64 -> 44 bit`，天数 `64 -> 12 bit`，合计节省 72 位内部通路位宽）。
  3. **证书绑定式降级与双模式分摊守恒**：常数除法必须命中 `cert.rs` 数学不等式核验白名单与 `MirLoweringLemmas.antt` 机器定理；三方比例分摊默认输出严格守恒三元组 `(payouts, dust, surplus)`，仅在法定明文授权（`hamilton_authorized == 1`）时启用并行稳定余数排序网络分配最大余数。
  4. **异构宽算术参考 Miter 与防侧信道/抗辐射形式化证明**：等价验证锚定未优化宽算术黄金参考核 `rtl/golden_miter_ref.sv`；安全验证通过双副本自合成（2-Copy Self-Composition）无界证明控制流握手拍数与机密金额零耦合（Constant-Time Non-Interference），并通过无界 IC3/PDR 证明三模冗余（TMR）单粒子翻转（SEU）100% 自动掩蔽自愈。

---

## 二、这个项目能做什么？

- **覆盖 Phase 0 – Phase 4 全栈法学硬件原语**：
  - **P0 最小闭环基线**：破产费用无溢出减法判定（`petition2_core`，彻底消除 `u64` 加法回卷陷阱）、静态优先 DAG 掩码裁决与 `/20` 96 位乘移位强度削弱（`dag_verdict_core`）、2-bit 证据格与 5-bit `YorumOzeti5` 按位 OR 解释摘要同态通道。
  - **P1 验证型编译器后端（`mir2hdl` v0.4.0）**：`InputGuard` 物理边界拒收 + 内部位宽窄化、Granlund-Montgomery 常数除法证书白名单（`/20` 44b/u64、`/100` 44b）、跨法条 CSE 比较器去重、静态优先环检测与并行 `$onehot0` 多路器、`--fault-tolerant=tmr` 自动三模冗余插桩。
  - **P2 开放结构、举证责任与分摊守恒**：阶段化举证责任推定表 `BurdenRule`（`resolve_burden`）、无溢出银行家舍入（`r` vs `d - r`）、三方比例分摊守恒核（`pro_rata3_hamilton_core`）及 SMT `.vcd` 波形自动反译《法学冲突案例审查报告》（`tools/vcd_to_legal_case.py`）。
  - **P3 双时间轴与有状态违约救济**：双时间轴“从旧兼从轻”（*Lex Mitior*）与单调性守卫参数表（`burden_bitemporal_core`）、保留 `breachedEver` 违约历史不变量的 128-bit BRAM 状态槽状态机（`ctd_slot_fsm`，含同槽连刷 RAW 旁路前递、重传序列号幂等与槽满显式 `STATUS_CAPACITY_EXCEEDED` 拒收）。
  - **P4 复杂金融清算与高可靠微架构**：法定授权并行最大余数网络、霍菲尔德对偶静态对合校验、零堆分配 4×4 有界 3 跳股权穿透与一致行动人合并核（`ownership_penetration4_core`）、快慢双通道 4 槽 ROB 保序提交 + 纪元单拍原子 A/B 热切换 + TMR 自愈顶层（`rob_ab_tmr_top`）。

### 一个端到端真实示例：如何用数学证明消灭 64 位硬件除法器？

在法定违约金与合规核验场景中，对满足管辖权、无豁免但书、金额 $\ge 10{,}000{,}000$ 分且逾期 $> 30$ 日的禁止类交易，需按法定比例计算 **5% 罚金**（即 `amount_cents / 20`）。在单周期组合逻辑中直接综合 64 位除法器 `/ 20` 会导致关键路径崩塌且引发 SMT 求解器爆炸。

项目在 [MirLoweringLemmas.antt](specs_antt/src/MirLoweringLemmas.antt) 中同时机器证明了两套精确乘移位证书：
1. **试点 6 级移位加法核（0 除法器、0 乘法器、0 DSP）**：利用 $5 \times 225{,}179{,}981{,}368{,}525 = 2^{50} + 1$，对全部 $x \le 10^{15}$ 证明：

$$
\left\lfloor \frac{x}{20} \right\rfloor = \left\lfloor \frac{\lfloor x / 4 \rfloor \times 225{,}179{,}981{,}368{,}525}{2^{50}} \right\rfloor
$$

2. **P0–P4 窄化 96 位与全 64 位证书白名单（对齐 `mir2hdl/src/cert.rs`）**：通过 `InputGuard` 将金额收束至 $x < 2^{44}$ 后，利用 $20 \times 14{,}073{,}748{,}835{,}533 = 2^{48} + 4$（`div20_narrow96_exact`）与 $25 \times 11{,}258{,}999{,}068{,}427 = 2^{48} + 19$（`div100_narrow96_exact`），外加覆盖全部 $x < 2^{64}$ 的 128 位证书（`div20_full_u64_exact`），实现零误差强度削弱。

---

## 三、全栈实测验证总账（Verification Scorecard）

| 验证维度 | 核心工具 / 构件 | 实测结果 | 覆盖范围与关键指标 |
| :--- | :--- | :--- | :--- |
| **静态代码红线门禁** | `tools/ci_gates.py` + 独立审计 | **PASS（0 违规）** | 9 份核心文件全检；零 `extern`、零堆分配、零 Parser P-01~P-03、零 `admit`/`sorry`/`axiom`、零 `_native.bv_decide` |
| **AnTT 依赖类型机器证明** | `bash tools/check_antt.sh`（`--no-cache`） | **PASS（200/200 声明）** | 5 模块 / 972 内核项全过，0 拒收、0 洞、0 警告：`FullStackProofs` (103)、`MirLoweringLemmas` (43)、`HdlFsmSemantics` (28)、`LegalClauseModel` (26) |
| **Lean 4 零公理权威规格桥** | `lean_bridge/RattleLegalBridge/FullStackProofs.lean` | **零 `sorry` / 零黑盒公理** | 完整覆盖 `petition2_nat`、`summary_concat`、`hard_block_refinement`、`sum3_floor_exact_dust_bound`、`lex_mitior`、`ctd_cure_preserves_inv`、`hohfeld_involution`、`tmr_bool_single_fault_masked` |
| **编译器与参考核单测** | `mir2hdl` v0.4.0 + `crates/legal_ref_x86` | **PASS（9/9 + 3/3）** | 零外部依赖、`RUSTFLAGS="-D warnings"` 零警告；`--mode dag --tmr` 节省 72 bit 通路位宽并零警告通过 Verilator/Yosys |
| **9 核 RTL Lint 与零锁存器** | `verilator --lint-only -Wall` + `yosys check -assert` | **PASS（9/9 文件，0 警告）** | 全套 `rtl/*.sv` 正常模式与 `-DFORMAL` 零警告、0 Latch、0 Yosys 检查问题 |
| **P0–P4 7 核周期级对账** | `sim/tb_fullstack_parity.sv`（Verilator） | **PASS（7/7 核心全过）** | 覆盖 `petition2`、`dag_verdict`、`burden_bitemporal`、`pro_rata3_hamilton`、`ctd_slot_fsm`、`ownership_penetration4`、`rob_ab_tmr_top` |
| **SymbiYosys 5 任务形式化证明** | `sim/equiv_check.sby`（`smtbmc z3` + `abc pdr`） | **PASS（5/5 任务，rc=0）** | `ct_noninterference` 无界 k-归纳、`tmr_seu` 无界 IC3/PDR（290 FF / 874 子句不变量）、`cover` 7/7 可达探针、`prove` 全 Miter+CT、`bmc` 统一 8 拍 |
| **门级 LEC 与 RTL 变异击杀** | `tools/run_gate_lec.sh` + `tools/mutation_test.py` | **PASS（265/265 + 20/20）** | Yosys 门级 `$equiv` 100% 逻辑等价；20 处 RTL 故障变异测试 100% 击杀 |
| **差分模糊轰炸与 VCD 反译** | `tools/differential_rule_fuzzer.py` + `tools/vcd_to_legal_case.py` | **PASS（125,000 帧 0 偏差）** | 5 大模块各 25,000 帧极端边界对账；实测从 SBY 真实 `.vcd` 波形反译输出《法学案例审查报告》 |
| **Lattice ECP5 真实布局布线 STA** | `yosys synth_ecp5` + `nextpnr-ecp5 --85k` | **全线 > 125 MHz PASS** | `dag_verdict_core`：**227.12 MHz**（354 LUT4 / 227 CCU2C / 65 FF / 9 MULT18X18D）；`rob_ab_tmr_top`：**154.13 MHz**（330 LUT4 / 124 CCU2C / 60 FF / 0 DSP）；试点单核 `K=3`：**152.14 MHz**（339 LUT4 / 356 FF / 0 DSP） |

---

## 四、核心架构与仓库导览

```text
法定成文规则（含明确数值门槛、顺位、期间、举证规则与但书条件）
        │
        ▼
[1] 形式化规格与双重机器证明层 (specs_antt/src/ · lean_bridge/ · contracts/)
    ├── FullStackProofs.antt    # P0-P4 全栈定理：petition2/DAG/摘要/舍入/CTD/分摊/双时间/霍菲尔德/举证/穿透 (103/103)
    ├── MirLoweringLemmas.antt  # InputGuard 窄化、/20 & /100 乘移位证书、任意位宽 TMR SEU 自愈定理 (43/43)
    ├── LegalClauseModel.antt   # 试点道义模态、无矛盾性、阈值边界与 5 分支非空真探针 (26/26)
    ├── HdlFsmSemantics.antt    # 同步 FSM、反压无丢包、K=2 观测等价、ROM/BRAM、Fail-Safe (28/28)
    └── lean_bridge/.../FullStackProofs.lean  # 零 _native.bv_decide、零 sorry 的 Lean 4 权威规格桥
        │
        ▼
[2] Rattle-HW 零堆可综合子集与参考核层 (crates/)
    ├── crates/legal_engine/    # 遵循上游 Bazel 与 .rt 语法（含 P0-P4 全套可综合核，零堆、零 extern）
    └── crates/legal_ref_x86/   # 同语义 x86-64 黄金参考核、宿主机 requires 守卫、奇偶校验与热降级
        │
        ▼
[3] mir2hdl v0.4.0 验证型硬件编译器 (mir2hdl/src/)
    ├── ir.rs / cert.rs         # 非零模态 IR + Granlund-Montgomery 常数除法数学证书白名单
    ├── narrowing.rs / cse_tmr.rs  # 全宽 InputGuard + 内部窄化（省 72 bit）+ 跨法条 CSE + TMR 插桩
    └── dag_resolver.rs / passes.rs / codegen.rs  # 优先环检测、$onehot0 并行多路器、K=1/2/3 流水线与 Miter
        │
        ▼
[4] P0-P4 可综合 SystemVerilog RTL 全家桶 (rtl/)
    ├── legal_pkg.sv / petition2_core.sv / dag_verdict_core.sv
    ├── burden_bitemporal_core.sv / pro_rata3_hamilton_core.sv / ctd_slot_fsm.sv
    └── ownership_penetration4_core.sv / rob_ab_tmr_top.sv / golden_miter_ref.sv
        │
        ▼
[5] 形式化验证、差分轰炸、VCD 反译与开源 FPGA 闭环 (sim/ · tools/ · fpga/)
    ├── sim/miter_full_top.sv & equiv_check.sby  # 5 任务 SBY：Miter + 2-Copy CT + 无界 IC3/PDR TMR SEU + Cover
    ├── sim/tb_fullstack_parity.sv               # 7 核周期级全栈 Verilator 对账测试台
    ├── tools/differential_rule_fuzzer.py        # 125,000 帧 P0-P4 差分规则模糊轰炸器
    ├── tools/vcd_to_legal_case.py               # SMT .vcd 反例波形自动反译《法学案例审查报告》
    └── fpga/                                    # Lattice ECP5 (Yosys + nextpnr-ecp5 + ecppack) STA/比特流 + UltraScale+ XDC
```

核心文档导航：
- **演进架构与证明白皮书**：[P0–P4 深度演进施工文档](docs/deep_dive_engineering_roadmap.md) · [形式化证明证书与 TCB 透明度白皮书](docs/TCB_Verification_Certificate_Whitepaper.md) · [TCB 威胁模型与 Parser 陷阱清单](docs/TCB_Threat_Model_and_Parser_Pitfalls.md)
- **工程手册与实操**：[100 步完整工程执行手册](docs/Rattle_FPGA_100_Steps_Manual.md) · [开发者交接手册与一键验收 Playbook](docs/Developer_Playbook_and_Audit_Trail.md)
- **可审计基线与遥测**：[上游快照锁 `VENDOR_SNAPSHOT.lock`](VENDOR_SNAPSHOT.lock) · [实测遥测 JSON](docs/telemetry_report.json) · [实测遥测 CSV](docs/telemetry_report.csv)

---

## 五、快速复现与一键验收

### 运行环境要求

- **操作系统与架构**：`x86-64 Linux`（推荐支持 `x86-64-v3 / AVX2`）
- **工具链**：Rust（`cargo` / `rustc`）、`verilator`（5.020+）、`yosys`（0.33+）、`symbiyosys (sby)`、`z3`、`nextpnr-ecp5`、`fpga-trellis (ecppack)`，以及从上游快照编译的 `antt`

### 一键验证全链路

```bash
# 1. 克隆仓库并检查 CPU 指令集与工具链
git clone https://github.com/laubeing-droid/rattle2fpga-legal.git
cd rattle2fpga-legal
bash env/verify_avx2_toolchain.sh

# 2. 静态红线门禁（零 extern / Parser P-01~P-03 / 零逃生公理）
python3 tools/ci_gates.py

# 3. AnTT 全量无缓存机器证明（5 模块 / 200/200 声明与定理）
bash tools/check_antt.sh

# 4. 单元测试与 MIR -> RTL 生成（试点 K=2 流水线 + P0-P4 DAG+TMR 模式）
cargo test --release --manifest-path crates/legal_ref_x86/Cargo.toml
RUSTFLAGS="-D warnings" cargo test --release --manifest-path mir2hdl/Cargo.toml
cargo run --release --manifest-path mir2hdl/Cargo.toml -- --stages 2 --out-dir rtl_out
cargo run --release --manifest-path mir2hdl/Cargo.toml -- --mode dag --tmr --out-dir rtl_out/dag_tmr

# 5. P0-P4 7 核全栈 Verilator 周期级对账
verilator --binary -Wall --Mdir sim/obj_dir \
  rtl/legal_pkg.sv rtl/petition2_core.sv rtl/dag_verdict_core.sv \
  rtl/burden_bitemporal_core.sv rtl/pro_rata3_hamilton_core.sv \
  rtl/ctd_slot_fsm.sv rtl/ownership_penetration4_core.sv \
  rtl/rob_ab_tmr_top.sv sim/tb_fullstack_parity.sv --top-module tb_fullstack_parity
./sim/obj_dir/Vtb_fullstack_parity

# 6. SymbiYosys 5 任务形式化验证（Miter / 2-Copy CT 不干扰 / IC3-PDR TMR SEU / Cover）
(cd sim && sby -f equiv_check.sby)
python3 tools/vcd_to_legal_case.py sim/equiv_check_cover/engine_0/trace1.vcd

# 7. 125,000 帧 P0-P4 差分规则 Fuzzer + 门级 LEC + 20 处 RTL 变异测试（100% 击杀）
python3 tools/differential_rule_fuzzer.py
bash tools/run_gate_lec.sh
python3 tools/mutation_test.py

# 8. 试点 4 分片百万帧并行混沌反压对账 + Lattice ECP5 真实 STA 与遥测生成
bash sim/run_parallel_sim.sh 4 250000 2
bash fpga/ecp5_synth_sta.sh 3 125 85k CABGA381
python3 tools/telemetry_report.py
bash tools/test_hot_update.sh
```

---

## 六、可信计算基（TCB）与免责声明

本项目坚持工程诚实原则，**绝不宣称“100% 绝对无 Bug”**，完整可信边界披露如下（详见 [白皮书](docs/TCB_Verification_Certificate_Whitepaper.md)）：

1. **规约意图保真性（Spec Fidelity）**：机器证明只能保证实现与电路严格符合 `.antt` / Lean 4 数学规约，不能自动证明规约穷尽涵盖了全部立法原意；规则建模须结合法学双盲评审、全分支非空真探针、`.vcd` 案例审查书与脱敏流量对账。
2. **工具链与双轨现状**：上游 `anthropics/rattle` 处于 Apache-2.0 Research Preview 状态（官方源码全量自举需 $\ge 32$ GiB RAM）；本仓库已在实机编译 `AnTT` 检查器完成 200/200 无缓存证明，并同步提供零黑盒公理的 Lean 4 规格桥与独立 EDA 求解器（`SymbiYosys`、`Z3`、`Yosys-ABC`、`Verilator`）交叉复核。
3. **物理与外围层兜底**：物理 FPGA 硅片、综合布局布线工具及外围 PCIe/AXI 传输层属于受控 TCB，系统通过全宽物理 `InputGuard`、8-bit 帧奇偶与域上界双重硬件 Fail-Safe、TMR 三模冗余单粒子翻转自愈、上电 BIST 门锁与 x86-64 参考核毫秒级热降级实现纵深防御。
4. **法律免责声明**：本仓库全部代码、形式化模型与技术报告仅用于计算法学研究、形式化验证方法探索与硬件工程教学，**不构成任何具体案件、合规审计、税务申报或司法裁判的正式法律意见**。

---

## 七、许可协议与学术引用

### 许可协议

**MIT + No Capture License (MITNC-1.1)**  
`SPDX-License-Identifier: LicenseRef-MITNC-1.1`（Source-Available License; Not OSI Open Source）

Copyright (c) 2026 laubeing-droid.

本仓库采用 **MIT + No Capture License (MITNC-1.1)** 协议发布。协议第 2 条明确保留针对受排除方（Excluded Parties，包括对通用或基础 AI 模型施加不对称研究限制或不对称 VIP 门控的主体）的全部文本与数据挖掘权利。完整条款请查阅根目录 [`LICENSE`](./LICENSE)。外部工具链及第三方依赖仍遵循各自原许可协议。

### 学术引用

如果本仓库的形式化规约、`mir2hdl` 硬件降级架构或实测验证基准对您的计算法学或硬件形式化验证研究有所帮助，欢迎按以下格式引用（建议同时注明对应 Git Commit 或 Release Tag 便于复现核对）：

**BibTeX**：

```bibtex
@software{rattle2fpga_legal,
  author  = {laubeing-droid},
  title   = {{rattle2fpga-legal}: Hardware-Level Formal Verification and Trusted Computing for Statutory Legal Rules},
  year    = {2026},
  url     = {https://github.com/laubeing-droid/rattle2fpga-legal}
}
```

**GB/T 7714**：

```text
laubeing-droid. rattle2fpga-legal: 中国成文法规则的硬件级形式化验证与可信计算工程[CP/OL]. (2026)[引用日期]. https://github.com/laubeing-droid/rattle2fpga-legal.
```