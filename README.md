# rattle2fpga-legal

**中国成文法规则的硬件级形式化验证与可信计算工程**

[![License: MITNC-1.1](https://img.shields.io/badge/License-MITNC--1.1-blue.svg)](./LICENSE)
[![AnTT Specs: 67/67 Verified](https://img.shields.io/badge/AnTT%20(--no--cache)-67%2F67%20Verified-brightgreen.svg)](./specs_antt/src/Lib.antt)
[![Formal Miter & LEC: PASS](https://img.shields.io/badge/SymbiYosys%20%2B%20Yosys%20LEC-PASS%20(265%2F265)-brightgreen.svg)](./docs/TCB_Verification_Certificate_Whitepaper.md)
[![Mutation Kill: 100%](https://img.shields.io/badge/RTL%20Mutation%20Kill-20%2F20%20(100%25)-brightgreen.svg)](./tools/mutation_test.py)
[![ECP5 STA: 152.14 MHz](https://img.shields.io/badge/ECP5%20Post--Route%20STA-152.14%20MHz%20PASS-success.svg)](./docs/telemetry_report.json)

`rattle2fpga-legal` 面向具有确定计算条件的法律规则，探索从数学规格、可验证程序到 FPGA 数字电路的完整技术路径。项目以数学证明贯通法律规则与数字电路，探索法律计算从法条到硬件电路的全链路可信验证，为未来数字法治基础设施奠定硬件级技术基础。

> **硅之运算，法之衡平。**

当前进展一览（明细见 [《形式化证明证书与 TCB 透明度白皮书》](docs/TCB_Verification_Certificate_Whitepaper.md) 与 [实测遥测报告](docs/telemetry_report.json)）：

| 核心维度 | 当前进度 | 实机验证指标与说明 |
| :--- | :--- | :--- |
| **AnTT 依赖类型黄金规约与硬件语义** | `██████████` **100%** | 4 个核心模块、**67 / 67 项声明与定理**通过上游编译版 `AnTT --no-cache` 全量校验（0 拒收、0 悬空洞、0 警告，耗时 **1.73s**），涵盖道义逻辑无矛盾性、5 分支非空真可达性、`hw_div20` 6 级移位加法精确等价、同步 FSM、ROM/BRAM 读写延迟与 Fail-Safe 定理 |
| **MIR -> RTL 降级与形式化等价证明** | `██████████` **100%** | `mir2hdl` 多 Pass 编译器 10 项负向可综合门禁全拦截；输出 **0 除法器、0 乘法器、0 DSP、0 Latch**、Verilator `-Wall` 0 警告 RTL；`SymbiYosys (abc bmc3)` Miter 证明 **PASS**；`Yosys equiv_induct` 门级 LEC **265 / 265** 等价；**20 / 20（100%）** RTL 变异测试全部击杀 |
| **多核双栈对账与硬件自检** | `██████████` **100%** | 4 分片并行 Verilator 完成 **1,000,352 帧**（含 658,576 拍混沌反压、1,509/1,509 注入硬件故障全拦截）对账 **0 Mismatch**；5 分支覆盖率 100%；Power-On BIST 上电自检通过；4 核轮询保序阵列 **1,000 / 1,000 帧**严格 FIFO 保序通过 |
| **开源 FPGA 真实综合、STA 与比特流** | `██████████` **100%** | Lattice ECP5（`LFE5U-85k`）布线后实测：单核 `K=2` 达 **127.44 MHz**（326 LUT4 / 175 FF），自动流水线 `K=3` 达 **152.14 MHz**（1.52 亿次/秒，单线程 Xeon x86-64 的 **3.69×**，延迟 **19.7 ns**）；4 核阵列达 **125.28 MHz**（4,369 LUT4 / 704 FF）；已生成真实确定性比特流及 Xilinx UltraScale+ 250 MHz XDC 约束 |
| **100 步全链路工程落地** | `████████░░` **80 / 100** | 80 步已实机全绿闭环、12 步采用双轨/待 32 GiB 节点或流程签署、8 步为物理 FPGA 板卡烤机/商业 Vivado/外部红队审计项（详见 [100 步执行手册](docs/Rattle_FPGA_100_Steps_Manual.md)） |

---

## 一、什么是法律规则的硬件级形式化验证？为什么这件事至关重要？

- **从“软件验证”延伸到“硅片电路”**：以 Lean 4、AnTT、Rattle 为代表的交互式定理证明与契约编程语言，已经证明可以把成文法中的刚性条件、阈值与顺位转译为数学命题并由机器穷尽检验；而 `rattle2fpga-legal` 进一步将证明链条从编译器中间表示（**MIR**）直接降级为周期精确的 **SystemVerilog RTL** 与可烧录 **FPGA 比特流**，确保硬件门级电路在物理时钟周期内与法条数学规约逐比特一致，且彻底消除运行时内存越界、算术溢出、浮点漂移与软件长尾抖动。
- **严格的法学边界克制**：本项目仅面向成文法与合规规范中**具有明确构成要件、数值门槛、法定顺位、期间计算与程序条件**的确定性规则。凡“情节严重”“合理期限”“显失公平”等需要法官结合个案情理衡平裁量的开放条款，一律保留给人类裁判者，**机器绝不越界替法官判案**。
- **四层端到端硬件可信验证架构**：
  1. **AnTT 依赖类型黄金规约层**（`specs_antt/`）：以无浮点定长自然数编码事实与裁决，机器证明规则集内部无矛盾性、完备确定性、管辖权可判定性、但书特别法优先（Lex Specialis）及全分支非空真可达性（消灭死规则与空真契约）。
  2. **Rattle-HW 可综合子集与参考核层**（`crates/legal_engine/`、`crates/legal_ref_x86/`）：严格遵循上游 `anthropics/rattle` Bazel 与 `.rt` 契约布局，零堆分配、零 `extern` 污染、零 Parser 已知语法陷阱；同步配套同语义 x86-64 黄金参考核与宿主机 `requires` 边界守卫。
  3. **多 Pass `mir2hdl` 硬件降级与翻译确认层**（`mir2hdl/`）：自动完成可综合准入门禁、常量除法强度削减、无锁存器 If-Conversion、`K=1/2/3` 自动流水线切分、AXI4-Stream/Lite 与 BIST 封装，并同步生成 `SymbiYosys` 形式化 Miter 等价证书。
  4. **门级 LEC、变异击杀、并行对账与真实 FPGA STA 层**（`tools/`、`sim/`、`fpga/`）：通过 Yosys 门级逻辑等价性检查（LEC）、20 处 RTL 变异测试（100% 击杀率）、多核 Verilator 混沌反压对账与 Lattice ECP5 真实布局布线/时序收敛/比特流打包，构建纵深防御。

---

## 二、这个项目能做什么？

- **把法条的“确定性硬核”固化为纳秒级可信硬件**：面向高吞吐金融合规审查、跨境结算限额拦截、法定违约金/税费阶梯核验、法定期间与管辖边界实时判定等场景，提供确定性延迟（15–20 ns）、亿级吞吐、且每一帧结果可绑定 `SpecHash`、`BitstreamHash` 与 `ClauseID` 审计回溯的硬件规则引擎。
- **给法规修订提供“规格 -> 证明 -> 电路”一体化风洞**：修订金额阈值、宽限期或豁免但书时，若破坏全局无矛盾性或边界不变量，在 `AnTT` 编译期即被数学拒收；证明通过后由 `mir2hdl` 自动重生成确定性 RTL 并重过形式化等价门禁（严禁手改生成电路）。
- **验证“纯数学等价优化”如何在硅片上消灭硬件瓶颈**：

### 一个端到端真实示例：如何用 6 个加法器消灭 64 位硬件除法器？

在试点合规规则中，对满足管辖权、无豁免但书、金额 $\ge 10{,}000{,}000$ 分且逾期 $> 30$ 日的禁止类交易，需按法定比例计算 **5% 罚金**（即 `amount_cents / 20`）。如果在单周期组合逻辑中直接综合 64 位无符号除法器 `/ 20`，会导致 FPGA 关键路径崩塌且引发 SMT 求解器爆炸。

项目在 [MirLoweringLemmas.antt](specs_antt/src/MirLoweringLemmas.antt) 中利用数论恒等式 $5 \times \text{0xCCCC\_CCCC\_CCCD} = 2^{50} + 1$，在 `AnTT` 中机器证明：对全部合法金额 $x \le 10^{15}$，

$$
\left\lfloor \frac{x}{20} \right\rfloor = \left\lfloor \frac{\lfloor x / 4 \rfloor \times \text{0xCCCC\_CCCC\_CCCD}}{2^{50}} \right\rfloor
$$

进一步将乘以 `0xCCCC_CCCC_CCCD` 展开为仅含 **6 次移位加法**的纯线性电路（**0 除法器、0 乘法器、0 DSP**），在 `AnTT` 中一并证明其逐比特等价与 96 位中间位宽永不溢出，并由 `mir2hdl` 自动切分为 `K=2 / K=3` 级流水线：

- **形式化端到端闭合**：`AnTT` 证明算术降级与 FSM 语义（67/67 PASS）+ `SymbiYosys` 证明流水线与参考网表在全部 $2^{98}$ 输入与任意反压下逐比特等价 + `Yosys equiv_induct` 证明 265/265 门级 LUT 等价 + 20/20 变异击杀。
- **真实硅片级指标（Lattice ECP5 `LFE5U-85k`）**：单核 `K=3` 仅占 **339 LUT4 / 356 FF（0 DSP、0 BRAM）**，布线后实测主频 **152.14 MHz**，单核吞吐 **1.52 亿帧/秒**（同机单线程 Xeon x86-64 参考实现为 **41.20 M 帧/秒**，单核提速 **3.69×**；4 核并行空间阵列可达 **5 亿+ 帧/秒**）。

---

## 三、核心架构与仓库导览

```text
法定成文规则（含明确数值门槛、顺位、期间与但书条件）
        │
        ▼
[1] AnTT 依赖类型黄金规约与硬件语义 (specs_antt/src/)
    ├── LegalClauseModel.antt   # 道义模态、无矛盾性、边界证明与 5 分支非空真探针 (26/26)
    ├── MirLoweringLemmas.antt  # 0 除法器/0 乘法器 6 级移位加法等价与位宽上界定理 (13/13)
    └── HdlFsmSemantics.antt    # 同步 FSM、反压无丢包、K=2 观测等价、ROM/BRAM、Fail-Safe (28/28)
        │
        ▼
[2] Rattle-HW 兼容 Crate & x86-64 黄金参考核 (crates/)
    ├── crates/legal_engine/    # 遵循上游 Bazel 与 .rt 语法（零堆分配、零 extern）
    └── crates/legal_ref_x86/   # 同语义 x86-64 参考核、宿主机 requires 守卫、奇偶校验与热降级
        │
        ▼
[3] mir2hdl 多 Pass 降级编译器 (mir2hdl/src/)
    ├── ir.rs / passes.rs       # 10 项可综合门禁、循环展开、常数除法强度削减、位宽打包
    └── codegen.rs              # 零锁存器 K=1/2/3 流水线、AXI4-Stream/Lite、BIST、4 核阵列、Miter
        │
        ▼
[4] 形式化等价、并行对账与开源 FPGA 物理闭环 (tools/ · sim/ · fpga/)
    ├── SymbiYosys Miter + Yosys Gate-Level LEC + 20 处 RTL 变异测试 (100% 击杀)
    ├── 4 分片百万帧 Verilator 混沌反压对账 + 4 核严格 FIFO 保序与 SIMD4 仿真
    └── Lattice ECP5 (Yosys + nextpnr-ecp5 + ecppack) 真实 STA/比特流 + Xilinx UltraScale+ XDC
```

核心文档导航：
- **证明账本与安全边界**：[形式化证明证书与 TCB 透明度白皮书](docs/TCB_Verification_Certificate_Whitepaper.md) · [TCB 威胁模型与 Parser 陷阱清单](docs/TCB_Threat_Model_and_Parser_Pitfalls.md)
- **工程手册与实操**：[100 步完整工程执行手册](docs/Rattle_FPGA_100_Steps_Manual.md) · [开发者交接手册与一键验收 Playbook](docs/Developer_Playbook_and_Audit_Trail.md)
- **可审计基线与遥测**：[上游快照锁 `VENDOR_SNAPSHOT.lock`](VENDOR_SNAPSHOT.lock) · [实测遥测 JSON](docs/telemetry_report.json) · [实测遥测 CSV](docs/telemetry_report.csv)

---

## 四、快速复现与一键验收

### 运行环境要求

- **操作系统与架构**：`x86-64 Linux`（推荐支持 `x86-64-v3 / AVX2`）
- **工具链**：Rust（`cargo` / `rustc`）、`verilator`、`yosys`、`symbiyosys (sby)`、`z3`、`nextpnr-ecp5`、`fpga-trellis (ecppack)`，以及从上游快照编译的 `antt`

### 一键验证全链路

```bash
# 1. 克隆仓库并检查 CPU 指令集与工具链
git clone https://github.com/laubeing-droid/rattle2fpga-legal.git
cd rattle2fpga-legal
bash env/verify_avx2_toolchain.sh

# 2. 静态红线门禁（零 extern / Parser P-01~P-03 / 零逃生公理）
python3 tools/ci_gates.py

# 3. AnTT 全量无缓存机器证明（67/67 声明与定理）
bash tools/check_antt.sh

# 4. 单元测试与 MIR -> RTL 生成（K=2 级流水线 + 形式化 Miter 证书）
cargo test --release --manifest-path crates/legal_ref_x86/Cargo.toml
cargo test --release --manifest-path mir2hdl/Cargo.toml
cargo run --release --manifest-path mir2hdl/Cargo.toml -- --stages 2 --out-dir rtl_out

# 5. 形式化 Miter 等价性 + 门级 LEC + 20 处 RTL 变异测试（100% 击杀）
(cd rtl_out && sby -f miter_equiv.sby bmc_miter)
bash tools/run_gate_lec.sh
python3 tools/mutation_test.py

# 6. 4 分片百万帧并行 Verilator 混沌反压对账 + BIST + 4 核保序验证
bash sim/run_parallel_sim.sh 4 250000 2
verilator --binary -Wall --Mdir sim/build/bist_dir rtl_out/legal_engine_core.sv rtl_out/legal_engine_core_bist_top.sv sim/tb_bist_check.sv --top-module tb_bist_check && sim/build/bist_dir/Vtb_bist_check
verilator --binary -Wall --Mdir sim/build/array_dir rtl_out/legal_engine_core.sv rtl_out/legal_engine_core_array.sv sim/tb_array_inorder.sv --top-module tb_array_inorder && sim/build/array_dir/Vtb_array_inorder

# 7. Lattice ECP5 真实布局布线、静态时序分析（STA）与确定性比特流打包
bash fpga/ecp5_synth_sta.sh 3 125 85k CABGA381
bash fpga/ecp5_synth_array4.sh 2 100

# 8. 生成 JSON/CSV 遥测面板与字节级可复现构建校验
python3 tools/telemetry_report.py
bash tools/test_hot_update.sh
```

---

## 五、可信计算基（TCB）与免责声明

本项目坚持工程诚实原则，**绝不宣称“100% 绝对无 Bug”**，完整可信边界披露如下（详见 [白皮书](docs/TCB_Verification_Certificate_Whitepaper.md)）：

1. **规约意图保真性（Spec Fidelity）**：机器证明只能保证实现与电路严格符合 `.antt` 数学规约，不能自动证明规约穷尽涵盖了全部立法原意；规则建模须结合法学双盲评审、非空真探针与脱敏流量对账。
2. **工具链与双轨现状**：上游 `anthropics/rattle` 处于 Apache-2.0 Research Preview 状态（官方源码全量自举需 ≥32 GiB RAM）；本仓库在 15 GiB 云端环境已从源码实机编译 `AnTT` 检查器，同时保持 `crates/legal_engine/` 与上游 Bazel / `.rt` / `MirFile` 完全兼容，并由独立 EDA 求解器（`SymbiYosys`、`Yosys`、`Verilator`）做二次交叉验证。
3. **物理与外围层兜底**：物理 FPGA 硅片、综合布局布线工具及外围 PCIe/AXI 传输层属于受控 TCB，系统通过宿主机 `requires` 守卫、8-bit 帧奇偶与域上界双重硬件 Fail-Safe、上电 BIST 门锁与 x86-64 参考核毫秒级热降级实现纵深防御。
4. **法律免责声明**：本仓库全部代码、形式化模型与技术报告仅用于计算法学研究、形式化验证方法探索与硬件工程教学，**不构成任何具体案件、合规审计、税务申报或司法裁判的正式法律意见**。

---

## 六、许可协议与学术引用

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