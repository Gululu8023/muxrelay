<!-- prettier-ignore -->
<div align="center">

<img src="frontend/public/favicon.svg" alt="MuxRelay" width="80" height="80" />

# MuxRelay

把多个 AI 订阅账号合成一个账号池，通过同一个网关分发给各类 AI 客户端

[![CI](https://github.com/Gululu8023/muxrelay/actions/workflows/ci.yml/badge.svg)](https://github.com/Gululu8023/muxrelay/actions/workflows/ci.yml)
[![Docker image](https://github.com/Gululu8023/muxrelay/actions/workflows/docker-image.yml/badge.svg)](https://github.com/Gululu8023/muxrelay/actions/workflows/docker-image.yml)
[![GHCR](https://img.shields.io/badge/GHCR-muxrelay-2496ED?logo=docker&logoColor=white&style=flat-square)](https://github.com/Gululu8023/muxrelay/pkgs/container/muxrelay)
[![License: Apache 2.0](https://img.shields.io/badge/License-Apache%202.0-blue.svg?style=flat-square)](LICENSE)

[功能](#功能) · [工作原理](#工作原理) · [快速开始](#快速开始) · [客户端接入](#客户端接入) · [管理端](#管理端) · [常见问题](#常见问题) · [文档](#文档)

</div>

MuxRelay 是一个自托管的 AI 订阅账号网关。管理员把各供应商的订阅账号登录或导入进来，再为每台电脑、每位同事或每个服务发一把客户端密钥。客户端只连网关，由网关按额度、健康状况和会话选择账号，以供应商原生协议转发请求，并按密钥记录用量、费用和限额。

它适合个人或小团队集中管理多个订阅账号：账号凭据只保存在服务器上，客户端拿到的只是可随时停用、可限额的密钥。

供应商以独立模块接入，各自维护鉴权、额度、计费和协议规则。目前支持 ChatGPT（Codex）与 Claude，见[支持的账号](#支持的账号)。

## 功能

### 账号池

| 能力 | 说明 |
| --- | --- |
| 多供应商 | 不同供应商的账号放在同一个池中，按各自的鉴权、额度和计费规则独立处理 |
| 多种接入方式 | OAuth 登录，或批量导入已有凭据（每次最多 200 个），也可以导出账号做迁移，见[支持的账号](#支持的账号) |
| 出站代理 | 统一维护代理列表，每个账号绑定独立出口；支持连通性测试、出口位置检测和批量测试 |
| 账号分组 | 分组可以混合不同供应商的账号，并限定可用模型、是否允许生图和子代理、Fast 模式 |
| 额度观测 | 后台同步官方额度窗口和模型目录，按账号实际拥有的周、月窗口分别预测用量。可为账号设置额度上限，达到后自动暂停 |
| 故障隔离 | 限流、额度耗尽、凭据失效或上游故障时冷却对应账号，恢复后自动重新参与调度 |
| 账号维护 | 定时预热（默认关闭）；Codex 额度重置卡可自动使用，Claude 重置权益只支持手动使用 |

### 调度

- **四种选号策略**：智能（按负载、额度、健康加权）、额度重置优先、轮询、粘性
- **会话亲和**：同一会话尽量留在同一个账号上以命中缓存，可选严格、优先、宽松三种模式
- **排队**：密钥和账号各有并发上限与排队容量，账号都忙时请求排队等待，可选择排队失败后换号
- **安全重试**：上游临时出错时自动重试或换号；已经开始向客户端输出的请求不会重放，也不会把同一请求发给两个账号

### 客户端密钥

- 每把密钥可以限定供应商和账号分组，并分别设置每日、7 日、30 日和累计限额（美元），以及并发上限和每分钟请求数
- 密钥可以单独覆盖网关对上游使用的客户端身份
- 密钥持有人用自己的密钥登录独立的用量页，查看用量、额度和请求记录，并复制 Codex、Claude Code 或 CC Switch 配置

### 协议与客户端

网关按各供应商的原生协议对外提供接口，客户端无需改造。目前的接入情况：

| 客户端 | 支持的接口 |
| --- | --- |
| Codex CLI / 桌面端 / IDE | Responses（HTTP、SSE、WebSocket）、Chat Completions、生图与改图、联网搜索、模型目录、语音通话（WebRTC，音频不经过网关） |
| Claude Code CLI / VS Code | 原生 Messages、token 计数和模型目录，入口为 `/claude` |
| 其他 OpenAI 兼容客户端 | Responses 与 Chat Completions |

此外还能设置最低客户端版本、模型名映射、上游客户端身份和请求位置（时区、地区字段）覆盖。

### 安全与隐私

- **Claude 隐私保护**：发往 Anthropic 的文本先由内嵌的 [Veil](docs/architecture.md#veil-映射与隐私边界) 把密钥、令牌等敏感内容替换成占位符，响应返回时再还原。Veil 不可用时 Claude 请求直接拒绝，不会发送原文
- **Codex 请求改写**：可配置的规则按顺序改写发往 OpenAI 的请求头、正文和 turn metadata，例如去掉 Git 上下文或环境信息，保存前可以用样本预览效果
- **Prompt 审查**：本地规则给请求打分，可以只记录、告警或拦截。拦截和上游策略拒绝自动进入事件处置，由管理员确认误报或违规，可选按会话限制后续请求。被上游拒绝的请求可收集脱敏样本，管理员据此手工起草规则，审核后才发布
- **审计日志**：管理操作记录操作者、对象和字段差异；凭据、代理认证和隐私映射不会写入审计

### 观测与运维

- **概览与请求记录**：实时账号池、并发和 RPM/TPM，用量趋势、错误原因，以及每个请求的账号、代理、重试过程、时延和费用
- **费用估算**：模型价格从 [models.dev](https://models.dev) 同步，可以手动覆盖。费用按请求开始时的价格冻结，用于对比用量和控制限额
- **数据保留**：请求和运维事件保留 0–30 天，审计保留 0–365 天，可以手动清理旧请求记录
- **备份**：定时把数据库和 Claude 隐私存储备份到 S3 / R2
- **在线更新**：官方构建可以在管理端更新到新版本、回滚到上一版本或重启

## 工作原理

```mermaid
flowchart LR
  Codex["Codex / OpenAI 兼容客户端"] -->|/v1| Auth
  CC[Claude Code] -->|/claude| Auth
  subgraph MuxRelay[MuxRelay 网关]
    direction LR
    Auth[密钥鉴权与限额] --> Guard[Prompt 审查] --> Pick[调度选号]
    Pick -->|Codex 账号| Rewrite[请求改写]
    Pick -->|Claude 账号| Veil[Veil 脱敏]
  end
  Rewrite --> OpenAI[(OpenAI)]
  Veil --> Anthropic[(Anthropic)]
```

一次请求经过这几步：

1. **鉴权**：检查密钥是否启用、客户端版本是否达标、金额限额和并发是否超限
2. **审查**（可选）：Prompt 审查打分，按策略放行、告警或拦截
3. **选号**：在密钥允许的账号范围内，按策略、额度、健康和会话亲和选择账号；都忙时排队
4. **转发**：用选中账号的凭据和出站代理访问上游。Codex 请求应用改写规则，Claude 请求先经过 Veil 脱敏
5. **记账**：响应结束后记录用量、费用和执行过程，按请求完成时间计入密钥的每日、7 日、30 日和累计用量

账号、密钥、设置和请求记录保存在 PostgreSQL，并发、冷却和会话亲和等临时状态保存在 Redis，见[部署结构](deploy/README.md#部署结构)。

### 支持的账号

| 供应商 | 接入方式 |
| --- | --- |
| ChatGPT（Codex） | OAuth 登录；导入官方 `auth.json`、Access / Refresh Token、PAT、MuxRelay 导出包或带代理信息的 sub2api 导出；OpenAI 兼容的 API Key 上游 |
| Claude | Claude Pro / Max OAuth 登录；导入 Claude Code 凭据 |

额度、订阅、额度预测和重置权益等能力只对 OAuth 账号开放；API Key 上游不提供额度窗口。导入格式见[账号 API](docs/api.md#账号能力导入与-oauth)。

## 快速开始

用 Docker Compose 部署，PostgreSQL 和 Redis 会一起启动。

| 项目 | 要求 |
| --- | --- |
| 系统 | Linux amd64 或 arm64（不提供 Windows、macOS 部署包） |
| 软件 | Docker Engine、Docker Compose Plugin、curl、OpenSSL |
| 资源 | 低并发自用 1 GB 内存可以运行，建议参考[小内存优化](deploy/README.md#小内存优化)调整参数 |
| 网络 | 服务器需要能访问 OpenAI / Anthropic，或者给账号配置代理 |

> [!TIP]
> 一键安装默认使用 `main` 分支自动构建的 `latest` 镜像，只有 amd64 版本。arm64 机器请使用正式 [Release](https://github.com/Gululu8023/muxrelay/releases) 的镜像或二进制包，见[选择镜像标签](deploy/README.md#选择镜像标签)。

### 一键安装

当前用户要能使用 Docker，并能通过 `sudo` 或 root 设置目录权限：

```bash
curl -fsSL https://raw.githubusercontent.com/Gululu8023/muxrelay/main/deploy/install.sh -o install.sh && bash install.sh
```

脚本会询问安装目录、应用访问端口和绑定 IP、管理员用户名和初始密码、IANA 时区、安装版本。密码输入不回显，留空随机生成；其他项目回车采用默认值。PostgreSQL 和 Redis 默认只在容器网络内访问，需要从宿主机连接时可输入映射端口，且只绑定 `127.0.0.1`。新装前会检查端口格式、占用和映射之间的冲突，需要宿主机提供 `ss`（iproute2）和时区数据（tzdata）。结束时会显示访问地址和管理员密码，请记下来。

环境变量预设的项目不再询问。无控制终端时使用预设和默认值，也可用 `bash install.sh --non-interactive` 跳过全部交互。交互只读取 `/dev/tty`，支持管道方式运行脚本。

| 环境变量 | 用途 | 默认值 |
| --- | --- | --- |
| `INSTALL_DIR` | 安装目录，建议写绝对路径 | 当前目录下的 `muxrelay/` |
| `APP_PORT` | 应用宿主机访问端口，1–65535 | `8080` |
| `APP_BIND_ADDRESS` | 应用绑定的 IPv4 或 IPv6 地址；`0.0.0.0` 允许外部 IPv4 访问 | `127.0.0.1` |
| `ADMIN_USERNAME` | 管理员初始用户名，不能为空或含控制字符、`$` | `muxadmin` |
| `ADMIN_PASSWORD` | 管理员初始密码，至少 12 位，不能包含 `$`，也不能是常见弱口令 | 随机生成 |
| `MUXRELAY_TIMEZONE` | IANA 时区 | `Asia/Shanghai` |
| `MUXRELAY_RELEASE_TAG` | `main` / `latest`，或指定 Release 的 `v版本号` | 跟随 `main` 分支 |
| `POSTGRES_HOST_PORT` | PostgreSQL 宿主机回环映射端口；`0` 不映射 | `0` |
| `REDIS_HOST_PORT` | Redis 宿主机回环映射端口；`0` 不映射 | `0` |
| `CLIENT_KEYS_FILE` | 可选的 UTF-8 CSV 文件路径，每条仅有名称、原 Key 两列，无表头，不限制文件后缀；启用时需要 `python3` | 不导入 |
| `IMPORT_ADMIN_USERNAME` / `IMPORT_ADMIN_PASSWORD` | 已有部署导入时使用的当前管理员登录凭据；密码支持隐藏交互输入 | 用户名 `muxadmin`，密码必填 |

```bash
INSTALL_DIR="$HOME/services/muxrelay" APP_PORT=18080 MUXRELAY_TIMEZONE=UTC bash install.sh --non-interactive
```

选择已有安装目录再次运行时，只沿用现有配置、密码、端口、容器和本地镜像，不会升级版本；新传入的初始化选项不会覆盖已有部署文件，缺失镜像按现有文件补拉。选择结果保存在 `deploy/compose.yaml` 和 `deploy/config.yaml`，不需要 `.env`。想自己一步步部署请看[手动安装](deploy/README.md#手动安装)，不用 Docker 请看 [Linux 二进制部署](deploy/README.md#linux-二进制部署)。

迁移旧网关的客户端 Key 时，可在交互中填写文件路径，或预设 `CLIENT_KEYS_FILE`。文件按标准 CSV 解析；名称中有逗号时用双引号包裹，双引号写成两个双引号，例如：

```csv
我的客户端,sk-existing-key-a
"团队, A",sk-existing-key-b
```

脚本先完整校验文件（UTF-8、两列、非空名称、可见 ASCII Key、无重复名称或 Key），服务健康后通过管理 API 创建客户端 Key，保留原 Key；分组、限流、预算和身份覆盖使用管理端新建时的默认值，之后可在后台调整。重跑只有明确选择文件才导入；已有部署需提供当前登录密码，初始化密码不会重置账户。已存在的名称或 Key 会保留现状并单独报告冲突；部分失败按条目和源文件行号报告，网络错误的结果可能未知，请先在后台核对，脚本不会自动重放。文件含明文 Key，请自行妥善保管。

### 升级

在安装目录执行：

```bash
docker compose -f deploy/compose.yaml pull
docker compose -f deploy/compose.yaml up -d
```

请保留 `.runtime/data` 目录。Claude 隐私处理的主密钥和映射库都在这里，丢失后之前的 Claude 会话无法继续。跨版本升级前先看[升级说明](deploy/README.md#镜像升级与源码构建)。

### 开始使用

1. 打开 `http://127.0.0.1:8080`，用 `muxadmin` 和管理员密码登录。默认只能在服务器本机访问，要从其他设备使用，请配置 [HTTPS 反向代理](deploy/README.md#公网访问)
2. 需要代理时，先在「代理管理」添加并测试代理
3. 在「账号管理」选择供应商，登录或导入账号
4. 需要限定范围时，在「分组管理」建立分组
5. 在「密钥管理」创建客户端密钥，勾选可用的供应商和分组；不选分组即可使用权限范围内的全部账号
6. 点密钥的「使用密钥」，把配置复制到客户端

## 客户端接入

| 客户端 | 地址 | 配置文件 |
| --- | --- | --- |
| Codex CLI / 桌面端 | `http://127.0.0.1:8080/v1` | `~/.codex/config.toml` |
| [MuxSense MCP](https://github.com/Gululu8023/muxsense-mcp) | `http://127.0.0.1:8080/v1` | [本地音视频工具配置](deploy/README.md#muxsense-mcp) |
| Claude Code CLI / VS Code | `http://127.0.0.1:8080/claude`（**不要加 `/v1`**） | `~/.claude/settings.json` |
| 其他 Responses / Chat Completions 客户端 | `http://127.0.0.1:8080/v1` | 按客户端填写 |

远程使用时，把 `http://127.0.0.1:8080` 换成网关的 HTTPS 地址。API Key 一律填管理端创建的客户端密钥；Claude Code 使用的密钥需要开通 Anthropic 权限。

查询某个密钥能用哪些模型、还剩多少额度：

```bash
curl http://127.0.0.1:8080/v1/models -H 'Authorization: Bearer <client-api-key>'
curl http://127.0.0.1:8080/v1/usage  -H 'Authorization: Bearer <client-api-key>'
```

要分析本地录音或视频，可在「使用密钥」的 Codex 配置中打开「开启音视频理解支持」，由配套的 MuxSense MCP 读取本地文件。视频需要网关具备相应权限的 OpenAI OAuth 账号。第三方客户端也可直接实现[视频上传与读取接口](docs/api.md#video-media-api)。

具体配置、CC Switch 导入、生图、语音和排障见[客户端配置](deploy/README.md#客户端配置)。

## 管理端

| 菜单 | 用途 |
| --- | --- |
| 系统概览 | 实时账号池与并发、用量趋势、模型排行、错误原因 |
| 请求分析 | 按密钥、账号、模型、状态筛选请求，查看执行过程、时延和费用，清理旧记录；查看没有请求记录的网关错误（鉴权失败、执行前拒绝等） |
| 账号管理 | 登录、导入、导出账号，查看额度、预测、资料与订阅，测试连接，使用重置卡，批量设置分组与代理 |
| 代理管理 | 维护出站代理，测试连通性和出口位置，查看绑定的账号；测试服务器直连出口 |
| 分组管理 | 分组成员、模型规则、生图 / 子代理 / Fast 模式权限 |
| 密钥管理 | 创建和批量编辑密钥，设置范围、限额和客户端身份，复制客户端配置 |
| 内容审查 | Prompt 审查的概览、事件处置、审查日志与规则管理 |
| 隐私脱敏 | Codex 请求改写规则；Claude Veil 的状态与规则目录 |
| 审计日志 | 管理操作及字段差异 |
| 系统设置 | 调度、并发与排队、客户端版本、上游身份、模型映射、请求位置、预热、保留期等 |
| 模型定价 | 同步价格、按模型覆盖价格 |
| 数据备份 | S3 / R2 目标、定时计划和备份记录 |

密钥持有人访问 `/key-usage`，用自己的密钥登录后只能看到该密钥的数据。外部系统可以用侧边栏「账户 → 管理员 API 密钥」生成的密钥调用[管理接口](docs/api.md#管理接口)。

## 常见问题

<details>
<summary><b>能部署多个实例做负载均衡吗？</b></summary>

不能，只支持单副本。并发租约、后台任务和在线更新都按单实例设计。
</details>

<details>
<summary><b>显示的费用是真实账单吗？</b></summary>

不是。订阅账号没有按量账单，网关按模型的 API 价格估算"等价费用"，用来比较用量和设置密钥限额。上游直接报告费用时会单独标注。
</details>

<details>
<summary><b>Claude 请求为什么一定要经过 Veil？它坏了会怎样？</b></summary>

Veil 在请求离开网关前把敏感文本换成占位符，减少发给 Anthropic 的敏感内容。为了不出现"有时保护、有时不保护"，Veil 不可用时 Claude 入口直接拒绝请求，不会发送原文；Codex 链路和管理端不受影响。详见 [Claude 接入](deploy/README.md#claude-code)与[隐私边界](docs/architecture.md#veil-映射与隐私边界)。
</details>

<details>
<summary><b>需要备份哪些东西？</b></summary>

管理端可以把数据库和 Claude 隐私存储定时备份到 S3 / R2。另外两样需要自己保管：`deploy/config.yaml`，以及 Claude 隐私存储的主密钥 `.runtime/data/veil/master.key`。主密钥不进入任何自动备份，丢失后已有的 Claude 会话无法恢复。详见[备份与恢复](deploy/README.md#备份与恢复)。
</details>

<details>
<summary><b>Codex 一直提示要登录，或者没有生图工具？</b></summary>

复制的 Codex 配置写入完整密钥并跳过登录，可直接使用。仍提示登录时，检查 Provider 是否保留了 `requires_openai_auth = false` 和 `experimental_bearer_token`。按配置注释改用登录模式后，请在 Codex 登录页选择 API Key 并输入网关密钥。登录与生图问题见[登录与生图排查](deploy/README.md#登录与生图排查)。
</details>

## 使用须知

- 请遵守 OpenAI 和 Anthropic 的服务条款。账号共享方式是否被允许、由此产生的风险，由部署者自行判断和承担
- 账号凭据以明文保存在 PostgreSQL 中。数据库、备份和 `.runtime/` 目录都要按密码级别保护，公网访问务必使用 HTTPS
- 本项目与 OpenAI、Anthropic 没有关联

## 文档

| 想做什么 | 看这里 |
| --- | --- |
| 部署、备份、恢复、升级 | [部署文档](deploy/README.md) |
| 接入客户端、了解隐私处理 | [客户端配置](deploy/README.md#客户端配置) · [Claude 接入](deploy/README.md#claude-code) · [隐私边界](docs/architecture.md#veil-映射与隐私边界) |
| 配置内容审查与隐私脱敏 | [内容审查](deploy/README.md#内容审查) · [隐私脱敏](deploy/README.md#隐私脱敏) |
| 对接接口 | [API 参考](docs/api.md) |
| 二次开发 | [开发指南](docs/development.md) · [系统架构](docs/architecture.md) · [前端开发](frontend/README.md) · [数据库迁移](backend/migrations/README.md) |
| 提交代码、发版 | [贡献指南](CONTRIBUTING.md) · [发行指南](docs/releasing.md) |

技术栈：后端为 Rust（Tokio、Axum、SQLx），前端为 Vue 3、Vite 和 TypeScript，存储使用 PostgreSQL 18 和 Redis 8。

## 致谢

MuxRelay 派生自 [zyycn](https://github.com/zyycn) 的 [codex-proxy-rs](https://github.com/zyycn/codex-proxy-rs)，Prompt 审查规则改编自 [codex2api](https://github.com/james-6-23/codex2api)。感谢上游作者，也感谢 [LINUX DO](https://linux.do) 社区。

## 许可证

[Apache License 2.0](LICENSE)。派生来源与第三方组件的声明见 [NOTICE](NOTICE) 和 [licenses/](licenses/)。
