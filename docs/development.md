# 开发指南

本仓库包含 MuxRelay 的前后端源码、数据库初始化结构和发行工具。业务合同见 [API](api.md) 与[架构](architecture.md)，安装和实例配置见[部署文档](../deploy/README.md)。以下命令均在仓库根目录执行。

## 项目结构

| 目录 | 职责 |
| --- | --- |
| frontend/ | Vue 管理端，独立依赖与锁文件，分层与界面约定见[前端开发](../frontend/README.md) |
| backend/apps、backend/crates | Rust 入口与业务 workspace |
| backend/migrations/ | 数据库初始化与后续迁移，规则见[迁移说明](../backend/migrations/README.md) |
| scripts/ | 固定版本 Veil 源码准备及补丁 |
| deploy/ | 经审阅的容器、安装器与配置模板 |
| release/、.github/ | 版本元数据、发行脚本与 CI |
| licenses/ | 第三方组件的许可证与 NOTICE |

## 环境与准备

Node、Rust 和构建镜像版本由 `.github/scripts/toolchains.rb`、`backend/rust-toolchain.toml` 及容器配置核对；pnpm 版本以 `frontend/package.json` 的 `packageManager` 为准。数据库使用 PostgreSQL 18 和 Redis 8。

Rust 使用仓库固定的已验证版本，开发、CI 与发行构建保持一致。新版本发布不构成升级要求；遇到安全、兼容或编译器问题时再安排升级并验证。依赖沿用锁文件和安全审计，普通版本更新按需采用。

~~~bash
pnpm --dir frontend install --frozen-lockfile
sh scripts/prepare-veil.sh
~~~

Windows 使用 PowerShell 7 入口：

~~~powershell
pwsh -NoLogo -NoProfile -NonInteractive -File scripts/prepare-veil.ps1
~~~

Veil 准备脚本取得固定上游提交并应用仓库补丁，输出到 `.deps/veil`。编译时设置 `VEIL_SKIP_UI_BUILD=1`，不构建 Veil 自带的管理界面。

从 `deploy/config.example.yaml` 创建 `deploy/config.yaml`（不提交），配置独立的数据库、Redis、管理员初始密码和 `host.timezone`。配置中的相对路径以该文件所在目录为准，源码运行时静态目录为 `../frontend/dist`。

个人启动器、验证记录和环境脚本放在 `.local/`。实例配置、运行数据、密钥、日志和依赖缓存不进入提交或 Docker 上下文。

## 源码运行

准备好空的 PostgreSQL、Redis 和实例配置后，在两个终端分别执行：

~~~bash
VEIL_SKIP_UI_BUILD=1 cargo +1.100.0 run --manifest-path backend/Cargo.toml -p muxrelay --locked
pnpm --dir frontend dev
~~~

Vite 使用 `5173` 端口，管理请求通过 `/dev` 转到 `127.0.0.1:8080`；OpenAI、Anthropic 和 WebSocket 客户端直接访问后端的 `/v1`、`/claude`。同一套数据只启动一个后端实例。备份功能需要与数据库服务端主版本一致的 `pg_dump`。

## 轻量检查

~~~bash
pnpm --dir frontend typecheck
VEIL_SKIP_UI_BUILD=1 cargo +1.99.1 check --manifest-path backend/Cargo.toml --workspace --tests --locked
git diff --check
~~~

`cargo check --tests` 只编译测试，不运行。开发 profile 关闭 debug 和 incremental。

## 后端测试

测试使用本机模拟的上游服务，不需要真实账号。涉及存储的测试需要一套**专用**的 PostgreSQL 18 和 Redis 8（临时密码），不要连接业务实例。

```bash
sh scripts/prepare-veil.sh
export VEIL_SKIP_UI_BUILD=1
export RUST_MIN_STACK=16777216
export MUXRELAY_TEST_DATABASE_URL='postgres://muxrelay_test:<password>@127.0.0.1:<port>/muxrelay_test'
export MUXRELAY_TEST_REDIS_URL='redis://:<password>@127.0.0.1:<port>'
export CI=true
cd backend
cargo +1.99.1 test --workspace --all-features --locked --no-fail-fast -- --test-threads=8
```

- 地址和密码换成自己的，URL 中的特殊字符做百分号编码。真实凭据不写进仓库或测试报告
- 备份测试还需要与服务端版本一致的 `pg_dump` 和 `psql`
- **必须设置 `CI=true`**：缺少测试数据库地址时直接报错；不设置时存储测试会被跳过，结果不算完整通过
- 测试在数据库中创建独立 schema 并自行清理，备份恢复测试另建临时数据库
- 定位单个问题可以按包名或用例名筛选；复现完整 CI 使用上面的 workspace 命令

| 范围 | 覆盖内容 |
| --- | --- |
| Core | 鉴权、权限范围、路由、发送边界、失败分类、预算、取消、租约释放、计费 |
| Codex | HTTP / SSE / WebSocket、续接与会话亲和、故障代理避让、模型目录缓存、OAuth、额度、账号身份隔离 |
| Claude | 密钥和版本准入、各原生入口的权限与 Veil 检查、请求体上限、模型分页、账号撤销与封禁、5 分钟 / 1 小时缓存计费、未定价模型 |
| Veil | 首次初始化、重启复用、映射按密钥隔离、数据卷不完整时拒绝启动、控制面请求经过 Veil |
| 管理与存储 | 历史记录中的名称和邮箱快照、双供应商查询、密钥自助查询隔离、事务与并发写入、备份恢复、保留期、Redis 冷却与 ACL |
| 架构 | 模块依赖方向、模块边界、配置与后台任务生命周期 |

编写测试的约定：

- 测试描述当前业务规则。删除功能时一并删除其专属测试；不为通过 CI 放宽断言、跳过用例或降低生产代码约束
- 需要访问模块私有细节的单元测试放在独立的 `tests.rs`，通过私有的 `#[cfg(test)] mod tests;` 引入，不为测试把生产代码改成 `pub`
- 生产代码不根据是否处于测试切换实现
- 多供应商测试统一使用 Codex 和 Claude 两个供应商

CI 的后端质量任务（`.github/workflows/_quality.yml`）用 nextest 运行同一套测试：服务使用随机密码，并关闭 Redis 的 `default` 用户、以具名 ACL 用户再跑一遍 Redis 测试；测试集合为空直接失败；JUnit 和编译耗时报告保存为 Actions artifact。

编译通过、模拟测试通过和真实上游联调是三个层次，不能互相替代。报告结果时写明工具链版本、通过与失败数量、测试数据库是否启用、跳过的用例，以及尚未验证的真实账号或部署场景。

## 构建与发行

生产前端构建为 `pnpm --dir frontend build`，产物 `frontend/dist`；源码部署由后端提供静态文件和 History 路由回退。`deploy/Dockerfile` 从 `frontend/`、`backend/` 和 `backend/migrations/` 构建，Linux 发行包使用 `web/dist`。镜像和发行包都附带 `LICENSE`、`NOTICE` 与 `licenses/`。

CI 校验初始化 SQL 的冻结摘要，并执行测试、依赖审计与容器检查。类型和编译检查不能代替空库初始化与运行验收；发行流程见[发行指南](releasing.md)。
