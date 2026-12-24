# rattle2fpga-legal 深度演进施工文档（Lean 4 形式化评审合入与 22 项全栈修订版）

**SPDX-License-Identifier:** `LicenseRef-MITNC-1.1`  
**适用基线：** `rattle2fpga-legal`（结合 `21641c2c` 源码独立审计与 Lean 4 法律形式化交叉评审修订）  
**核心架构铁律：**
1. **硬件红线**：核心裁决通路严禁动态堆分配（Zero-Heap）、严禁无界递归、严禁浮点数；严格区分**证明层逻辑类型**（可保留 `Nat/Int/List` 归纳规约）与**执行层物理表示**（定宽 `BitVec`、有限状态机 FSM 及有界片上 BRAM）。
2. **禁止静默坍缩**：绝不搬运运行时动态法律解释器；绝不将“未知事实（缺证）”、“规则优先环/平级冲突”或“越界坏输入”静默默认坍缩为 `Permitted`（允许）或数值 `0`。
3. **三层证明分离与无原生公理污染**：`Nat/Int` 精确数学规格证明一次 → 定宽无溢出范围桥接证明一次（权威规格桥严禁依赖 `sorry` 或求解器原生黑盒公理如 `_native.bv_decide`） → 局部位向量与 RTL 等价性用独立 SMT/Miter 复核。

---

## 全景拓扑与演进矩阵（合入 P0 最小闭环与 22 项演进视图）

```text
[P0 最小闭环先行基线 (LUT/寄存器友好，零 BRAM / 零可变除法)]
  ├── P0-A: 破产费用不足无溢出减法判定 (`petition2` / 流式扣减，零扩展位进 DUT)
  ├── P0-B: 静态优先 DAG 激活掩码裁决器 + 已证 `/20` 96-bit 乘移位强度削弱
  └── P0-C: 2-bit 证据格 + 5-bit `YorumOzeti5` 按位 OR 解释摘要通道
                       │
                       ▼ (P0 跑通 AnTT -> Rattle -> 真实 MIR -> RTL -> 独立 Miter + Verilator 后展开全象限)
[象限 I: 法理与形式化语义 (.antt + .rt)]
  ├── T1: 2-bit 证据格 + 5-bit OR 解释摘要 & 非空收缩硬阻断保持 (纠偏原纯 Belnap)
  ├── T2: 静态优先 DAG + 激活掩码最大元冲突检测 (替换原假 `ruleset_consistent`)
  ├── T3: 精确整数舍入 (`r` vs `d - r` 防溢出) 与分阶段违约补救 (CTD) 状态槽
  ├── T4: 资金分摊守恒：`payouts + dust + surplus = pool` (法定授权下方启用最大余数)
  ├── T5: 双时间轴与从旧兼从轻 (`event_time` vs `eval_time`)
  ├── T6: 霍菲尔德权利-义务对偶静态检查
  ├── T7: 独立举证责任表 (`BurdenRule` 按程序阶段定向推定)
  └── T8: 有界关联图谱与股权穿透定宽矩阵计算
                       │
                       ▼ (显式边界拒收门禁 + 互斥证明与定宽桥下传 `mir2hdl`)
[象限 II: 验证型硬件编译器 (mir2hdl Rust Passes)]
  ├── C1: 真实 MIR AST 降级 + **带独立降级证书白名单**的常数乘移位 & 自动流水切分
  ├── C2: **物理接口越界显式拒收 (`InputGuard`)** + 内部通路 `requires` 契约位宽窄化
  ├── C3: 跨法条公共子表达式消除 (CSE) & 互斥掩码驱动 One-Hot MUX (`$onehot0` 断言)
  ├── C4: 5-bit 解释摘要 + 规则/证据 ID 侧带输出 (Proof-Carrying Verdict)
  ├── C5: 算法骨架与片上 BRAM 参数表剥离   ├── C6: 进位保留加法树 (CSA) / 流式扣减链
  └── C7: 定点十进制缩放 / BCD 直算原语
                       │
       ┌───────────────┴───────────────┐
       ▼                               ▼
[象限 III: 验证自动化与安全防御]      [象限 IV: FPGA 微架构与线上高可靠]
  ├── V1: 恒定时间防侧信道不干扰证明    ├── M1: 128-bit BRAM 状态槽 + 同实例 RAW 旁路前递
  ├── V2: `.vcd` 反例波形反译法学案例书 ├── M2: 快慢双通道分流 + ROB 保序提交架构
  ├── V3: 随机法条差分模糊轰炸器        └── M3: 零点新法单拍原子热切换 & 自动三模冗余(TMR)
  └── V4: **锚定未优化精确规格**的独立翻译确认 Miter (防同源错误自欺)
```

