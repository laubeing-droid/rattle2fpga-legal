# 形式化证明证书与可信计算基（TCB）透明度白皮书

> **项目**：`rattle2fpga-legal`（计算法学形式化验证与 Rattle 迁移 FPGA 硬件降级工程）  
> **版本**：`v2.0`（Phase 0 – Phase 4 全栈封顶版）  
> **上游锁定基线**：`anthropics/rattle` Commit `3237c1496bb7566637d2bacf51c67d8c984d4e56`（详见 `VENDOR_SNAPSHOT.lock`）  
> **合规声明**：本白皮书如实披露本系统的数学证明边界、实测门禁数据与受控可信计算基（TCB），**绝不宣称“100% 绝对无 Bug”**。

---

## 一、全链路数学证明与实测验证汇总（Evidence Ledger）

本节记录此前版本的工具实测，包括板级布线、寄存器数和证明耗时。当前接口与信任边界见仓库 README。
| 阶段 / 门禁 | 验证工具与方法 | 实测结果 | 证明范围与性质 |
| :--- | :--- | :--- | :--- |
| **静态代码红线与 GitHub CI（Steps 003/018/038）** | `tools/ci_gates.py` + `.github/workflows/ci.yml` + 独立 `rg` 审计 | **PASS（9 文件全检，0 违规）** | 零 `extern` 核心污染、拦截 Parser P-01/P-02/P-03 陷阱、零堆类型、零 `admit`/`sorry`/`axiom`/`?hole`、零 `_native.bv_decide` |
| **AnTT P0–P4 全栈依赖类型机器证明** | `AnTT` 依赖类型检查器（`bash tools/check_antt.sh --no-cache`） | **PASS（5 模块 / 200 / 200 声明通过，0 拒收、0 洞、0 警告，972 内核项）** | `FullStackProofs.antt` (103)：`petition2_nat` 无溢出减法桥、非零模态 `ModNone=0`、6 态 `VerdictStatus`、静态优先 DAG `dag5_resolver_refines` 与全 6 态可达见证、2-bit 证据格 + 5-bit `YorumSummary5` OR 同态 `summary_concat`、`hard_block_refinement`、防溢出银行家舍入 `round_half_even`、CTD `ctd_cure_preserves_inv`、`allocate_base3_conserved` & `allocate_hamilton3_conserved`、双时间轴 `lex_mitior`、霍菲尔德对合 `hohfeld_involution`、`resolve_burden` 阶段举证推定、4 节点有界 3 跳穿透；`MirLoweringLemmas.antt` (43)：44b/12b 窄化无损、`/20` 44b/u64 与 `/100` 44b 乘移位证书、Bool 与任意位宽位向量 TMR 单粒子翻转自愈；`LegalClauseModel.antt` (26) + `HdlFsmSemantics.antt` (28) |
| **Lean 4 零原生黑盒公理权威规格桥** | `lean_bridge/RattleLegalBridge/FullStackProofs.lean` | **零 `_native.bv_decide` / 零 `sorry`** | 纯归纳与算术核心证明 `petition2_nat`、`summary_concat`、`hard_block_refinement`、`sum3_floor_exact_dust_bound`、`lex_mitior_never_increases_pre_cutover_penalty`、`ctd_cure_preserves_inv`、`hohfeld_involution`、`tmr_bool_single_fault_masked` |
| **验证型编译器 `mir2hdl` v0.4.0 与参考核** | `RUSTFLAGS="-D warnings" cargo test --release` + Verilator/Yosys 校验 | **PASS（`mir2hdl` 9/9 + `legal_ref_x86` 3/3，0 警告，0 外部依赖）** | 10 项负向可综合门禁；`cert.rs` 常数除法证书白名单；`narrowing.rs` 全宽 `InputGuard` + 内部窄化（节省 72 bit）；`cse_tmr.rs` 跨法条 CSE + TMR 插桩；`dag_resolver.rs` 优先环检测与 `$onehot0` 并行多路器 |
| **P0–P4 9 核 RTL Lint 与零锁存器** | `verilator --lint-only -Wall`（含 `-DFORMAL`）+ `yosys prep; check -assert` | **PASS（9/9 文件 0 警告，8/8 模块 0 Latch）** | 覆盖 `legal_pkg`、`petition2_core`、`dag_verdict_core`、`burden_bitemporal_core`、`pro_rata3_hamilton_core`、`ctd_slot_fsm`、`ownership_penetration4_core`、`rob_ab_tmr_top`、`golden_miter_ref` |
| **P0–P4 7 核周期级全栈 Verilator 对账** | `sim/tb_fullstack_parity.sv`（Verilator `--binary -Wall`） | **PASS（7/7 核心全过，0 警告）** | 全链路验证破产费用回卷、`/20`+InputGuard+优先冲突、单调性守卫+举证翻转+Lex Mitior、基础尾差 vs Hamilton 排序、RAW 旁路+重传幂等+槽满拒收、3 跳股权穿透与隐蔽环、快慢双通道 ROB 保序+A/B 零点原子热切换+TMR SEU 自愈 |
| **SymbiYosys 5 任务形式化验证（Miter / CT / TMR / Cover）** | `(cd sim && sby -f equiv_check.sby)`（`smtbmc z3` + `abc pdr`） | **PASS（5/5 任务，rc=0）** | `ct_noninterference`（无界 k-归纳，4s）：证明控制流握手拍数与机密金额零耦合；`tmr_seu`（无界 IC3/PDR，23s，290 FF / 874 子句不变量）：证明 4 槽 ROB 与 A/B 热切换下任意单副本 SEU 100% 掩蔽；`cover`（depth 16，27s）：全部 7 个非空真探针可达；`prove`（无界 k-归纳，28s）：全异构 Miter 等价 + 2-Copy CT（组合桥接 `div20_narrow96_exact` 由 AnTT / Lean 4 / Z3 `QF_LIA` 独立机证）；`bmc`（depth 8，100s）：3 套验证台统一通过 |
| **试点综合门级 LEC 与 RTL 变异测试（Steps 066/068）** | `Yosys equiv_induct` + `tools/mutation_test.py` | **PASS（265/265 `$equiv`；20/20 = 100% 击杀率）** | 行为级 RTL 与 4-LUT 门级网表 100% 等价；20 处边界/但书/算术/反压/Fail-Safe 故障变异全部被形式化检测击杀 |
| **125,000 帧差分规则 Fuzzer 与 VCD 案例反译（V2/V3）** | `tools/differential_rule_fuzzer.py` + `tools/vcd_to_legal_case.py` | **PASS（125,000 帧 0 偏差；真实 `.vcd` 反译成功）** | 5 大核心各 25,000 帧极端边界随机对账；已实测将 SymbiYosys 真实覆盖波形（`trace1.vcd`）自动解码为人类可读 Markdown《法学案例审查报告》 |
| **试点百万帧并行混沌反压对账与上电 BIST（Steps 071–089）** | `sim/run_parallel_sim.sh` + `sim/tb_array_inorder.sv` + `sim/tb_bist_check.sv` | **PASS（1,000,352 帧 0 Mismatch；4 核 1,000/1,000 保序）** | 覆盖 352 组结构化边界 + 100 万随机帧 + 658,576 拍混沌反压；1,509/1,509 注入硬件故障 100% Fail-Safe；上电 BIST 黄金 ROM 自检通过 |
| **开源 FPGA 物理综合、布局布线与真实 STA（Lattice `LFE5U-85k`）** | `Yosys synth_ecp5` + `nextpnr-ecp5 --85k` + `ecppack` | **P0–P4：`dag_verdict_core` 227.12 MHz / `rob_ab_tmr_top` 154.13 MHz；试点：`K=3` 152.14 MHz / `K=2` 127.44 MHz / `RR4` 125.28 MHz（全 PASS）** | `dag_verdict_core`（354 LUT4 / 227 CCU2C / 65 FF / 9 MULT18X18D / 0 BRAM）；`rob_ab_tmr_top`（330 LUT4 / 124 CCU2C / 60 FF / 0 DSP / 0 BRAM）；附加 `synth_ecp5` 综合零问题：`petition2_core`（197 LUT4 / 64 CCU2C / 66 FF）、`burden_bitemporal_core`（940 LUT4 / 112 CCU2C / 235 FF）、`ownership_penetration4_core`（396 LUT4 / 66 CCU2C / 26 FF）、`ctd_slot_fsm`（22,879 LUT4 / 56 CCU2C / 7,637 FF）；试点 `K=3`（339 LUT4 / 356 FF / 0 DSP / 0 BRAM） |
| **确定性可复现构建、热更新与遥测（Steps 019/093/095）** | `tools/test_hot_update.sh` + `tools/telemetry_report.py` | **PASS** | 独立重复构建 RTL 与 MIR SHA256 逐字节一致；模拟修法热更新通过；已更新 `docs/telemetry_report.{json,csv}` |

