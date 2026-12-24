# rattle2fpga-legal

**Formally Verified Computational Law & Rattle-to-FPGA Hardware Lowering Architecture**  
**计算法学形式化验证与 Rattle 迁移 FPGA 硬件降级工程**

[![License: MITNC-1.1](https://img.shields.io/badge/License-MITNC--1.1-blue.svg)](./LICENSE)

`rattle2fpga-legal` implements a deterministic, machine-checkable pipeline for **Computational Law**—encoding statutory and compliance rules into dependent-type specifications (**AnTT**), verifying executable implementations in a hardware-synthesizable subset of **Rattle (`.rt`)**, and lowering verified compiler **MIR** into cycle-accurate **SystemVerilog RTL** for FPGA acceleration.

本项目面向**计算法学（Computational Law）**中的确定性合规与高吞吐规则裁决场景，将法定构成要件、道义逻辑与优先级规则在依赖类型证明助手 **AnTT (`.antt`)** 中形式化建模，使用 **Rattle (`.rt`)** 可综合硬件子集完成编译期契约验证，并从编译器中间表示（**MIR**）切入降级生成可综合 **SystemVerilog RTL**，配合 **SymbiYosys** 形式化等价复核与 **Verilator** 软硬件双栈对账，构建可审计回溯的硬件规则引擎。

---

## Architecture & Verification Pipeline | 核心验证与降级链路

```text
Statutory / Compliance Rules (法条与合规规则)
        │
        ▼
[1] AnTT Dependent-Type Specs (.antt)
    ├── Deontic modalities (Permitted / Obligated / Prohibited / Exempt / OutOfScope)
    └── Global consistency & non-vacuity theorems (无矛盾性与非空真可达性证明)
        │
        ▼
[2] Rattle Hardware-Synthesizable Subset (.rt -> Verified MIR)
    ├── Fixed-width integer/fixed-point encoding (avoids floating-point drift)
    ├── No heap allocation and no `extern` FFI in the core verdict engine
    └── Compile-time `#[total]`, `requires`, and `ensures` contract checking
        │
        ├──────────────────────────────┐
        ▼                              ▼
[3a] x86-64 Reference Backend    [3b] Custom FPGA Backend (`mir2hdl` + `hdl-model`)
     └── Golden Reference Binary      ├── Cycle-accurate synchronous FSM semantics
                                      ├── Latch-free SystemVerilog RTL + inline SVA
                                      └── AXI4-Stream / Valid-Ready backpressure control
        │                              │
        └──────────────┬───────────────┘
                       ▼
[4] Formal Equivalence & Dual-Stack Parity Verification
    ├── SymbiYosys + Bitwuzla (BMC, k-induction, Miter equivalence checking)
    └── Multi-threaded Verilator cycle-exact parity check against x86-64 reference
```

---

## Trusted Computing Base (TCB) & Scope Boundaries | 可信计算基与安全边界

Formal verification narrows the trust boundary of a legal rule engine, while physical synthesis and specification fidelity still require defense-in-depth engineering:

1. **Toolchain Status**: The formal verification compiler and type-checking toolchains target `x86-64 Linux` (`x86-64-v3 / AVX2`) without third-party security audits. High-stakes deployments must pair formal proofs with independent translation validation and shadow traffic parity checks.
2. **Specification Fidelity (Spec Bugs)**: Machine proofs check that an implementation conforms to its `.antt` specification, not that the formal specification faithfully captures legislative intent or open-textured legal standards. Core rules require dual-review sign-off paired with non-vacuity reachability probes.
3. **Compiler Frontend & Physical Synthesis**: Because the proof anchor sits at the **MIR** layer, the `.rt -> MIR` parser, the AnTT kernel checker, physical FPGA synthesis/place-and-route tools, and outer PCIe/DMA wrappers remain inside the **TCB**. This architecture mitigates those layers through:
   - Strict `Rattle-HW` syntax rules and zero `extern` FFI calls inside the verdict core;
   - Secondary formal verification of emitted SystemVerilog assertions (`SVA`) via `SymbiYosys + Bitwuzla`;
   - Cycle-exact parity comparison between the x86-64 reference binary and RTL simulation, alongside frame sequence and CRC32 checks at runtime.

---

## Quick Start | 快速开始

### Prerequisites

- **OS / ISA**: `x86-64 Linux` with `x86-64-v3` (`avx2`, `bmi1`, `bmi2`, `fma`) support.
- **Toolchain**: Rust (`cargo` / `rustc`), `verilator`, `yosys`, `symbiyosys` (`sby`), and `z3` / `bitwuzla`.

### 1. Verify Host ISA & Toolchain

```bash
git clone https://github.com/laubeing-droid/rattle2fpga-legal.git
cd rattle2fpga-legal
bash env/verify_avx2_toolchain.sh
```

### 2. Bootstrap Dependencies & Test `mir2hdl` Lowering Pass

```bash
bash env/bootstrap_env.sh
cd mir2hdl && cargo test
```

### 3. Run Formal Verification & RTL Parity Simulation

After generating `legal_engine_core.sv` via `mir2hdl`:

```bash
# Formal BMC & k-induction verification (requires SymbiYosys + Bitwuzla)
sby -f sim/equiv_check.sby

# Cycle-accurate streaming parity testbench via Verilator
verilator --binary -Wall --trace sim/tb_parity_check.sv legal_engine_core.sv
./obj_dir/Vtb_parity_check
```

---

## License | 许可协议

**MIT + No Capture License (MITNC-1.1)**  
`SPDX-License-Identifier: LicenseRef-MITNC-1.1` (Source-Available License; Not OSI Open Source)

Copyright (c) 2026 laubeing-droid.

This repository is licensed under the **MIT + No Capture License (MITNC-1.1)**. All text and data mining rights are expressly reserved against Excluded Parties (including entities imposing Asymmetric Research Restrictions or Asymmetric VIP Gating on general-purpose or foundation AI models, as defined in Section 2 of the license). See [`LICENSE`](./LICENSE) for the complete terms and conditions.

External toolchains and third-party dependencies remain subject to their respective licenses.