---

## 第零阶段（P0 最高优先级）：三大异构最小算例端到端闭环

在引入片上 BRAM 状态机、动态变量分母与多人排序网络之前，必须先用以下 **3 个纯组合/浅流水、形态互补的最小算例**打通 `精确规格 (.antt) → 定宽无回卷桥接引理 → Rattle (.rt) → 真实 MIR → mir2hdl (.sv) → 独立参考 Miter + Verilator 逐周期对账`：

1. **P0-1：破产费用不足无溢出减法判定（源自 `CnLaw.EstateProRata.petition_iff` 硬件化改写）**
   * **数学本质**：判断资产 `assets` 是否小于同顺位费用之和 `fee0 + fee1`。若直接计算 `fee0 + fee1`，在 `u64` 下遇到 $(2^{64}-1) + 1$ 会回卷为 `0` 导致严重误判；硬件 DUT 内也不应引入 65 位大整数加法器。
   * **零溢出定宽改写**：
     ```rust
     #[total]
     pub fn petition2(assets: u64, fee0: u64, fee1: u64) -> bool
         ensures { result == (nat(assets) < nat(fee0) + nat(fee1)) }
     {
         if assets < fee0 { true } else { (assets - fee0) < fee1 }
     }
     ```
   * **验收双轨定理**：在 `.antt` 中完成纯算术归纳桥接证明 `petition2_nat`（不依赖 SMT 原生黑盒公理），辅以 65 位零扩展 `BitVec` Miter 对照（覆盖 `100 vs 60+40 -> false`、`99 vs 60+40 -> true`、`$2^{64}-1$ vs $(2^{64}-1)+1$ -> true`）；推广至固定 $N$ 笔费用时采用流式逐笔扣减并锁存不足标志。
2. **P0-2：静态优先 DAG 掩码裁决器 + `/20` 精确强度削弱闭环**
   * 淘汰单枚举返回值的伪一致性证明，落地 `active` / `dominates` / `winners` 位向量裁决与现有 `MirLoweringLemmas.antt` 中 `/20` 的 96 位中间积强度削弱证明，在接口层完整核对 `(status, modality, clause_id, amount, fault)` 及 `valid-ready` 握手序列。
3. **P0-3：2-bit 证据输入 + 5-bit `YorumOzeti5` 按位 OR 解释摘要闭环**
   * 落地双轨证据合并与 5 位解释摘要归约树，硬件显式区分 `UniqueVerdict / Conflict / PendingReview / NoApplicableRule / InputRejected`。

---

## 第一象限：计算法学形式化理论层施工（AnTT + Rattle 契约）

### 模块 T1：2-bit 证据格、5-bit 按位 OR 解释摘要与解释集收缩单调性（融合 `TrLaw` 与 `LexKernel`）

