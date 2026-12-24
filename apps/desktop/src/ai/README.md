# Legacy Desktop AI Directory — Frozen / 旧版前端 AI 目录（已冻结）

本目录中的 TypeScript AI 规划器、BYOK 供应商调用与图纸识别代码（`tomoAiEngine.ts`、`simpleBoxIntent.ts`、`paired-drawing-evidence/` 等）**现已冻结**，仅做阻断级缺陷维护，**严禁继续在此新增 Prompt、大模型调用、意图解析或 AI 识图功能**。

- **唯一 AI 归属仓**：[`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI) 负责全部 AI 规划、OpenCode/LLM 流式接入、Token 计量、构造知识库与参数化建筑提案。
- **本仓保留职责**：仅保留宿主 UI 外壳（`TomoAIPanel.tsx`）、只读/会话桥接（`desktopPlan.ts`）与受控原生预览/确认/单步撤销适配器（`exactAiActionV2.ts` 等），后续接入 `TOMOAI` `desktop-session/1` 后将逐步下线旧 TS 引擎。

---

Legacy TypeScript AI code in this directory is **frozen**. All new AI planning, provider integration, token metering, knowledge retrieval, and semantic drawing perception belong in [`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI). `OpenRhino-RS` retains only the host UI shell and controlled preview/confirm/undo bridges.
