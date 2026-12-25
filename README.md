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

[典型法律计算问题](#sec-cases) · [怎样看懂验证结果](#sec-how-to-read) · [与软件形式化的关系](#sec-positioning) · [全栈验证总账](#sec-scorecard) · [按角色导览](#sec-guide) · [快速复现](#sec-quickstart) · [TCB 与许可](#sec-tcb)

---

<a id="sec-cases"></a>
## 一、先看 4 个真实法律计算问题：为什么法律规则需要“硬件级验证”？

写错一条常规业务代码，往往只是系统报错；但当具有明确金额、顺位、期间与程序门槛的法定规则被部署为自动计算或清算系统时，一个隐蔽的整数溢出、四舍五入丢分钱，或是输入脏数据引发的“默认放行”，都可能直接导致裁断结果偏离法条。以下 4 个问题均已在本仓库完成数学证明与可综合 FPGA 数字电路实现：

1. **大额破产与清算会“算爆”吗？**  
   在破产费用与债务门槛判定中，如果把两笔超大金额直接做 64 位无符号整数相加，一旦超出上限发生回卷，巨额数额就会瞬间变成一个很小的数，从而被误判为“未达法定门槛”。本项目在 [`rtl/petition2_core.sv`](rtl/petition2_core.sv) 中强制改写为**无溢出减法判定**，并由 [`FullStackProofs.antt`](specs_antt/src/FullStackProofs.antt) 从数学上证明其在全值域内绝不回卷。
2. **三人按比例分摊多出来的“1 分钱尾差”归谁？**  
   传统程序在按比例分配财产或清算款时，常常各自四舍五入或把尾差静默吞掉，导致“分出去的钱加起来不等于总池子”。本项目在 [`rtl/pro_rata3_hamilton_core.sv`](rtl/pro_rata3_hamilton_core.sv) 中默认严格守恒输出三元组（各份份额、未分配尘埃与盈余），由受信任的分流器将获得法定授权的案件送入专用硬件实例，再启用并行的最大余数法（Hamilton）完成尾差分配。
3. **行为时与裁判时法律不同，且关键事实“真伪不明”怎么办？**  
   新旧法交替适用与举证责任倒置极易在多层 `if-else` 中漏判分支。本项目在 [`rtl/burden_bitemporal_core.sv`](rtl/burden_bitemporal_core.sv) 中将双时间轴“从旧兼从轻”（*Lex Mitior*）与阶段化举证责任推定固化为硬件查找与判定逻辑，确保规则变更单调受控、关键事实存疑时严格按法定举证规则裁断。
4. **输入越界、法条冲突，或芯片遭遇偶发翻转时，机器会“静默放行”吗？**  
   普通系统里“默认为 0”往往被当成“允许/通过”。本项目在 [`rtl/dag_verdict_core.sv`](rtl/dag_verdict_core.sv) 与 [`rtl/rob_ab_tmr_top.sv`](rtl/rob_ab_tmr_top.sv) 中将 `0` 永久保留为无效/未决状态，在芯片入口用全宽比较器显式拦截越界脏输入，并在 ROB 顶层以三条独立裁决管线掩蔽单路故障；配套硬件核还涵盖防环形死循环的有界 4×4 股权穿透核（[`rtl/ownership_penetration4_core.sv`](rtl/ownership_penetration4_core.sv)）与保留历史违约印记不可抹除的状态机（[`rtl/ctd_slot_fsm.sv`](rtl/ctd_slot_fsm.sv)）。

> **法学边界声明**：本项目仅面向成文法与合规规范中**具有明确构成要件、数值门槛、法定顺位、期间计算与程序条件**的确定性规则。凡“情节严重”“合理期限”“显失公平”等需要法官结合个案情理衡平裁量的开放条款，一律保留给人类裁判者，**机器绝不越界替法官判案**。

---

<a id="sec-how-to-read"></a>
## 二、怎样看懂这里的“全链路验证”？

不妨用一个最简单的例子来理解：**假设法定违约金规则规定“交易金额达到门槛且逾期满 30 日才按 5% 计罚，但格式越界或超上限的坏输入必须明确拒收，绝不能被当成 0 元放行”。** 普通软件测试只能抽查几十万个样本，而本项目通过三层机制把这条规则从纸面一直锁死到物理门级电路：

- **第一层｜数学规约证明（AnTT + Lean 4 零公理桥）**：先用数学定理证明这条规则公式与状态转换对**所有可能输入**都逻辑自洽、无溢出、无矛盾、分摊恒守恒——而不是只测几组样例。
- **第二层｜门级电路与物理安全证明（SymbiYosys + Yosys LEC）**：再把待烧入 FPGA 的电路与未优化的黄金宽算术参考电路并排比对，证明每一拍时钟输出逐比特一致；同时无界证明执行拍数不随敏感金额变化（防时序侧信道泄露），且任意单份副本发生比特翻转时结果依然正确（TMR 抗辐射自愈）。
- **第三层｜波形自动反译给法律人复核（`.vcd` → 《法学案例审查报告》）**：验证器抓到的反例或边界覆盖轨迹通常是工程师才看得懂的数字波形文件（`.vcd`）。本项目提供 [`tools/vcd_to_legal_case.py`](tools/vcd_to_legal_case.py)，可自动把这些波形反译为结构化的中文 **《法学案例审查报告》**（含状态、道义模态、命中条文编号、罚金与解释摘要），**不懂硬件代码也能直接对照法条原文复核逻辑**。

---

<a id="sec-positioning"></a>
## 三、从“审法条”到“跑法条”：与纯软件法律形式化的技术分工

随着交互式定理证明在成文法领域快速推进，法律形式化验证正在形成上下衔接的两条技术路径——二者并不替代，而是**“立法体检”与“可信执行”**的纵深互补：

| 维度 | 纯软件定理证明（如 Lean 4 立法检视） | 硬件级形式化可信计算（`rattle2fpga-legal`） |
| :--- | :--- | :--- |
| **核心问题** | 法条怎么写才没有逻辑冲突、计算断崖与盲区？ | 已确认的确定性规则在落地执行时，如何确保物理电路绝不偏离规约？ |
| **技术重心** | 大规模法条建模、跨条文体检、修法草案事前压力测试与人工法学复核 | 验证型编译器降级、门级等价证明、防侧信道恒定时间与 TMR 容错 FPGA 电路 |
| **适用场景** | 立法研究、司法解释校对、公共合规解读与零幻觉规则知识库 | 无操作系统、无浮点漂移、纳秒级确定性响应、可抗故障的高可信裁决与清算节点 |
| **生态衔接** | 向上输出经机器验证的成文法数学规约 | 通过零黑盒公理的 [`FullStackProofs.lean`](lean_bridge/RattleLegalBridge/FullStackProofs.lean) 与 Lean 4 规格互通，向下直通硅片比特流 |

---

<a id="sec-scorecard"></a>
## 四、全栈实测验证总账与技术深潜

以下指标均来自本仓库可一键复现的实机验证结果（无缓存证明、真实开源综合布局布线静态时序分析与独立审计）：

| 验证维度 | 核心工具 / 构件 | 实测结果 | 覆盖范围与关键指标 |
| :--- | :--- | :--- | :--- |
| **静态代码红线门禁** | `tools/ci_gates.py` + 独立审计 | **PASS（0 违规）** | 9 份核心文件全检；零 `extern`、零堆分配、零 Parser P-01~P-03、零 `admit`/`sorry`/`axiom`、零 `_native.bv_decide` |
| **AnTT 依赖类型机器证明** | `bash tools/check_antt.sh`（`--no-cache`） | **PASS（200/200 声明）** | 5 模块 / 972 内核项全过，0 拒收、0 洞、0 警告：`FullStackProofs` (103)、`MirLoweringLemmas` (43)、`HdlFsmSemantics` (28)、`LegalClauseModel` (26) |
| **Lean 4 零公理权威规格桥** | `lean_bridge/RattleLegalBridge/FullStackProofs.lean` | **零 `sorry` / 零黑盒公理** | 完整覆盖 `petition2_nat`、`summary_concat`、`hard_block_refinement`、`sum3_floor_exact_dust_bound`、`lex_mitior`、`ctd_cure_preserves_inv`、`hohfeld_involution`、`tmr_bool_single_fault_masked` |
| **编译器与参考核单测** | `mir2hdl` v0.4.0 + `crates/legal_ref_x86` | **PASS（9/9 + 3/3）** | 零外部依赖、`RUSTFLAGS="-D warnings"` 零警告；`--mode dag --tmr` 节省 72 bit 通路位宽并零警告通过 Verilator/Yosys |
| **9 核 RTL Lint 与零锁存器** | `verilator --lint-only -Wall` + `yosys check -assert` | **PASS（9/9 文件，0 警告）** | 全套 `rtl/*.sv` 正常模式与 `-DFORMAL` 零警告、0 Latch、0 Yosys 检查问题 |
| **P0–P4 7 核周期级对账** | `sim/tb_fullstack_parity.sv`（Verilator） | **PASS（7/7 核心全过）** | 覆盖 `petition2`、`dag_verdict`、`burden_bitemporal`、`pro_rata3_hamilton`、`ctd_slot_fsm`、`ownership_penetration4`、`rob_ab_tmr_top` |
| **SymbiYosys 5 任务形式化证明** | `sim/equiv_check.sby`（`smtbmc z3` + `abc pdr`） | **PASS（5/5 任务，rc=0）** | `ct_noninterference` 无界 k-归纳、`tmr_seu` 无界 IC3/PDR（单路输出任意错误）、`cover` 7/7 可达探针、`prove` 全 Miter+CT、`bmc` 统一 8 拍 |
| **门级 LEC 与 RTL 变异击杀** | `tools/run_gate_lec.sh` + `tools/mutation_test.py` | **PASS（265/265 + 20/20）** | Yosys 门级 `$equiv` 100% 逻辑等价；20 处 RTL 故障变异测试 100% 击杀 |
| **差分模糊轰炸与 VCD 反译** | `tools/differential_rule_fuzzer.py` + `tools/vcd_to_legal_case.py` | **PASS（125,000 帧 0 偏差）** | 5 大模块各 25,000 帧极端边界对账；实测从 SBY 真实 `.vcd` 波形反译输出《法学案例审查报告》 |
| **Lattice ECP5 真实布局布线 STA** | `yosys synth_ecp5` + `nextpnr-ecp5 --85k` | **历史布线数据** | `dag_verdict_core`：**227.12 MHz**（354 LUT4 / 227 CCU2C / 65 FF / 9 MULT18X18D）；`rob_ab_tmr_top`：**154.13 MHz**（330 LUT4 / 124 CCU2C / 60 FF / 0 DSP）；试点单核 `K=3`：**152.14 MHz**（339 LUT4 / 356 FF / 0 DSP） |

<details>
<summary><b>展开查看：四条核心硬件工程铁律与 P0–P4 全栈原语明细</b></summary>

- **四条核心工程铁律（Phase 0 – Phase 4 全栈基线）**：
  1. **零模态隔离**：`3'd0` 永远保留为 `MOD_NONE`（无效/未决），绝不把默认零值、规则冲突或越界坏输入静默坍缩为 `MOD_PERMITTED`（`3'd1`）。
  2. **物理边界显式拒收（`InputGuard`）+ 内部契约窄化**：芯片入口先用全宽 64 位硬件比较器拦截越界脏输入（显式置位 `STATUS_INPUT_REJECTED`），再在守卫后方安全窄化内部数据通路（金额 `64 -> 44 bit`，天数 `64 -> 12 bit`，合计节省 72 位内部通路位宽）。
  3. **证书绑定式降级与双模式分摊守恒**：常数除法必须命中 `mir2hdl/src/cert.rs` 数学不等式核验白名单与 `MirLoweringLemmas.antt` 机器定理；三方比例分摊默认输出严格守恒三元组 `(payouts, dust, surplus)`，仅在专用授权模块（`pro_rata3_hamilton_authorized_core`）启用并行稳定余数排序网络分配最大余数。
  4. **异构宽算术参考 Miter 与防侧信道/抗辐射形式化证明**：等价验证锚定未优化宽算术黄金参考核 `rtl/golden_miter_ref.sv`；安全验证通过双副本自合成（2-Copy Self-Composition）无界证明控制流握手拍数与机密金额零耦合（Constant-Time Non-Interference），并用无界 IC3/PDR 检查 ROB 三路表决掩蔽单路输出故障。

- **Phase 0 – Phase 4 全栈法学硬件原语**：
  - **P0 最小闭环基线**：破产费用无溢出减法判定（`petition2_core`，彻底消除 `u64` 加法回卷陷阱）、静态优先 DAG 掩码裁决与 `/20` 96 位乘移位强度削弱（`dag_verdict_core`）、2-bit 证据格与 5-bit `YorumOzeti5` 按位 OR 解释摘要同态通道。
  - **P1 验证型编译器后端（`mir2hdl` v0.4.0）**：`InputGuard` 物理边界拒收 + 内部位宽窄化、Granlund-Montgomery 常数除法证书白名单（`/20` 44b/u64、`/100` 44b）、跨法条 CSE 比较器去重、静态优先环检测与并行 `$onehot0` 多路器、`--fault-tolerant=tmr` 自动三模冗余插桩。
  - **P2 开放结构、举证责任与分摊守恒**：阶段化举证责任推定表 `BurdenRule`（`resolve_burden`）、无溢出银行家舍入（`r` vs `d - r`）、三方比例分摊守恒核（`pro_rata3_hamilton_core`）及 SMT `.vcd` 波形自动反译《法学冲突案例审查报告》（`tools/vcd_to_legal_case.py`）。
  - **P3 双时间轴与有状态违约救济**：双时间轴“从旧兼从轻”（*Lex Mitior*）与构建时固定的处罚参数（`burden_bitemporal_core`）、保留 `breachedEver` 违约历史不变量的 150 位状态槽状态机（`ctd_slot_fsm`），仅违约创建实例。同一实例只接收连续更新，事件日不得超过入口的可信观测日。最大序号保留给关闭，关闭后仍能识别重传。
  - **P4 复杂金融清算与高可靠微架构**：法定授权并行最大余数网络、霍菲尔德对偶静态对合校验、零堆分配 4×4 有界 3 跳股权穿透与一致行动人合并核（`ownership_penetration4_core`）、快慢双通道 4 槽 ROB 保序提交 + 纪元单拍原子 A/B 热切换 + TMR 自愈顶层（`rob_ab_tmr_top`）。

</details>

#### 硬件和宿主机的信任入口

- 试点 AXI-Lite 通过 `register_field_map.json` 公布五位地址映射。偏移 0 的版本值为 1 时表示冻结规约，0 表示试验规约。其余配置寄存器回报流水级数和实际政策常量。覆盖政策需显式传入 `--experimental-policy`。读取值仅用于诊断。AXI 请求必须与独立受控端口提交的单次已核验事实完整匹配。部署方在受控网关完成来源验证和防重放，并通过独立连接为每次授权提交一份事实。宿主机以当前请求的 x86 参考计算作裁决，并只记录是否收到未核验的 FPGA 回包。
- 股权穿透固定使用 500 bps 门槛，并显式拒绝越界的根节点、单项和合计持股。普通分摊保留尾差。Hamilton 硬件专用实例只接可信分流器核实的案件。Rattle 普通入口无授权位，专用软件入口要求由可信模块持有的 `HamiltonAuthority`。
- 举证阶段和从轻资格通过独立程序端口与案件事实逐帧核对。缺少匹配上下文时返回待复核、零处罚。Rattle 侧使用不可由案件输入构造的 `VerifiedProcedure`。
- ROB 的批准切换时点由独立控制面每次复位后写入一次。入口在收到可信时钟前关闭，按接收时的法条槽裁决，切到 B 后在当前运行周期保持 B。部署网关负责每次启动提供已批准的切换时点和可信时钟。
- CTD 的 `ingress_*` 由受信任网关逐帧绑定。网关核验主体、槽号、义务 UID 和事件权限后置位 `ingress_event_authorized`。每个主体域使用独立槽区和配额，默认每区可容纳 30 项活动义务。部署时应将入口元数据接到网关控制面。
- ECP5 发布脚本在一次隔离构建中产生 BIST 门锁网表、布线结果、位流及其规约和工具证据。封装前，同一份生成 RTL 须通过试点形式化检查、门级等价和 BIST 仿真。`main` 的只读 CI 检查并存储构建包。随后由默认分支的独立签发流程为该次成功构建签发 GitHub 证明。部署前用 `tools/verify_release_bundle.sh` 核对签名和独立批准的完整提交号。
- ROB 和可选 DAG TMR 的三条管线各自计算并登记结果，表决边界比较完整的握手与载荷。模型覆盖任一路内部故障产生的差异。受信任的公共输入、时钟、复位及表决器属于共同边界。历史物理布线频率对应当时的实现。

<details>
<summary><b>展开查看：端到端数学示例——如何用机器证明消灭 64 位硬件除法器（`/ 20` 与 `/ 100` 乘移位证书）</b></summary>

在法定违约金与合规核验场景中，对满足管辖权、无豁免但书、金额 $\ge 10{,}000{,}000$ 分且逾期 $> 30$ 日的禁止类交易，需按法定比例计算 **5% 罚金**（即 `amount_cents / 20`）。在单周期组合逻辑中直接综合 64 位除法器 `/ 20` 会导致关键路径崩塌且引发 SMT 求解器爆炸。

项目在 [MirLoweringLemmas.antt](specs_antt/src/MirLoweringLemmas.antt) 中同时机器证明了两套精确乘移位证书：
1. **试点 6 级移位加法核（0 除法器、0 乘法器、0 DSP）**：利用 $5 \times 225{,}179{,}981{,}368{,}525 = 2^{50} + 1$，对全部 $x \le 10^{15}$ 证明：

$$
\left\lfloor \frac{x}{20} \right\rfloor = \left\lfloor \frac{\lfloor x / 4 \rfloor \times 225{,}179{,}981{,}368{,}525}{2^{50}} \right\rfloor
$$

2. **P0–P4 窄化 96 位与全 64 位证书白名单（对齐 `mir2hdl/src/cert.rs`）**：通过 `InputGuard` 将金额收束至 $x < 2^{44}$ 后，利用 $20 \times 14{,}073{,}748{,}835{,}533 = 2^{48} + 4$（`div20_narrow96_exact`）与 $25 \times 11{,}258{,}999{,}068{,}427 = 2^{48} + 19$（`div100_narrow96_exact`），外加覆盖全部 $x < 2^{64}$ 的 128 位证书（`div20_full_u64_exact`），实现零误差强度削弱。

</details>

<details>
<summary><b>展开查看：五层技术架构图与完整仓库导览</b></summary>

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

</details>

---

<a id="sec-guide"></a>
## 五、按角色快速导览与 AI 助手上手

### 按读者角色直达

- **法学与合规研究者**：先阅读本文第一、二章理解问题与验证分工 → 运行 [`tools/vcd_to_legal_case.py`](tools/vcd_to_legal_case.py) 体验从波形自动生成的中文《法学案例审查报告》→ 查阅 [TCB 与可信边界白皮书](docs/TCB_Verification_Certificate_Whitepaper.md)。
- **形式化验证研究者**：直接检视 [`specs_antt/src/FullStackProofs.antt`](specs_antt/src/FullStackProofs.antt)、[`specs_antt/src/MirLoweringLemmas.antt`](specs_antt/src/MirLoweringLemmas.antt) 与零黑盒公理的 [`lean_bridge/RattleLegalBridge/FullStackProofs.lean`](lean_bridge/RattleLegalBridge/FullStackProofs.lean)。
- **FPGA 与编译器工程师**：直接查阅 [`mir2hdl/`](mir2hdl/) v0.4.0 编译器源码、9 核 [`rtl/`](rtl/)、[`sim/equiv_check.sby`](sim/equiv_check.sby) 以及 [P0–P4 深度演进施工文档](docs/deep_dive_engineering_roadmap.md)。

### 用 AI 助手快速上手 / 扩展新法条

如果你希望让支持读取本地仓库的 AI 编程助手带你复现实验或试着新增一条确定性法条硬件核，可以把下面三句话直接发给它：

```text
请先阅读仓库根目录的 AGENTS.md 和 docs/Developer_Playbook_and_Audit_Trail.md，严格遵守 Contract-First 红线（不得弱化 ensures、不得引入 extern 或 admit/sorry/axiom）。
结合 README 与 docs/deep_dive_engineering_roadmap.md，先帮我跑通 python3 tools/ci_gates.py 和 bash tools/check_antt.sh，再演示如何用 tools/vcd_to_legal_case.py 解码一份波形案例报告。
如需修改或新增确定性规则，请先修改 .antt 规格并通过证明，需要我做法律边界判断时先停下来确认。
```

---

<a id="sec-quickstart"></a>
## 六、快速复现与一键验收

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

<a id="sec-tcb"></a>
## 七、可信计算基（TCB）边界、许可协议与学术引用

### 可信计算基（TCB）与免责声明

本项目坚持工程诚实原则，**绝不宣称“100% 绝对无 Bug”**，完整可信边界披露如下（详见 [白皮书](docs/TCB_Verification_Certificate_Whitepaper.md)）：

1. **规约意图保真性（Spec Fidelity）**：机器证明只能保证实现与电路严格符合 `.antt` / Lean 4 数学规约，不能自动证明规约穷尽涵盖了全部立法原意；规则建模须结合法学双盲评审、全分支非空真探针、`.vcd` 案例审查书与脱敏流量对账。
2. **工具链与双轨现状**：上游 `anthropics/rattle` 处于 Apache-2.0 Research Preview 状态（官方源码全量自举需 $\ge 32$ GiB RAM）；本仓库已在实机编译 `AnTT` 检查器完成 200/200 无缓存证明，并同步提供零黑盒公理的 Lean 4 规格桥与独立 EDA 求解器（`SymbiYosys`、`Z3`、`Yosys-ABC`、`Verilator`）交叉复核。
3. **物理与外围层兜底**：物理 FPGA 硅片、综合布局布线工具及外围 PCIe/AXI 传输层属于受控 TCB，系统通过全宽物理 `InputGuard`、受控 AXI 事实核对、内部奇偶检错与域上界硬件 Fail-Safe、TMR 三模冗余单粒子翻转自愈、上电 BIST 门锁与 x86-64 参考核毫秒级热降级实现纵深防御。
4. **法律免责声明**：本仓库全部代码、形式化模型与技术报告仅用于计算法学研究、形式化验证方法探索与硬件工程教学，**不构成任何具体案件、合规审计、税务申报或司法裁判的正式法律意见**。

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