* **评审纠偏**：单纯的 Belnap 四值真值表不足以区分“事实缺失”、“开放裁量要件”与“规范空白”；且法律结论并非永远不可翻转（当新证据推翻法定推定或触发上位豁免时结论会合法改变）。必须**把底层证据支持度与上层法律解释摘要拆开**。
* **两层硬件友好编码（`contracts/open_texture_summary.antt`）**：
  1. **底层 2-bit 证据格（`Evidence : BitVec 2`）**：`bit 0` = 存在支持证据，`bit 1` = 存在反驳证据（`2'b00` Neither/缺证，`2'b01` TrueOnly，`2'b10` FalseOnly，`2'b11` Both/证据冲突）。多源证据合并仅需 2 颗 OR 门：`merge(x, y) = x | y`，满足信息膨胀性 `x & merge(x, y) == x`。
  2. **上层 5-bit 解释摘要（借鉴 `TrLaw.OpenTexture.YorumOzeti5`）**：将规则评估状态压缩为 **5 个布尔标记位**（满足、违反、开放裁量待审、事实缺失待补、规范/证据冲突）。多分支汇总**仅做 5-bit 按位 `OR`**（天然满足结合律、交换律、幂等律，无需为省 1 bit 去建高成本 13 态查找表）：
     $$\text{encode}(xs \mathbin{++} ys) = \text{encode}(xs) \mathbin{|||} \text{encode}(ys)$$
* **必证核心定理（`hard_block_refinement`）**：
  在同一法源版本与有效证据前提下，补充相容事实使可行解释集合非空收缩（$\emptyset \subset \text{Completions}(\text{new}) \subseteq \text{Completions}(\text{old})$，严防空集空真）；若旧状态下所有可行完成态均触发硬性阻断（`AllCompletionsBlocked old`），则补充事实后硬性阻断必然保持。若发生推翻旧事实、反证推定或法源变更，则不属于该 `Refines` 关系，硬件锁存 `PendingReview / Hold`（不得放行待复核），绝不将硬件锁存位冒充永久违法终局定性。

### 模块 T2：静态优先 DAG、激活掩码与规则冲突检测（融合 `CanTax` 与 `BihLaw`）

* **评审纠偏**：原 `legal_clause_model.antt` 中的 `ruleset_consistent` 仅证明了单一返回值枚举构造子互斥，**并未证明原始规则体系无矛盾**；且优先环（Priority Cycle）会导致所有规则互相压制消失，使普通一致性定理退化为“空真”；`Permitted` 也不能由“未命中禁止”自动默认推出，必须有显式封闭世界假设或法定兜底条款依据。
* **落地方案（`contracts/defeasible_dag_mask.antt`）**：
  废除全局强行排序的 `if-else`，采用编译期固定规则数 $N$ 的**静态优先关系 + 激活位掩码 + 最大元存活判定**：
  * `active(f : FactFrame) -> BitVec N`：当前事实帧命中的所有候选规则掩码。
  * `dominates(j : Fin N) -> BitVec N`：离线核定、有明确法源依据（如 `notwithstanding`、`subject to`、特别法、上位法，不可仅凭日期或位阶机械全序化）能合法压制规则 $j$ 的规则集合（须显式核定优先闭包是否允许经由未激活中间节点传递）。
  * `survives(a, j) := a[j] && ((a & dominates[j]) == 0)`，完全展开得到存活胜者掩码 `winners : BitVec N`。
  * **四态显式裁决状态（`VerdictStatus`）**：
    * `active == 0` $\rightarrow$ `NoApplicableRule`（无适用规则，与“有规则但全被压制”严格区分）；
    * `active != 0 && winners == 0` $\rightarrow$ `ConflictCycle`（激活规则形成优先环互相咬死）；
    * `winners` 非 One-Hot（多于 1 位为 1 且结论不相容） $\rightarrow$ `UnresolvedConflict`（平级规范冲突）；
    * `winners` 严格 One-Hot $\rightarrow$ `UniqueWinner`（唯一合法胜出裁决）。
* **必证定理**：`resolver_refines`（掩码求值与参考图语义在空集/冲突/唯一胜者上完全等价）+ 合法定义域内每条业务分支的独立**非空可达见证（Non-vacuity Witness）**。

### 模块 T3：防溢出法定整数舍入与反违约补救（CTD）有界状态槽（融合 `CzLaw` 与 `CanonLaw`）

