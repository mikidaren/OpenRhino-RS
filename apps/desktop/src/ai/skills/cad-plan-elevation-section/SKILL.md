---
name: cad-plan-elevation-section
title: Construction Drawing Reconstruction | Plan, Elevation, Section
title_zh: 施工图建模｜平立剖校核
description: "Use when reconstructing or checking a building from CAD plans, elevations and sections."
description_zh: "用于依据 CAD 平、立、剖复建或复核建筑；本地引导，不自动写入工程。"
category: architecture
triggers: [平立剖校核, 施工图还原指南, CAD reconstruction checklist, construction drawing reconstruction]
---

## 中文
- 先核查文件与修订版本、工程单位、共同轴网、建筑朝向和 ±0。保留原坐标与源图元；导入预览明确列出代理对象、缺失图层、图块与无法配准的视图。
- 平面定水平位置、轴线和墙柱边界。剖面定楼面、层高、楼板上下边界与屋面结构。立面定外轮廓、退台、女儿墙、幕墙和窗台／窗顶；门窗表核对洞口编号、类别和尺寸。
- 天正/CAD 对象高度、默认挤出值、楼层间距都不等于单件墙、柱或窗的上下边界。不得用统一拉高、自动补板、复制典型层或忽略台阶来遮盖缺证据。
- 逐构件以视图、轴网、楼层与源图元 ID 对应。平立剖、门窗表冲突时列出差异，不擅自选一个；缺失进深、厚度、标高或宿主时，仅做带标签的参考体块／线稿，不算已还原。
- 确认证据后分批建可编辑几何；同层进同一楼层组，同类型且实际几何相同的构件共用图块定义，实例可独立移动。重开文件复核构件、轴网、四向立面和剖切，并验证移动与撤销。
- 本技能离线运行，只给核查步骤，不写几何、不上传图纸、不调用外部模型。没达到几何核验线的交付标记为参考或部分完成。

## English
- Establish the drawing revisions, units, shared grid, orientation and project ±0. Preserve coordinates and source entities, and list unsupported proxies, missing layers, block losses and views that could not be registered.
- Use plans for horizontal placement, grids and profiles; sections for story datums, slab faces and roof structure; elevations for envelope, setbacks, parapets, curtain walls, sills and heads. Reconcile opening sizes and IDs with the schedule.
- Nominal CAD object height, default extrusion and floor-to-floor spacing do not determine member bounds. Never hide missing evidence by stretching to the next floor, inventing slabs or copying a typical story.
- Match each target by view, grid, story and source entity ID. List conflicts instead of picking a side. Missing depth, slab thickness, Z or host stays a labeled reference, not completed geometry.
- Build editable objects in verified batches; group by story, reuse block definitions only where actual component geometry agrees, and test independent instance moves. Reopen the file and check grids, four elevations, sections and undo.
- This is an offline checklist: no document writes, uploads or model calls. Label anything not geometrically validated as partial or reference-only.
