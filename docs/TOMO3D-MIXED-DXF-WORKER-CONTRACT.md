# 混合 DXF Worker 接口草案（未接入）

**现状。** 普通 `readDxf` 把完整 `ArrayBuffer` 可转移地交给单任务 worker；
worker 解码并普通解析，回包后 worker 终止。App 目前只为 ≥1 MiB 的 DXF 走这条路。
现有 LINE-only 现场许可另外从 `File` 读取原始端点，不是共享同一 worker 的入口。
不要在普通读取回包后调用混合适配器，那既会再读一次，也会把曾测得 294–450 ms 的源审计搬进 UI。

## 最小方案

- 收到显式混合验证任务后，对选中文件只调用一次 `File.arrayBuffer()`，完成文件头核对后
  transfer 整块 buffer；主线程的 buffer 应已 detach。混合路径**不按 1 MiB 判断**，
  小文件也走 worker（11,103 条合成记录只有 0.72 MB）。worker 不可用则不给混合证明，
  不偷偷主线程计算，普通导入仍独立可选。
- worker 独占一个不可变快照。SHA-256 对这份确切字节计算；源 inventory 与普通解析
  共用一次解码。候选适配器内部已经调用普通解析，不可并排再调用普通 reader。
  生产优化可给 worker-local owned-buffer 入口消掉防御副本，但不得把空的 detached buffer
  交给回退逻辑或用另一次文件读取代替原快照。
- `prepare {sourceGeneration, requestId, buffer}`；回复只含关联 ID、短期见证令牌、
  匿名计数（如 LINE/ARC/TEXT）或机器可读拒绝原因。文件名、坐标表、文字、源 handle、原字节
  和散列留在本地 worker，不进日志/遥测/导出。原始含义和模型写入是另一个明确授权的流程，
  不混在本轮证据回包里。若后续需要选端点，主线程只回传临时令牌；worker 解析回本会话的
  源序号和首尾身份，从自己持有的源重新发出端点。**不要 structured-clone 适配器返回的
  source 对象或把 UI 传入坐标作为精确证据**，对象身份无法跨 worker。
- 未来 `review {sourceGeneration, draftRevision, requestId, endpoints, confirmedLength, layers}`
  只对当前源和草稿生成证据。取消、关闭、换文件、换工程、超时或崩溃：同步废除源代次，
  abort 并 terminate，释放缓冲和 session。换见证/比例/单位/图层：同步提升草稿修订，废掉
  旧 review 和 adoption；同一文件的只读 preparation 可以保留，不自动重新授权。
  每一次回包校验请求 ID/当前代次/修订；`await` 返回后和实际发布/提交前各重查。已经 resolve
  的 Promise 不能被随后到达的 abort 撤回，所以只依赖 abort 不够。
- 若后续要做应用，worker 的核验仍使用同一快照和本地解析对象，任何真正的场景结果应只在
  最终授权、双重 lease 校验后的内部应用消息发出；不根据匿名统计重建几何。这不改变现有只认
  严格 LINE 的产品入口，也不是给混合文件开启自动导入。

## 验收

`npm test -- src/cad/readDxf.test.ts src/cad/dxfWorkerOwnershipContract.test.ts`。
现有 reader 用可转移缓冲的合成 fake Worker 验证：单读、detach、终止；
强制“成功回复已 resolve、UI 仍在 await”同轮取消，不得发布证据。换档/文件/比例时伪造旧
成功包也不得发布，新包可通过。用真实混合适配器证明克隆后的对象不能充当绑定的源，
从 worker 所持源凭令牌重发端点才可继续。

未来真实 Worker 验收：测试专用延迟钩子固定住 A 回包，同时发 B、关闭文档或改比例后释放 A；
核对不出现旧证据/写入，A worker 已终止、B 只读一次、传完主线程 buffer 为 0，
并用 ≥11k 合成样本在 Chromium 检查主线程无源审计长任务。这个浏览器/应用接线尚未实施。