* **落地方案**：
  1. **防 `2*r` 溢出的法定舍入（`contracts/statutory_rounding.antt`）**：金额一律采用最小货币整数单位（分）；仅在法源、合同或会计准则明文规定时启用银行家舍入（其余按法定口径采用向下截断或如捷克税法 `CzLaw` 的向上取整）。比较余数时**严禁用 `2 * r > d`**（会触发 `u64` 溢出），改写为无溢出等价形式：
     ```lean
     -- 前提已证: d > 0, r < d, numerator = q * d + r; 若进位需满足 q < 2^64 - 1
     def roundHalfEven (q r d : BitVec 64) : BitVec 64 :=
       if (r > d - r) || (r == d - r && q.getLsbD 0) then q + 1 else q
     ```
     （注：负数金额须单独定义舍入方向与最小负数边界，严禁直接套用无符号公式；多次取整与单次取整的 1 分钱分歧须如 `IncomeTaxRoyaltyRounding` 显式建模）。
  2. **保留违约历史的 CTD 单步状态机（`contracts/ctd_state_slot.antt`）**：借鉴 `CanonLaw.TemporalStateMachine` 的显式 `step` 单步不变量归纳（芯片内只跑单帧转移，`List EventFrame` 轨迹仅存在于离线归纳证明 `replay_safe` 中，绝不把偏好世界枚举搬进芯片）：
     * 阶段枚举：`primaryPending | breached | curePending | cured | escalatable | review | closed`。
     * **关键法理约束**：`cured`（限期内补救完成）仅依规豁免指定的次生处罚，**严禁擦除 `breachedEver = true` 首要违约历史标志**（把事实历史与处罚权限拆开）。
     * **防溢出期限计算与幂等防重**：严禁用绝对日期盲加 $N$（改在确认 `now >= start` 后比较 `now - start <= N`，复杂自然月/工作日/送达顺延由已核定日历表输入，绝不将 FPGA 时钟周期当作法律日）；状态槽记录 `eventSequence` 防止报文重传重复触发。

### 模块 T4：【重点纠偏】多方资金分摊守恒定律：显式尾差输出 vs 法定授权最大余数

* **评审纠偏**：核对 `CnLaw.EstateProRata` 与 `CnLaw.Kernel.Allocation` 后明确——在破产清偿与税费分摊中，**不能为了工程平账方便擅自把尾差塞给最后一人，也不能在无明文法源授权时默认强推最大余数法（Hamilton Method）**。
* **双模式分级落地方案（`contracts/pro_rata_conservation.antt`）**：
  * **基础权威模式（默认必选，零排序网络开销）**：给定资金池 `pool` 与同顺位核定债权列表 `claims`（总额 $W = \sum w_i$，实际可分配额 $\text{paid} = \min(\text{pool}, W)$，$W=0$ 走显式空组状态），逐项向下取整计算 $q_i = \lfloor \text{paid} \cdot w_i / W \rfloor$，**原样显式输出三元组 `(payouts, roundingDust, surplus)`**，其中：
    $$\text{roundingDust} = \text{paid} - \sum_{i=0}^{K-1} q_i,\quad \text{surplus} = \text{pool} - \text{paid}$$
    严格证明三大守恒与边界属性（`allocation_conserved`）：
    1. $\sum_{i=0}^{K-1} \text{payouts}_i + \text{roundingDust} + \text{surplus} = \text{pool}$（严禁将 `paid` 与 `pool` 混算重复计入）；
    2. $0 \le \text{roundingDust} < K$（尾差严格小于参与分配笔数）；
    3. $\forall i,\ \text{payouts}_i \le \text{claims}_i$。
  * **扩展授权模式（仅在法源/合同明文授权最大余数分配时启用）**：启用 `(r_i 降序, 核定稳定平局索引)` 分配前 `roundingDust` 分钱，证明 $\sum a_i = \text{paid}$ 且 $q_i \le a_i \le q_i + 1$。
  * **定宽防回卷红线**：两个 `u64` 相乘精确中间积需 `128-bit`（或在接口层硬性拒收超界乘积输入）；**绝不允许把模 $2^{64}$ 溢出回卷后的等式冒充为货币守恒**。

