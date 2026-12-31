# MuxRelay 项目约定

先核实当前代码和调用链，再做最小改动。当前任务与用户授权优先；本文件及项目技能不自动授权提交、推送、部署或发布。

## 导航

- 开发、排障、审查或文档任务可使用 [muxrelay-dev-guide](.agents/skills/muxrelay-dev-guide/SKILL.md)，按影响范围读取对应文档。
- 版本准备、发布流程或恢复任务可使用 [muxrelay-release](.agents/skills/muxrelay-release/SKILL.md)。准备方案不等于执行发布。
- 模块边界见 [架构](docs/architecture.md)，接口见 [API](docs/api.md)，界面见 [前端开发](frontend/README.md)，环境与命令见 [开发文档](docs/development.md)。

## 必须保持的业务边界

- OpenAI 与 Anthropic 的鉴权、额度、计费和流式协议按各自真实合同处理；统一展示不能抹平语义差异，未知数据保持未知。
- 能力标记、API 鉴权和后台执行需要闭合；不能只隐藏按钮。请求历史使用请求时的计费与额度观测，不用当前状态补造历史。
- Veil 作为进程内依赖，由 `scripts/prepare-veil.*` 准备固定版本与补丁。它的主密钥、映射及辅助账号凭据属于敏感数据，不输出或提交。
- 数据库使用 [backend/migrations](backend/migrations/README.md)：`0001_initial.sql` 是初始化基线，已发布或已应用的迁移保持原字节并追加后续迁移。外部数据导入另用独立脚本，不进入启动过程。
- 当前发行实现只支持 Linux amd64、arm64；main 构建维护 `latest`，正式版维护版本镜像、`stable` 和 `published`。发布前核对版本、镜像与更新源都指向本仓库，以实际发行记录为准。
- 实例配置、VPS 地址和私人部署拓扑不进入源码、发行资料或 Docker 上下文；deploy 与 scripts 只纳入已审阅的发行及构建文件。机器专属启动器、验收记录和虚拟机脚本放在 .local/，部署说明只维护通用样例。

## 修改与验证

- 遵守当前会话的代码发现工具规则；先查看工作区状态，保留无关改动和未提交原型。
- 新增 Rust 模块或测试前先核对 [main.rs](backend/apps/gateway/tests/main.rs) 和 [architecture.rs](backend/apps/gateway/tests/architecture.rs)。有 `foo.rs` 时，同名目录只允许 `foo/tests.rs`，由 `foo.rs` 通过私有 `#[cfg(test)] mod tests;` 引入。含生产子模块时用 `foo/mod.rs`，集成测试目录与文件布局须镜像对应生产模块。
- 复用已有业务实现和页面组件，不恢复已移除的互联共享或插件体系，不强制安装 CodeGraph 或外部技能。
- 解释非显然规则、并发及安全条件的注释随实现更新。文档在所属章节描述现状，不把排查记录写成长期合同。
- 前端使用 pnpm。Rust 开发／测试沿用关闭 debug 和 incremental 的 profile，可保留检查缓存；Windows 本地不做发行构建。
- 按任务授权和风险选择检查，不因技能自动运行测试、完整构建、服务或生产操作。已完成且仍适用的证据无需重复执行。
- 自审最终 diff 的调用方、失败恢复、凭据保护、配置和文档。独立审查只读；报告具体问题及未验证范围，不用个人风格偏好要求重写。
- 交付与 PR 说明实际改动、验证和限制，不把未执行写成通过。协作要求见 [CONTRIBUTING.md](CONTRIBUTING.md)。
