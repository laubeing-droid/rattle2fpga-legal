# 开发者交接手册与常用验证命令速查（Step 098 Playbook）

## 一、一键验收命令清单

```bash
# 1. 环境与工具链自检
bash env/verify_avx2_toolchain.sh

# 2. 静态红线门禁（零 extern / Parser 陷阱 P-01~P-03 / 零 escape公理）
python3 tools/ci_gates.py

# 3. AnTT 黄金规约与硬件语义全量无缓存机器证明
bash tools/check_antt.sh

# 4. Rust 黄金参考核与 mir2hdl 编译器单元测试（含 10 项可综合负向门禁）
cargo test --release --manifest-path crates/legal_ref_x86/Cargo.toml
cargo test --release --manifest-path mir2hdl/Cargo.toml

# 5. 生成 K=2 级流水线 RTL 与形式化 Miter 证书
cargo run --release --manifest-path mir2hdl/Cargo.toml -- --stages 2 --out-dir rtl_out

# 6. SymbiYosys 形式化 Miter 等价性验证
(cd rtl_out && sby -f miter_equiv.sby bmc_miter)

# 7. Yosys RTL vs 4-LUT 门级逻辑等价性检查（LEC）
bash tools/run_gate_lec.sh

# 8. 20 处 RTL 形式化变异测试（目标 100% 击杀率）
python3 tools/mutation_test.py

# 9. 4 分片 100 万帧并行 Verilator 混沌反压对账与覆盖率采集
bash sim/run_parallel_sim.sh 4 250000 2

# 10. 上电自检（BIST）仿真验证
verilator --binary -Wall --Mdir sim/build/bist_dir rtl_out/legal_engine_core.sv rtl_out/legal_engine_core_bist_top.sv sim/tb_bist_check.sv --top-module tb_bist_check
sim/build/bist_dir/Vtb_bist_check

# 11. Lattice ECP5 真实布局布线、静态时序（STA）与确定性比特流打包
bash fpga/ecp5_synth_sta.sh 2 100 85k CABGA381
bash fpga/ecp5_synth_sta.sh 3 125 85k CABGA381

# 12. 字节级可复现构建与法规热更新闭环验证
bash tools/test_hot_update.sh
```

## 二、法条修订标准作业流程（Contract-First）

1. **先改黄金规约**：编辑 `specs_antt/src/LegalClauseModel.antt` 与 `crates/legal_engine/specs/Lib.antt`，补齐新条款的非空真可达性探针与无矛盾性定理，运行 `bash tools/check_antt.sh` 确认 0 错误、0 悬空洞。
2. **再改实现与 MIR**：同步更新 `crates/legal_engine/src/lib.rt`、`crates/legal_ref_x86/src/lib.rs` 及 `mir2hdl/src/ir.rs`，禁止引入 `extern`、堆分配或未经证明的常数除法。
3. **重生成 RTL 并闭合等价证明**：**严禁手改 `rtl_out/*.sv`**，必须通过 `mir2hdl` 重新生成并重跑 `sby` Miter、门级 LEC、20 处变异测试与百万帧 Verilator 对账。
4. **时序收敛回馈**：若目标 FPGA 出现 `WNS < 0`，通过 `--stages 3`（或在 `mir2hdl/src/codegen.rs` 新增寄存器切分级）自动重切流水线，再重跑步骤 3 全部证明。