### 模块 T5–T8：双时间轴、霍菲尔德对偶、独立举证责任表与有界穿透

* **T5 双时间轴与溯及力（`bitemporal_lex_mitior.antt`）**：事件帧携带 `effective_time`（行为发生）与 `observed_time`（审理/证据到达），跨新旧法校验“从旧兼从轻”，乱序时间戳进入 `review` 状态。
* **T6 霍菲尔德对偶检查（`hohfeld_duality.antt`）**：编译期静态校验多方合约中 `Claim <-> Duty`、`Immunity <-> Disability` 对称性。
* **T7 独立举证责任规则表（借鉴加拿大 `Bill C-22 SectionEight`）**：将举证主体、待证争点、程序阶段与证明标准解耦为定宽结构 `BurdenRule { issueId: u16, liableSide: u2, stageId: u8, standardId: u8, presumptionId: u16 }`，输出 `established | rebutted | pending | conflict` 并保留法定推定来源 ID（同一证明门槛在不同许可/抗辩阶段举证方可能翻转）。
* **T8 有界关联图谱穿透（`bounded_ownership.rt`）**：定长邻接矩阵 + 深度上限可证明的固定展开（未收敛或超容量显式报错拒算，严禁无界遍历）。

---

## 第二象限：验证型硬件编译器层施工（`mir2hdl` Rust 后端）

### 编译器前端语法与类型红线：证明层可留 vs 执行层严禁（硬件综合毒药清单）

`mir2hdl` 的可综合门禁（Synthesizability Gate）必须在编译期单态化与擦除证明项后，彻底拦截运行时动态残留：

| 源码常见高阶写法 | 证明层（`.antt`）策略 | 执行层（`.rt` -> `mir2hdl`）强制替代方案 |
| :--- | :--- | :--- |
| `List` 动态拼接 / `map` / `filter` | 允许用于轨迹归纳（如 `replay_safe`） | 静态定长数组 `[T; N]` + 有效位掩码 `BitVec N` + 定界流式扫描 |
| 无界递归 / 动态不动点求解 | 允许归纳定义参考语义 | 深度上限已证的静态展开或有界周期 FSM；未收敛输出显式 `Fault` |
| 高阶闭包 `Rule.cond` / `Quotient` | 编译期消解或仅用于证明擦除 | 编译期完全单态化并内联为固定 AST；严禁运行时函数指针/闭包对象 |
| 任意精度 `Nat / Int / Rat`、动态 `gcd` | 保留作为第一层精确算术黄金基准 | 定宽 `BitVec`、有界中间位宽（如 96/128-bit）与显式越界拒收门禁 |
| `String` 规则名、动态字典、异常 IO | 禁止进入内核裁决规约 | 定宽整数 `RuleID (u16)` / 只读 ROM 表；错误与未知走显式状态位 |

### 模块 C1：真实 MIR AST 降级与**带独立证书白名单**的常数乘移位 Pass

* **评审排雷**：当前 `mir2hdl/src/codegen.rs` 中的 `MulShiftConst` 实际落到了专门写死的 `/20`（`comb_surcharge_div20`），而 `MirExpr` 尚无通用变量乘除法节点。**绝不能因为枚举名叫 `MulShiftConst` 就宣称支持任意常数除法！**
* **施工要求（`mir2hdl/src/{ir.rs, const_div_cert.rs, autopipe.rs}`）**：
  1. 建立从 Rattle 真实编译产出的 MIR 到 `RtlDfg` 的桥接器。
  2. **证书绑定式强度削弱**：每一个常数除数 $D$（如 `/20`、`/10000`）的魔数参数 $(M, W_{\text{mid}}, \text{shift})$ 必须配对一份类似 `MirLoweringLemmas.antt` 的位宽上界与精确等价引理（例如 `/20` 的 96 位中间积证明）；`codegen.rs` 遇到未注册有效降级证书的除数或未支持的通用变量除法时，**必须在编译期直接 `Err` 阻断构建**，严禁静默回退或生成未验证近似电路。

