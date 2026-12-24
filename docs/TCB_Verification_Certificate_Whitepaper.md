# 形式化证明证书与可信计算基（TCB）透明度白皮书

> **项目**：`rattle2fpga-legal`（计算法学形式化验证与 Rattle 迁移 FPGA 硬件降级工程）  
> **版本**：`v1.0`  
> **上游锁定基线**：`anthropics/rattle` Commit `3237c1496bb7566637d2bacf51c67d8c984d4e56`（详见 `VENDOR_SNAPSHOT.lock`）  
> **合规声明**：本白皮书如实披露本系统的数学证明边界、实测门禁数据与受控可信计算基（TCB），**绝不宣称“100% 绝对无 Bug”**。

---

## 一、全链路数学证明与实测验证汇总（Evidence Ledger）

| 阶段 / 门禁 | 验证工具与方法 | 实测结果 | 证明范围与性质 |
| :--- | :--- | :--- | :--- |
| **静态代码红线与 GitHub CI（Steps 003/018/038）** | `tools/ci_gates.py` + `.github/workflows/ci.yml` | **PASS（0 违规，64ms）** | 零 `extern` 核心污染、拦截 Parser P-01/P-02/P-03 陷阱、零堆类型、零 `admit`/`sorry`/`axiom`/`?hole` |
| **法条黄金规约 & 硬件语义（Steps 021-030, 041-050, 065）** | `AnTT` 依赖类型检查器（`--no-cache` 独立复检） | **PASS（4 模块 / 67 / 67 声明通过，0 拒收、0 洞、0 警告，1.73s）** | 道义模态互斥完备、全局无矛盾性（`ruleset_consistent`）、编码单射与上界、管辖边界、但书优先级、阈值无差一错误、5 分支非空真可达性探针、`hw_div20` 6 级移位加法精确等价性（`≤ 10^15`）、同步 FSM 复位确定性 / 反压无丢包 / `K=2` 观测等价 / `II=1` 无干扰 / 0 周期 ROM & 1 周期 BRAM 延迟 / 故障 Fail-Safe |
| **MIR -> RTL 多 Pass 降级（Steps 051-060）** | `mir2hdl` + `Verilator --lint-only -Wall` + `Yosys check -assert` | **PASS（0 警告 / 0 Latch / 0 除法器 / 0 乘法器，43ms）** | 10 项负向可综合准入门禁全部精准拒收；支持 `K=1/2/3` 级自动流水线、AXI4-Stream/Lite、BIST 与 4 核空间阵列 |
| **MIR ≡ RTL 形式化 Miter 等价性（Steps 061-064）** | `SymbiYosys`（`yosys-0.33` + `abc bmc3`） | **DONE (PASS, rc=0)** | 证明 0 周期组合参考网表（延迟 `K=2` 拍）与流水线 RTL 在全部 `2^98` 输入空间、任意复位、任意奇偶/越界故障、任意 `out_ready` 反压下逐比特等价（UNSAT，0 反例） |
| **综合门级等价性 LEC（Step 066）** | `Yosys equiv_make / equiv_induct` | **PASS（265 / 265 `$equiv` 证明通过）** | 证明 `legal_engine_core.sv` 行为级 RTL 与综合后的 4-LUT 门级网表 100% 逻辑等价 |
| **RTL 形式化变异测试（Step 068）** | `tools/mutation_test.py`（20 处故障注入 + Yosys 形式化复核） | **PASS（20 / 20 = 100.0% 击杀率）** | 覆盖边界差一、但书失效、移位加法错位、奇偶校验常量篡改、反压失锁、Fail-Safe 失效与复位故障 |
| **多核并行双栈对账与 4 核保序（Steps 071-078, 084）** | `sim/run_parallel_sim.sh` + `sim/tb_array_inorder.sv` | **PASS（1,000,352 帧 0 Mismatch；4 核 1,000/1,000 FIFO 保序 + SIMD4 4 帧/拍）** | 覆盖全部 352 组结构化边界 + 100 万随机帧；历经 658,576 拍混沌反压；1,509 / 1,509 注入硬件故障 100% 触发 Fail-Safe；5 条法定裁决分支覆盖率 100% |
| **上电内置自检 BIST（Step 089）** | `sim/tb_bist_check.sv`（Verilator `-Wall`） | **PASS** | 复位期锁死外部接口，黄金 ROM 自检通过后解锁并正确处理外部裁决帧 |
| **开源 FPGA 物理综合、布局布线与 STA（Steps 081-084, 089）** | `Yosys + nextpnr-ecp5 + ecppack`（Lattice `LFE5U-85k`） | **单核 K=2: 127.44 MHz / K=3: 152.14 MHz / 4 核 RR4: 125.28 MHz（全 PASS）** | 单核 K=2（326 LUT4 / 175 FF，BIT `ae7b58d1...`）、单核 K=3（339 LUT4 / 356 FF，BIT `6d729a70...`，Fmax +19.4%）、4 核阵列（4,369 LUT4 / 704 FF，BIT `6836a019...`）；全线 0 DSP / 0 BRAM；相对单线程 Xeon x86-64（41.20 Mfps）单核提速 **3.09×–3.69×** |
| **确定性可复现构建、热更新与遥测（Steps 019/093/095）** | `tools/test_hot_update.sh` + `tools/telemetry_report.py` | **PASS** | 独立重复构建 RTL 与 MIR SHA256 逐字节一致；模拟修法热更新通过；已输出 `docs/telemetry_report.{json,csv}` |

