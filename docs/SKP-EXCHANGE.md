# TOMO3D：SketchUp 文件交换

- 在视口拖入 `.skp`，或运行 `ImportSKP` 选取文件。导入的是独立网格和曲线，不是可延续 SketchUp 组关系的原生工程，更不是精确 B-Rep。可在 Rhino 或 SketchUp 视图操作预设下使用，两者互不依赖。
- 网页版在本机浏览器 Worker 中解析，不上传模型。没有可导入几何时不改动场景或撤销历史。成功后镜头会对准本次导入，透视视图按构件实际大小取景，模型不平移。运行 `SelLast` 可重选本批可见、未锁的网格与曲线；一次撤销移除整批。受支持的图元仍可导入，同时检查跳过项及警告。
- 已验证 [Trimble SketchUp TestUp 测试模型](https://github.com/SketchUp/testup-2/tree/8d9c2acdb0d4a46f5e2cddc60a2fc4a0f67a09bd/tests) 中的真实 SKP：2021 模型两份以及一个版本标记 15.0 的盒体。不是所有版本和内容都已验证。
- 贴图只保留纯色外观；剖切面不导入。不要依赖 SketchUp 组、标签或可见性完整还原。默认限制 25 万顶点（含曲线）和 25 万三角形；精度不足的几何会跳过或报错，不默默移动远坐标。
- `ExportSKP` 默认写入 VFF 2021+；用 `ExportSKP Format=2017` 写入 Classic 2017。精确实体不会自动降级；如确实需要三角网格输出，显式运行 `ExportSKP TessellateExact=Yes`。导出内容是交换副本，完整的 TOMO3D 工程应另存。

## 复验

先构建 Web 版，再在已安装 Python Playwright 和 Chromium 的云端运行 `python tools/cad-smoke/skp_smoke.py 模型.skp --dist apps/desktop/dist`。可加 `--empty 空模型.skp`，验证拒绝空文件且不修改存档。脚本只在回环地址运行，不上传或提交样本。