### 模块 C2：【重点纠偏】物理边界显式拒收门禁（`InputGuard`）+ 内部契约位宽窄化

* **评审排雷**：**绝不能把 Rattle 源码里的逻辑前置条件 `requires { delay_days <= 3650 }` 当作物理世界已经核验过的合法输入！** 如果芯片入口不设防就直接按契约砍掉高位连线，外部 PCIe/AXI 总线传入的超界脏数据（如 `delay_days = 4097`）、过期规则版本号或非法枚举编码就会被静默截断伪装成合法小数值。
* **两段式安全窄化架构（`mir2hdl/src/bitwidth_narrow.rs`）**：
  1. **芯片外围全位宽物理守卫（`InputGuard` 硬件拒收层）**：
     在顶层输入端口保留原始物理总线全位宽（如 `64-bit`），将所有 `requires` 契约上界、非零分母约束、枚举合法域与 `rule_version` 校验自动综合为并行边界比较器电路：
     ```systemverilog
     wire guard_ok = (in_delay_days <= 64'd3650) && (in_tax_bps <= 64'd10000) && (in_version == EXPECTED_VER);
     ```
     一旦 `!guard_ok`，硬件在当拍/出口**显式置位 `out_status = STATUS_INPUT_REJECTED` 并拉高 `out_fault`**，严禁产出业务放行或金额结果。
  2. **守卫后方内部数据通路窄化（Interior Narrowing）**：
     仅在通过 `InputGuard` 门禁之后的内部运算网表中，利用区间抽象解释将 `in_delay_days` 安全切片窄化为 `12-bit`、将 `in_tax_bps` 窄化为 `14-bit`（省去内部多级流水线触发器、比较链与级联 DSP 开销）。
  3. **Miter 验证口径**：SymbiYosys 不仅要验证 `guard_ok == 1` 时窄化通路与 64 位全宽通路输出 100% 一致，还要验证 `!guard_ok` 时 `out_fault` 100% 触发且不污染有状态 BRAM 槽位。

### 模块 C3：公共子表达式消除（CSE）与可证明互斥 One-Hot 多路器

* **施工要求（`mir2hdl/src/cse_onehot.rs`）**：
  1. 对多条规则共享的原子条件比较做结构化哈希去重（CSE）。
  2. 现有 `codegen.rs` 生成的 `if / else if` 即使条件在数学上互斥，综合器也未必总能自动平衡延迟树。新增 `VerifiedOneHotMux` 降级模式：仅当模块 T2 已导出存活掩码或互斥完备证明（如五模态选通 `out = !J`, `exempt = J & E`, `deny = J & !E & H & D`, `oblige = J & !E & H & !D`, `permit = J & !E & !H`）时，发射并行扁平的 One-Hot 归约或 `unique case (1'b1)`，并强制绑定内联 SVA 断言 `assert property ($onehot0(winners));`；任何冲突、缺证、越域走独立状态编码，绝不落入默认 `0 -> Permitted` 分支。

### 模块 C4–C7：5-bit 摘要侧带输出、BRAM 参数表剥离、流式扣减/CSA 与十进制原语

* **C4（解释摘要与审计侧带）**：芯片每拍固定输出 `5-bit YorumOzeti5` 摘要 + `winners` 规则掩码 + `SPEC_HASH`；完整法律条文与长文本证据链保留在宿主机侧带审计账本中按 ID 关联回放。
* **C5（参数表剥离）**：带单调性硬件校验守卫的片上 BRAM 阈值配置表，非法乱序配置拒绝切换生效。
* **C6（防溢出流式扣减与 CSA 加法树）**：多笔费用充足性判定优先降级为 `petitionN` 流式扣减锁存链（零溢出风险）；确需多额汇总且位宽受界已证时降级为 Carry-Save 加法树。
* **C7（十进制缩放算子）**：提供经独立规格验证的定宽十进制基点运算原语。

---