---

## 二、可信计算基（TCB）分层与未证明假设透明披露

| 层级 | 组件 | 证明状态 | 工程兜底措施 |
| :--- | :--- | :--- | :--- |
| **L1 立法原意映射** | `specs_antt/src/LegalClauseModel.antt` | **人工建模锚点** | 双盲法务/形式化走查 + 5 分支非空真可达性存在证明 + 真实历史脱敏流量三方影子对账 |
| **L2 证明检查器内核** | `AnTT`（从上游源码编译，未做第三方安全审计） | **属于 TCB** | 严禁 `admit`/`sorry`/`axiom`；强制 `--no-cache` 独立复检；RTL 层引入独立的 `SymbiYosys + Yosys-ABC` 二次交叉验证 |
| **L3 编译器前端与双轨对齐** | `crates/legal_engine/src/lib.rt`（需 ≥32 GiB RAM 节点执行原生 Rattle 自举） | **当前 15 GiB VM 采用双轨验证** | 严格遵循上游 Bazel + `.rt` 语法；以 `crates/legal_ref_x86` 同语义参考核执行百万帧双栈对账；在 ≥32 GiB 节点零重构运行 `bazel build` 即可闭合原生 `MirFile` 链 |
| **L4 硬件降级与物理综合** | `mir2hdl` + `Yosys` + `nextpnr-ecp5` / `Vivado` | **由翻译确认与门级 LEC 闭合** | 每次编译自动生成 `miter_equiv.sv` 跑 `SymbiYosys`；综合后跑 Yosys `equiv_induct` 门级 LEC；20 处变异测试 100% 击杀；严禁手改生成 RTL |
| **L5 物理芯片与外围传输** | FPGA 硅片 + AXI/PCIe 外壳 + 宿主机调用方 | **物理与外围 TCB** | 宿主机强制 `validate_host_requires` 守卫 + 8-bit 奇偶校验 + 硬件域上界双重 Fail-Safe + 上电 BIST 门锁 + `adjudicate_with_failsafe` 毫秒级热切回 x86 参考路径 |

---

## 三、物理板卡交接与上线前待办（Board Handoff Runbook）

在获得物理 FPGA 板卡（Lattice ECP5 开发板或 Xilinx UltraScale+ / AWS F2 实例）后，按以下顺序收官原手册第 085、087、088、090–092 步：
1. **Lattice ECP5 实板**：直接烧录 `fpga/build/legal_engine_core_k3.bit`（校验 SHA256 `6d729a70...`），读出 `bist_done=1, bist_pass=1`。
2. **Xilinx UltraScale+ / Vivado**：导入 `rtl_out/legal_engine_core.sv`、`rtl_out/legal_engine_core_axi_wrapper.sv`、`rtl_out/legal_engine_core_bist_top.sv` 与 `fpga/xilinx_ultrascale_plus.xdc`，开启 `DONT_TOUCH` 防止不安全跨界重定时，执行综合、布局布线、带 `.sdf` 后仿与功耗热分析。
3. **72 小时双栈影子烤机**：通过 `crates/legal_ref_x86::adjudicate_with_failsafe` 对接 PCIe/AXI-Stream 驱动，持续记录 `AuditTrailRecord`（含 `spec_hash_prefix`、`bitstream_hash_prefix`、`clause_id`），确认零偏差且故障注入可毫秒级切回 x86 备路。
