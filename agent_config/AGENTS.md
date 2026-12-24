# AGENTS.md — Google Antigravity Remote 多模型协同开发规范

本仓库遵循形式化验证优先（Contract-First）工作流，严禁未经修改或绕过 `.antt` 黄金规约直接生成未证明代码。

## 模型路由与额度最优策略

1. **Gemini Helium（主力长上下文/规约起草/日常证明迭代）**
   - 负责法条自然语言拆分、`.antt` 依赖类型草稿撰写、空真性（Vacuity）探针生成、100 步验收检查单核对与常规 Tactic 补全。
   - 利用其免费层级与更低输出 Token 消耗优势，承担 70% 以上的高频编译-证明循环。
2. **Gemini Neon（编译器后端与 RTL 代码生成）**
   - 负责 `mir2hdl` Rust Pass 编写、可综合 SystemVerilog 模板扩展、AXI4-Stream 封装生成与 Verilator C++ 协同测试台开发。
3. **Gemini Carbon（疑难归纳证明卡点与时序/SMT 反例深潜）**
   - 仅在 AnTT 复杂归纳引理卡死、SymbiYosys 抛出深层时序反例波形（`.vcd`）或 STA 关键路径违例需要重构流水线切分算法时调用。

## 强制红线（Agent Guardrails）

- **禁止弱化契约**：任何时候为了使构建变绿而删改 `ensures` 后置条件或添加 `admit`/`sorry`，视为严重违规。
- **零 `extern` 铁律**：`contracts/*.rt` 核心裁决包内严禁引入任何 `extern` 外部函数。
- **Parser 陷阱规避**：禁止在 `match` 字符字面量前加属性宏、禁止以 `spec` 作为末尾 Trait Bound、禁止使用 `impl Copy` 返回类型。
- **不可手改生成 RTL**：一切 RTL 时序或逻辑调整必须修改 `mir2hdl` 生成器并重跑 SymbiYosys 等价证明。