## 第三象限：形式化验证自动化与安全防御层施工

### 模块 V4：【最高安全门禁】锚定未优化精确规格的独立参考 Miter（防同源错误自欺）

* **评审排雷**：如果 `MIR → RTL` 等价性检验（Miter）所用的黄金参考模型与优化后的 RTL 电路共用了同一套带 Bug 的算法（例如两边都用了未防溢出的 `u64` 加法、或共用了同一个写错的魔数常量），Miter 依然会全绿通过！
* **硬性施工准则（`sim/independent_miter.sby` & `mir2hdl/src/cert_emit.rs`）**：
  1. **参考端与实现端必须异构解耦**：RTL 优化电路（如魔数乘移位、契约窄化位宽、减法改写）的对偶参考端，必须是**未经同类优化的原始宽位宽精确规格电路**（例如用 65-bit/128-bit 零扩展精确算术表达的 `Nat` 语义桥，如 `petition2` 中用 65 位加法做验证器参考，而 DUT 内部仅跑 64 位条件减法）。
  2. **全字段与握手序列全量比对**：Miter 与 Verilator 对账必须同时锁定全输出字段（`verdict_status`、`modality`、`clause_id`、`amount`、`dust/surplus`、`summary_5b`、`fault_reject`）以及 AXI `valid-ready` 背压事件序列，严禁只比对单一金额或模态字段。

### 模块 V1–V3：防侧信道不干扰证明、`.vcd` 波形反译法学案例书与差分模糊测试

* **V1（恒定时间不干扰）**：双副本自合成证明控制流握手拍数与机密金额/豁免命中路径无关。
* **V2（`.vcd` 反译案例报告）**：将 Bitwuzla 抓出的反例波形自动解码为包含金额（元/分）、5 位解释摘要状态与冲突规则对的法学可读 Markdown 报告。
* **V3（差分规则 Fuzzer）**：随机生成边界值（重点轰炸 `0`、`1`、`d - r` 临界点、`$2^{64}-1$`、优先环与越界脏输入），执行精确 `Nat` 参考解释器 vs Verilator RTL 百万帧对账。

---

## 第四象限：FPGA 微架构与线上高可靠层施工

### 模块 M1：128-bit 定宽义务状态槽与多异常防护 BRAM 流水线

* **落地方案（`mir2hdl/src/stateful_bram.rs`）**：
  * 按模块 T3 的 `StateSlot` 封装 **128-bit 对齐片上 BRAM 状态槽**（含 `phase: 3b`、`breachedEver: 1b`、`cureStartDay: 32b`、`cureDeadlineDay: 32b`、`ruleVersion: 16b`、`eventSequence: 32b`、`valid: 1b`）。
  * **五大硬件冒险全闭环**：
    1. **同实例背靠背读写冲突（RAW Hazard）**：配置多级流水线前递旁路网络（Forwarding Network）；
    2. **AXI 背压重复提交防护**：仅在 `in_valid && in_ready && !fault` 握手成功拍推进状态写回；
    3. **报文重传幂等性**：核对 `eventSequence`，重复序列号幂等返回不二次扣减或推进处罚；
    4. **槽位耗尽保护（Capacity Exhaustion）**：并发活跃义务数超 BRAM 容量上限时显式返回 `STATUS_CAPACITY_EXCEEDED`，**严禁静默哈希覆盖活跃义务槽**；
    5. **时间戳乱序拦截**：观测到逆序业务时间直接转入 `review` 冻结态。
  * **验证边界纪律**：用 BMC 搜反例、用 `k-induction` 核验单步安全不变量（`step_safe`）；系统活性（Liveness）需额外声明公平调度与有效事件到达假设，绝不单凭安全性断言宣称活性已证。

### 模块 M2 & M3：快慢双通道 ROB 保序、零点原子切换与三模冗余（TMR）