---

## 二、可信计算基（TCB）分层与未证明假设透明披露

| 层级 | 组件 | 证明状态 | 工程兜底措施 |
| :--- | :--- | :--- | :--- |
| **L1 立法原意映射** | `specs_antt/src/{LegalClauseModel,FullStackProofs}.antt` | **人工建模锚点** | 双盲法务/形式化走查 + 全 6 态 `VerdictStatus` 非空真可达性存在证明 + `.vcd` 案例审查书 + 真实历史脱敏流量影子对账 |
| **L2 证明检查器内核** | `AnTT`（从上游源码编译）+ Lean 4 规格桥 | **属于 TCB** | 严禁 `admit`/`sorry`/`axiom`/`_native.bv_decide`；强制 `--no-cache` 独立复检（200/200）；RTL 层由独立 `SymbiYosys + Z3 + Yosys-ABC` 二次交叉验证 |
| **L3 编译器前端与双轨对齐** | `crates/legal_engine/src/lib.rt`（原生 Rattle 全量自举需 ≥32 GiB RAM） | **当前云端 VM 采用双轨验证** | 严格遵循上游 Bazel + `.rt` 语法；以 `crates/legal_ref_x86` 与 125,000 帧差分 Fuzzer 执行双栈对账；在 ≥32 GiB 节点零重构即可闭合原生 `MirFile` 链 |
| **L4 硬件降级与物理综合** | `mir2hdl` v0.4.0 + `Yosys` + `nextpnr-ecp5` / `Vivado` | **由异构 Miter、组合定理桥与门级 LEC 闭合** | 常数除法受 `cert.rs` 与 `MirLoweringLemmas.antt` 双重证书锁死；异构参考端 `rtl/golden_miter_ref.sv` 杜绝同源错误；`equiv_check.sby` 5 任务 + 265/265 门级 LEC + 20/20 变异击杀；严禁手改生成 RTL |
| **L5 物理芯片与外围传输** | FPGA 硅片 + AXI/PCIe 外壳 + 宿主机调用方 | **物理与外围 TCB** | 全宽物理 `InputGuard` 边界拒收 + 8-bit 奇偶校验 + TMR 三模冗余单粒子翻转自愈（无界 IC3/PDR 已证）+ 150-bit 状态槽、受信任入口和独立槽区配额 + 上电 BIST 门锁、独立受控 AXI 事实入口 + `adjudicate_with_failsafe` 以 x86 参考路径裁决并记录是否收到未核验回包 |