* **M2（按需演进）**：仅在后续综合与静态时序分析（STA）报告证明单核吞吐或复杂清算周期确系瓶颈时，引入无状态快通道 + 多拍清算慢通道与 ROB 保序缓冲区（在未跑实际器件综合前，不对逻辑门数、最高主频与功耗做空头许诺）。
* **M3（高可靠切换与容错）**：新旧法版本按纪元时间戳边界单拍原子切换（旧版本未结状态槽依据 `ruleVersion` 走T5过渡期规则，不强行跨版本抹平）；关键锁存器支持 `--fault-tolerant=tmr` 三模冗余多数表决插桩与单粒子翻转（SEU）故障注入形式化验证。

---

## 五大长期验收定理签名（仓库核心形式化资产清单）

所有 `.antt` 规格演进围绕以下 5 条高价值定理收敛（权威证明分支严禁混入 `sorry` 或未审计的原生黑盒公理）：

1. **`resolver_refines`（优先闭包掩码编译等价）**：`WellFormed graph -> Admissible input -> decode(evalMask graph input) == evalReference graph input`（完整保留空集、优先环冲突、平级冲突与唯一胜者，配齐合法域可达见证）。
2. **`allocation_conserved`（分摊算术严格守恒）**：`ValidAllocationInput pool claims -> sumNat r.payouts + r.dust + r.surplus == pool /\ (forall i, r.payouts[i] <= claims[i])`（配第二层定宽累加无回卷桥接证明）。
3. **`summary_concat`（5-bit 解释摘要按位 OR 同态）**：`encode(xs ++ ys) == encode(xs) ||| encode(ys)`。
4. **`hard_block_refinement`（非空解释集收缩下的硬阻断保持）**：`Refines old new -> NonemptyCompletions new -> AllCompletionsBlocked old -> AllCompletionsBlocked new`。
5. **`step_refines`（有状态一步转移精化与不变量保持）**：同时锁定下一状态、当拍输出帧、异常/拒收状态码与事件提交次序的一致性。

---

## 修订后的五阶段施工排期（Execution Sprints）

| 阶段 | 核心施工模块 | 交付验收硬标准（未跑通前序门禁不跨阶段） |
| :--- | :--- | :--- |
| **Phase 0：三算例端到端最小闭环** | **P0-1 (`petition2`) + P0-2 (掩码+`/20`) + P0-3 (`5-bit OR` 摘要)** | 完成精确 `Nat` 规格 → 无原生黑盒公理定宽桥 → `.rt` → 真实 MIR → RTL → **异构独立参考 Miter** + Verilator 全字段与 `valid-ready` 周期对账。 |
| **Phase 1：物理边界拒收与证书化编译器** | **C1 + C2 (`InputGuard`+窄化) + C3 + V4** | 封堵 `MulShiftConst` 无证书除数漏洞；上线**接口全宽越界显式拒收 + 内部位宽窄化 Pass**；上线 `$onehot0` 并行裁决多路器与自动化异构 Miter 生成。 |
| **Phase 2：开放结构、举证表与显式尾差守恒** | **T1 + T2 + T4 (基础 `dust/surplus` 模式) + T7 + C4 + V2** | 全面替换假 `ruleset_consistent`；打通 `BurdenRule` 阶段举证推定表、精确防溢出舍入（`r` vs `d - r`）、分摊三元组守恒及 `.vcd` 反例转法学案例报告。 |
| **Phase 3：128-bit 状态槽与跨期 CTD 救济** | **T3 (CTD) + T5 + M1 + V1** | 落地保留 `breachedEver` 历史的 128-bit BRAM 状态槽，跑通同实例 RAW 旁路前递、重传序列号幂等、槽满拒收与恒定时间防侧信道不干扰证明。 |
| **Phase 4：动态比例清算、穿透与高可靠微架构** | **T4 (法定最大余数扩展) + T6 + T8 + C5~C7 + M2~M3 + V3** | 仅在目标器件实际综合与 STA 数据驱动下，按需扩展有界矩阵穿透、BRAM 参数表热切换、排序网络/FSM 动态分摊、快慢通道 ROB、TMR 容错与十万级 Fuzzer 回归。 |