---

## 三、物理板卡交接与上线前待办（Board Handoff Runbook）

在获得物理 FPGA 板卡（Lattice ECP5 开发板或 Xilinx UltraScale+ / AWS F2 实例）后，按以下顺序收官原手册第 085、087、088、090–092 步：
1. **Lattice ECP5 实板**：烧录 `fpga/build/legal_engine_core_k3.bit`（校验 SHA256 `6d729a70...`）或面向目标引脚约束编译 `rtl/rob_ab_tmr_top.sv` 完整顶层，读出 `bist_done=1, bist_pass=1` 与 `tmr_seu_detected` 遥测寄存器。
2. **Xilinx UltraScale+ / Vivado**：导入 `rtl/*.sv` 全家桶与 `fpga/xilinx_ultrascale_plus.xdc`，保留 `(* dont_touch = "true" *)` 防止综合器合并三模冗余（TMR）副本，执行综合、布局布线、带 `.sdf` 后仿与功耗热分析。
3. **72 小时双栈影子烤机**：通过 `crates/legal_ref_x86::adjudicate_with_failsafe` 对接 PCIe/AXI-Stream 驱动，持续记录 `AuditTrailRecord`（宿主机帧号、参考裁决及未核验回包的接收状态），检查板卡正常运行和故障下的记录。
