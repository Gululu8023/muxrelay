# 部署与运维

第一次安装建议直接用[一键安装](../README.md#一键安装)。本文是完整的部署手册：手动安装、客户端配置、日常设置、升级、备份和排障。

下文命令都在安装目录 `muxrelay/` 下执行。`deploy/` 放 Compose 文件和配置，`.runtime/` 放所有持久化数据。

| 想做什么 | 看这里 |
| --- | --- |
| 安装 | [手动安装](#手动安装) · [Linux 二进制部署](#linux-二进制部署) · [启动与健康检查](#启动与健康检查) · [公网访问](#公网访问) |
| 接入客户端 | [Claude Code](#claude-code) · [Codex](#codex-cli--桌面端) · [MuxSense MCP](#muxsense-mcp) · [生图与语音](#生图和-websocket) · [客户端排查](#登录与生图排查) |
| 调整设置 | [运行设置](#启动后的运行设置) · [部署时区](#部署时区) · [内容审查](#内容审查) · [隐私脱敏](#隐私脱敏) · [代理管理](#代理管理) · [小内存优化](#小内存优化) · [配置参考](#配置参考) |
| 维护 | [数据与日志](#持久化与备份) · [请求排查](#请求错误排查) · [密码轮换](#密码与轮换) · [停止与重启](#停止与重启) |
| 升级与恢复 | [镜像升级](#镜像升级与源码构建) · [在线更新](#管理端在线更新) · [备份与恢复](#备份与恢复) |

本地开发见[开发文档](../docs/development.md)。

## 部署结构

```mermaid
flowchart LR
  Client[客户端 / 管理浏览器] -->|HTTPS| Proxy[反向代理]
  Proxy -->|HTTP / SSE / WebSocket| App[MuxRelay：单副本]
  App --> PG[(PostgreSQL)]
  App --> Redis[(Redis)]
  App --> Upstream[OpenAI / Anthropic]
  App -. 数据库备份 .-> Backup[S3 / R2]
```

- MuxRelay **只支持单副本**，不能靠多开容器扩容
- 一键安装默认仅将网关发布到本机 `127.0.0.1:8080`；PostgreSQL、Redis 只在容器网络内访问，按需开启的宿主机映射也只绑定本机回环。手动安装模板保留 `127.0.0.1:5432` / `127.0.0.1:6379` 映射，数据库和 Redis 不要暴露到公网
- PostgreSQL 保存所有业务数据：账号、密钥、设置、请求记录和审计；Redis 只保存可以重建或会过期的协调状态，如会话亲和、并发租约、冷却和登录会话

### 配置放在哪

| 位置 | 内容 | 修改方式 |
| --- | --- | --- |
| `deploy/config.yaml` | 监听地址、数据库和 Redis 连接、管理员初始密码、时区、日志等启动配置 | 编辑后重启。升级时与新模板合并，不要整份覆盖 |
| `deploy/compose.yaml` | 镜像、端口、挂载、PostgreSQL 启动参数 | 修改后重建对应容器 |
| PostgreSQL | 账号、密钥、运行设置、上游身份等 | 管理端 |
| 浏览器本地 | 明暗模式、语言和列表显示偏好 | 管理端界面中直接切换 |

项目不使用 `.env` 文件。MuxRelay 从当前目录向上查找 `deploy/config.yaml`，配置里的相对路径都以这个文件所在目录为准。未知字段会在启动时提示字段名并忽略，缺少必填项会直接停止启动。

一键安装的端口和绑定 IP 写入 `deploy/compose.yaml`，用户名、初始密码和业务时区写入 `deploy/config.yaml`。宿主机端口可自定义，容器内应用仍监听 `0.0.0.0:8080`，PostgreSQL / Redis 仍通过服务名和内部端口通信；这些映射不会修改健康检查或容器间连接。脚本仅在新装时校验端口占用，不会停止占用端口的其他服务；重复安装保留现有部署文件和容器。完整选项见[一键安装](../README.md#一键安装)。

可选的 `CLIENT_KEYS_FILE` 是无表头 UTF-8 CSV，每条只有名称和原 Key 两列，文件后缀任意，名称含逗号时遵守 CSV 双引号规则。启用导入才需要 `python3`，不安装额外包。脚本完整校验后，在健康检查成功后使用现有管理 API 导入；未绑定分组、无额外限流和预算、无身份覆盖，其他设置由管理员之后配置。导入不直接写数据库，不覆盖冲突记录；已有部署用当前管理员凭据登录。凭据、请求正文和会话 Cookie 只保留在内存中，本地 API 请求显式绕过环境代理且不跟随重定向。结果显示数量和条目位置，不回显原 Key；冲突或结果未知不算全部成功。

## 手动安装

一键安装脚本自动完成下载、配置和启动，并提供初始设置交互；其数据库和 Redis 宿主机映射默认关闭。默认使用 `main` 分支自动构建的 `latest` 镜像，它只有 Linux amd64 版本；arm64 机器请在安装时指定 [Release](https://github.com/Gululu8023/muxrelay/releases) 版本，或手动使用 Release 附带的部署文件和版本号镜像。

需要 Docker Engine、Docker Compose Plugin、curl 和 OpenSSL，当前用户能使用 Docker，并能通过 `sudo` 或 root 设置目录权限。

**1. 下载部署文件并创建目录**

```bash
mkdir -p muxrelay/deploy && cd muxrelay

MUXRELAY_SOURCE=https://raw.githubusercontent.com/Gululu8023/muxrelay/main/deploy
curl -fsSL "${MUXRELAY_SOURCE}/compose.yaml" -o deploy/compose.yaml
curl -fsSL "${MUXRELAY_SOURCE}/config.example.yaml" -o deploy/config.example.yaml

install -d -m 0750 .runtime/postgres .runtime/redis
sudo install -d -m 0770 -o "$(id -u)" -g 10001 .runtime/data .runtime/logs
sudo install -m 0640 -o "$(id -u)" -g 10001 deploy/config.example.yaml deploy/config.yaml
```

应用容器以 `10001:10001` 身份运行，所以数据目录、日志目录和配置文件要让 `10001` 组可读写。部署文件和镜像要配套：`main` 的模板配 `latest` 镜像，Release 的模板配该版本镜像，不要混用。

**2. 填写密码**

为 PostgreSQL 和 Redis 各生成一个密码：

```bash
openssl rand -hex 24
openssl rand -hex 24
```

分别填到 `deploy/config.yaml` 的 `store.database.password` 和 `store.redis.password`，再设置 `admin.default_password`（管理员初始密码，至少 12 位，不能是常见弱口令，不能包含 `$`）。

密码要求 16–128 字节，不能包含控制字符。推荐用上面的十六进制随机串，可以避开 Compose 对 `$` 的变量替换。Compose 会从 `config.yaml` 读取这些密码，不需要另外导出环境变量，也不要把密码写进连接 URL。如果要通过环境变量提供，使用 `MUXRELAY_DATABASE_PASSWORD` 和 `MUXRELAY_REDIS_PASSWORD`，填原始密码即可，不需要 URL 编码。

**3. 按需调整登录有效期**

| 配置 | 含义 | 默认 |
| --- | --- | --- |
| `admin.session_ttl_minutes` | 管理员多久不活动后需要重新登录 | 模板为 7 天 |
| `admin.session_absolute_ttl_minutes` | 管理员从登录起最长有效期 | 30 天 |
| `client.session_ttl_minutes` | 用 API Key 登录管理端（查看自己用量）的有效期，不随活动续期 | 1 天 |

修改后重启生效，不会延长已有会话。登录协议见[认证 API](../docs/api.md#统一登录与会话)。

**4. 启动**：见[启动与健康检查](#启动与健康检查)。

### Redis ACL 用户

默认 Redis 使用 `default` 用户加密码。要连接已配置 ACL 用户的外部 Redis，把用户名写进 URL，密码仍单独填写：

```yaml
store:
  redis:
    url: 'redis://u1@redis-host:6379/0'
    password: &redis_password '<u1 的密码>'
```

用户名里的 `@`、`:` 等字符需要 URL 编码。注意 Compose 里设置的环境变量 `MUXRELAY_REDIS_URL` 优先于 `store.redis.url`，所以还要把 `compose.yaml` 中应用服务的 `MUXRELAY_REDIS_URL` 改成同样的地址，只改 `config.yaml` 不会生效。

## Linux 二进制部署

不想用 Docker 时，可以直接运行 Release 中的二进制包，提供 Linux amd64 和 arm64 两个版本。需要自己准备 PostgreSQL 和 Redis，并建好数据库和用户；要用数据库备份功能，还要把与服务端同版本的 `pg_dump` 放进 `PATH`。

从 [Release](https://github.com/Gululu8023/muxrelay/releases) 下载 `muxrelay_<version>_linux_<arch>.tar.gz` 和 `checksums.txt`，核对 SHA-256 后解压，保持 `muxrelay`、`web/dist`、`deploy` 的相对位置不变。进入解压目录，创建配置：

```bash
install -m 0600 deploy/config.example.yaml deploy/config.yaml
```

编辑 `deploy/config.yaml`：填写 `store.database`、`store.redis` 的地址和密码以及 `admin.default_password`，再合并以下内容：

```yaml
host:
  system_update:
    deployment_mode: binary
    self_restart_enabled: true
api:
  asset_directory: '../web/dist'
```

启动：

```bash
./muxrelay serve
```

访问 `http://127.0.0.1:8080` 登录，`Ctrl+C` 停止。官方构建支持在管理端[在线更新](#管理端在线更新)，前提是安装目录和 `.runtime` 可写。手动换版本时先停服并备份旧文件，再整体替换可执行文件和 `web/dist`，保留 `deploy/config.yaml` 和 `.runtime`。

## 启动与健康检查

```bash
docker compose -f deploy/compose.yaml config --quiet
docker compose -f deploy/compose.yaml pull
docker compose -f deploy/compose.yaml up -d --no-build --wait
docker compose -f deploy/compose.yaml ps
```

MuxRelay 先完成数据库初始化或新增迁移，再开始监听 HTTP。期间日志每 15 秒报告一次已等待时间，镜像提供 5 分钟启动宽限期。

两个健康检查接口：

| 接口 | 用途 |
| --- | --- |
| `GET /readyz` | 能否接流量。负载均衡或服务注册用它判断是否转发请求，就绪时返回 `204` |
| `GET /healthz` | 综合健康，包括文件日志、后台任务等。镜像和 Compose 默认用它做容器健康检查，建议同时接入监控告警 |

`/healthz` 返回 `503` 时，具体故障写入网关错误（组件 `health`，关联 ID 以 `probe:` 或 `worker:` 开头），在「请求分析」把结果筛选切到「网关错误」查看；`/api/admin/system/health` 返回各组件的当前状态。状态码说明见[健康检查 API](../docs/api.md#2-健康检查)。

> [!WARNING]
> `docker compose config`（不带 `--quiet`）和 `docker inspect` 的输出包含数据库和 Redis 密码，不要原样贴到工单或群里。

## 公网访问

Compose 默认只监听 `127.0.0.1`。要从其他设备访问，在前面加一层 HTTPS 反向代理。反向代理需要：

- 保留 `Authorization` 和浏览器的 `Origin` 头，不要改写 Cookie 的 `Secure` 属性（HTTPS 反代用 HTTP 回源没问题）
- 允许 `/v1/responses` 和 `/v1` 下语音控制的 WebSocket Upgrade
- 关闭响应缓冲（SSE 流式输出需要）
- 读取超时足够长，覆盖长时间生成和排队等待，建议 1 小时左右

反向代理需关闭缓存，并原样转发请求路径。客户端地址是部署地址加路径：Codex 用 `/v1`，Claude Code 用 `/claude`。

管理员审计与登录来源限流默认使用连接对端地址。经过反向代理时，在 `api.trusted_proxies` 中列出确实受控的代理 IP 或 CIDR，并通过 `api.client_ip_header` 选择代理覆盖的来源头（默认 `x-forwarded-for`，也支持 `x-real-ip`、`cf-connecting-ip`）。多级 X-Forwarded-For 从右向左剥离可信代理，遇到首个不可信地址即停止；无可信对端、重复头或非法地址时使用连接对端。不要将任意来访地址配置为可信代理；代理必须覆盖外部传入的单地址头，或正确维护 X-Forwarded-For 链。修改配置后重启生效，历史审计不回填真实客户端地址。

管理端登录支持 HTTP，但 HTTP 不加密，公网部署请用 HTTPS。

### 超时与保活

| 链路 | 行为 |
| --- | --- |
| 模型请求总时长 | 默认不限制。`api.request_timeout_seconds`（默认 `null`）只限制 HTTP 返回响应头之前的等待 |
| MuxRelay → OpenAI 上游流 | 默认 300 秒没有数据视为断流（WebSocket 由 `openai.ws_pool.stream_idle_timeout_ms` 控制） |
| MuxRelay → 客户端 SSE | 每 15 秒没有输出就发一条 SSE 注释保活，并带上 `X-Accel-Buffering: no` |
| MuxRelay ↔ 客户端 WebSocket | 每 25 秒发 Ping，首个 Ping 发出后 30 秒没有任何入站数据就断开 |
| MuxRelay ↔ OpenAI 上游 WebSocket | 每 25 秒发 Ping，不因等不到 Pong 主动断开 |

保活只针对客户端到 MuxRelay 这一段，不会延长账号出站代理的读取超时，也不会重置 Codex 自己等待完整事件的超时。

### 上游 WebSocket 连接池

Codex OAuth 账号默认用 WebSocket 连接 OpenAI，MuxRelay 会复用这些连接：

| 配置 | 默认 | 说明 |
| --- | --- | --- |
| `openai.ws_pool.idle_timeout_ms` | 5 分钟 | 没被客户端占用的空闲连接多久后关闭 |
| `openai.ws_pool.max_age_ms` | 55 分钟 | 连接最长寿命，到期后不再复用，但不会打断正在生成的响应 |

在「代理管理」里可以给每个代理设置"上游 WebSocket 连接上限"，限制单个 MuxRelay 通过这个代理建立的 OpenAI WebSocket 总数（默认不限）。上限要按代理的实际容量设置，并给 HTTP 等其他流量留余量，比如 32 并发的代理可以设 24。达到上限时优先关闭最久没用的空闲连接，没有可关的就排队等待。

### Codex 报 `error decoding response body`

这表示客户端读取 HTTP 响应体时连接断了，不一定是 JSON 格式问题。用网关请求诊断里的 `upstream.read.failed`、`downstream.body.closed` 和反向代理日志判断是哪一段断开的。如果报的是 `idle timeout waiting for SSE`，检查客户端的 `stream_idle_timeout_ms`。

## 客户端配置

所有客户端都使用管理端「密钥管理」中创建的密钥，不是上游账号的凭据。点密钥的「使用密钥」可以直接复制对应客户端的配置；密钥持有人也可以在 `/key-usage` 用自己的密钥登录后打开「客户端配置」复制。

### Claude Code

1. 在「隐私脱敏 → Claude 脱敏」确认状态为"运行中"（首次启动会自动准备）
2. 在「账号管理」添加 Claude 账号，用 OAuth 登录或导入 Claude Code 凭据
3. 创建开通了 Anthropic 权限的密钥

在「使用密钥」中选择 Claude Code 和操作系统，把配置合并到 `~/.claude/settings.json`（Windows 为 `%userprofile%\.claude\settings.json`），CLI 和 VS Code 扩展共用这个文件。核心是两个环境变量：

| 变量 | 值 |
| --- | --- |
| `ANTHROPIC_BASE_URL` | `https://网关域名/claude`，本机可用 `http://127.0.0.1:8080/claude` |
| `ANTHROPIC_AUTH_TOKEN` | 管理端创建的密钥 |

Base URL **不要加 `/v1`**，客户端会自己拼 `/v1/messages`。Claude Code 在自定义网关上默认关闭模型发现和网关提示头。
模板显式设置 `CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY=1` 和 `CLAUDE_CODE_GATEWAY_HINT_HEADERS=1`，让模型选择器读取网关目录，并为请求附带类型和压缩提示。详见 [Claude Code 网关协议](https://code.claude.com/docs/en/llm-gateway-protocol)。

### Codex CLI / 桌面端

在「使用密钥」中选择 Codex 和操作系统，将复制的内容合并到用户配置目录下的 `config.toml`。Linux/macOS 使用 `~/.codex/`，Windows 使用 `%USERPROFILE%\.codex\`，设置了 `CODEX_HOME` 时以它为准。合并前先备份，合并后完全退出再重启 Codex。

复制的配置跳过 Codex 登录，完整密钥写入 `experimental_bearer_token`，可直接使用。合并时删除该 Provider 的旧 `env_key`，它会优先于直写密钥，导致使用错误的凭据。不要分享配置文件或将它提交到 Git。

如需在 Codex 登录时输入密钥，按配置中的注释将 `requires_openai_auth` 改为 `true`，删除 `experimental_bearer_token`、旧 `env_key`，以及 `[model_providers.custom.http_headers]` 中的 `X-OpenAI-Actor-Authorization = "proxy-managed"` 代理标记，保留其他请求头。然后在 Codex 登录页选择 API Key，输入当前网关的 MuxRelay 密钥。已有登录可能被复用，连接网关前请确认当前凭据是该网关的 API Key，避免将其他账号的凭据发往网关。模型服务改用登录模式后，组合配置中的 MuxSense 仍包含明文密钥。

以下是配置示例，使用时替换两处网关地址和密钥。

```toml
model_provider = "custom"
experimental_realtime_ws_base_url = "http://127.0.0.1:8080/v1"

[model_providers.custom]
name = "MuxRelay"
base_url = "http://127.0.0.1:8080/v1"
# 合并时移除旧 env_key。改用登录时设为 true，删除 experimental_bearer_token 和 http_headers 中的 X-OpenAI-Actor-Authorization，保留其他头并确认使用当前网关 API Key
requires_openai_auth = false
experimental_bearer_token = "<client-api-key>"

[model_providers.custom.capabilities]
remote_compaction = "v2"

[model_providers.custom.http_headers]
X-OpenAI-Actor-Authorization = "proxy-managed"
```

注意事项：

- `custom` 是自定义 Provider ID，与 CC Switch 的表名一致。各子表使用同一个 ID，显示名为 `MuxRelay`
- 合并时修改已有的 Provider 表，不要重复添加同名表；模型及推理偏好保留用户现有设置，首次接入可从客户端模型列表选择
- 按 [Codex 官方配置定义](https://github.com/openai/codex/blob/main/codex-rs/core/config.schema.json)，自定义 Provider 默认使用 Responses 协议，默认关闭 Responses WebSocket。模板只在勾选 WebSocket 时写入 `supports_websockets = true`
- `remote_compaction = "v2"` 为自定义 Provider 启用远程上下文压缩。模板还会在 `[model_providers.custom.http_headers]` 里设置 `X-OpenAI-Actor-Authorization = "proxy-managed"`。它只标记由网关托管认证，请勿在此填写账号凭据。改用登录模式时一并移除该标记
- 换网关地址时一起修改 `base_url` 和 `experimental_realtime_ws_base_url`。远程连接建议使用 HTTPS

模板省略 `model_catalog_url`，由 Codex 按客户端版本和连接方式选择**模型列表**。使用旧模板时，请从 `[model_providers.custom]` 删除该行并重启 Codex。内置列表中的模型仍受网关密钥权限限制。

如需固定使用网关的动态目录，`model_catalog_url` 要指向可信的完整目录地址。Codex 会附加 `client_version` 并携带凭据。MuxRelay 对带该参数的 `GET /v1/models` 返回 Codex 格式的 `models` 数组，普通请求返回 OpenAI 格式的 `data` 数组。显式指定目录会停用内置列表兜底。若列表为空，请检查反向代理是否保留查询参数、请求状态码和密钥可见的模型。

**CC Switch 一键导入**沿用相同的模板和 WebSocket 设置。导入链接会单独传递完整密钥，供客户端管理器保存凭据和每 30 分钟查询额度。请勿分享导入链接。开启音视频理解支持时，CC Switch 只导入模型服务配置，MuxSense 部分请复制后合并。

- CC Switch 4.0.10 及以上保留 Codex 的远程压缩、请求头和显式开启的 WebSocket 字段，Provider ID 统一为 `custom`。更早版本只保留连接地址和模型
- 语音地址等顶层设置不会写入，需要手动合并到用户配置
- 导入链接不指定模型，CC Switch 可能填入它的默认模型，导入后请从模型列表重新选择
- Claude 导入保留已有的 `env` 字段，只写入连接、模型发现和网关提示头，不改动遥测设置
- 在 CC Switch 中修改地址或密钥后，需要重新导入才能同步额度查询

**固定模型目录**：在「账号管理」打开 Codex OAuth 账号的详情，点「下载模型目录」，然后在 `config.toml` 顶层设置 `model_catalog_json = "/absolute/path/to/muxrelay-model-catalog.json"`。这是一次性快照，模型变化后要重新下载。

### MuxSense MCP

[MuxSense MCP](https://github.com/Gululu8023/muxsense-mcp) 是独立的本地工具。首版需要 Node.js 22.16 或更高版本和 npm。显式配置的网关无论公网、内网、域名还是本机均支持 HTTP 和 HTTPS。在管理端打开「使用密钥」，或在密钥用量页打开「客户端配置」。

配置使用 `muxsense-mcp@latest`，由客户端通过 `npx` 启动。也可使用 `pnpm dlx muxsense-mcp@latest` 或[从源码运行](https://github.com/Gululu8023/muxsense-mcp/blob/main/README.zh-CN.md#从源码运行)。`latest` 是 npm 发布标签，不保证指向最新 beta。发布者更新标签后，需重启 MCP 进程以使用标签对应的版本；旧配置若固定了版本号，需先手动改为 `muxsense-mcp@latest`。Codex 默认启动超时 30 秒，工具调用超时 300 秒。其他客户端按各自的配置方式设置超时。

1. 选择 Codex，打开「开启音视频理解支持」后复制组合配置。已有 Codex 配置时，仅合并 TOML 的 `mcp_servers.muxsense` 部分。其他客户端的 JSON 配置见 [MuxSense 仓库](https://github.com/Gululu8023/muxsense-mcp)。复制前请核对预览栏中的配置文件路径。CC Switch 只导入原有模型服务配置。
2. **复制的 MCP 配置含有完整 Client Key，模型服务改用登录模式后也不变。** 请只写入个人配置。切换网关时同步检查 MCP 的地址和密钥，避免误用原网关的凭据。
3. 重启客户端，选择支持所需媒体输入的模型，提供本机可访问的文件路径并确认文件及目的地。只修改模型服务地址不会启用本地文件读取。客户端必须支持 MCP 表单确认，无法确认时不会读取文件。

`GATEWAY_MODEL` 默认是 `gpt-6.3-astra`，在创建视频时供网关选路和校验权限。修改该值不会切换客户端的对话模型，音视频内容仍由客户端交给当前所选模型理解。

独立录音可在 MuxSense 没有网关凭据时读取，模型请求仍使用客户端自身的凭据。视频需要网关有可用的 OpenAI OAuth 视频权限。原始视频直接上传到签名存储，网关按段交付画面和音轨。具体的 [HTTP 接口和限制](../docs/api.md#video-media-api) 由 MuxRelay 维护。

### 生图和 WebSocket

Codex 默认启用原生生图，模板沿用客户端设置。生图需要客户端支持、对话模型支持图片输入，且服务端有带生图权限和额度的 Codex 账号。Claude 账号不处理生图请求。

生图不依赖 WebSocket。要让客户端用 WebSocket 连网关，在「使用密钥」中勾选「使用 WebSocket」，并确认反向代理允许 Upgrade。

客户端到网关、网关到上游是两段独立连接。客户端关掉 WebSocket，网关照样可以用 WebSocket 连上游。如果你的 Codex 账号都固定为 SSE 传输，客户端也可以省略 `supports_websockets`，免得每次先试 WebSocket 再回退。

### 语音通话

Codex 的 `/voice` 用 Provider 的 `base_url` 创建通话，但控制连接用的是顶层的 `experimental_realtime_ws_base_url`，**不会**自动继承 Provider 地址。两者都要指向网关的 `/v1`，并确保反向代理允许 WebSocket。

`experimental_realtime_ws_base_url` 必须写在第一个 `[表]` 之前。如果创建通话成功后报 `realtime websocket handshake failed`，看客户端日志里 `connecting realtime websocket` 连的是哪里，还是 `api.openai.com` 就说明配置没生效。

语音使用有权限的 OAuth 账号，音频流在客户端和上游之间直接传输。路由和限制见 [Codex Live 语音通话](../docs/api.md#codex-live-语音通话)。

### 时区与客户端环境信息

想让模型看到的位置和时区与服务器一致（而不是你本机的），在管理端开启全局请求位置，或给账号的代理设置位置，代理位置优先。`host.timezone` 只管管理端的时间显示和统计，不影响这里。只对 OpenAI 请求生效。

Codex 回答还是显示本机时区时：

- 开一个新会话再问，避免历史回答干扰
- 检查请求是否真的用了预期的账号和代理
- 如果模型是调用 `date` 之类的工具查的，结果当然是真实系统时区，覆盖不会改你的操作系统

字段规则见[代理位置](../docs/api.md#独立代理管理--managed-proxies)。位置覆盖不等于匿名化，请求里的工作目录、Git 信息等仍会发给上游。

Codex 客户端还会自己往 OpenAI 发统计数据，不经过网关。要关掉，在 `config.toml` 加上：

```toml
[analytics]
enabled = false

[otel]
metrics_exporter = "none"
```

### 登录与生图排查

| 现象 | 检查 |
| --- | --- |
| 提示登录 | 确认使用的 Provider 配有 `requires_openai_auth = false` 和 `experimental_bearer_token`，完全退出后重启。若已按注释改用登录模式，在登录页选择 API Key 并输入网关密钥 |
| 没有生图工具 | 确认模型支持图片输入且客户端已开启生图。登录模式检查当前登录凭据，直写密钥时检查 `X-OpenAI-Actor-Authorization` 标记 |
| 调用了生图但失败 | 看服务端账号的权限、额度和请求错误，文字对话正常不代表能生图 |
| `401` | 密钥错误或已停用。Actor 头不能代替密钥 |
| `400 client_version_too_old` / `client_version_unavailable` | 客户端版本低于管理员设置的最低版本，或反向代理丢了版本头。规则见[版本门禁](../docs/api.md#1-鉴权与公共约定) |
| 地址里有 `5173/dev/v1` | 这是前端开发服务地址，日常使用请改成网关地址 |

其他兼容 Responses API 的客户端，填 `/v1` 地址和密钥即可，不需要 Actor 头。接口细节见 [API 参考](../docs/api.md#3-openai-数据面与模型目录)。

## 启动后的运行设置

运行设置保存在数据库中，在管理端修改后对新请求生效，重启不会覆盖。「系统设置」分为两个标签页：

| 标签页 | 卡片 | 内容 |
| --- | --- | --- |
| 运行设置 | 调度策略 | 智能、额度重置优先、轮询、粘性四种选号策略，以及智能调度的负载 / 额度 / 健康系数，见[智能调度](../docs/api.md#智能调度) |
| 运行设置 | 并发与重试 | 账号默认并发上限、密钥与账号的排队容量和等待时限、排队失败后是否换号，见[并发与排队](../docs/api.md#并发与排队) |
| 运行设置 | 会话亲和 | 两个平台分别设置严格、优先、宽松模式和亲和时长，见[账号亲和与换号](../docs/api.md#账号亲和与换号) |
| 运行设置 | 请求准入 | Codex 桌面端、Codex CLI、Claude Code 的最低版本，留空表示不限 |
| 运行设置 | 账号维护 | 按平台配置账号预热计划与模型；Codex 重置卡的自动使用时机 |
| 运行设置 | 数据保留 | 请求、运维事件和审计记录的保留天数 |
| 上游设置 | 客户端身份 | 网关以什么客户端身份访问上游。密钥可以单独覆盖，OpenAI 还能设[安装身份种子](../docs/api.md#key-客户端身份) |
| 上游设置 | 凭据刷新 | OAuth 令牌提前刷新的时间和并发 |
| 上游设置 | 请求位置覆盖 | 改写 OpenAI 请求中的位置和时区字段，默认关闭 |
| 上游设置 | 模型映射 | 把客户端请求的模型名映射到上游模型，两个平台分别配置 |

其他功能各有独立页面：「隐私脱敏」（Codex 请求改写与 Claude Veil，见[隐私脱敏](#隐私脱敏)）、「内容审查」（见[内容审查](#内容审查)）、「模型定价」（同步与覆盖价格）、「数据备份」（见[备份与恢复](#备份与恢复)）。

位置覆盖只改 OpenAI 请求里的位置和时区字段，不改真实出口 IP 和系统时间；代理上设置的位置优先于全局设置。

另有两个只能在 `config.yaml` 里设置的 OpenAI 请求头，修改后需要重启：`openai.residency` 对应 `x-openai-internal-codex-residency`，`openai.account_routing_override` 对应 `x-openai-account-routing-override`。填了就原样发送并覆盖客户端的同名头，留空则删除该头。字段见[运行设置 API](../docs/api.md#8-运行设置)。

### 部署时区

在 `deploy/config.yaml` 中设置 IANA 时区，默认 `Asia/Shanghai`：

```yaml
host:
  timezone: 'Asia/Shanghai'
```

它决定管理端显示的时间、按天统计、密钥的每日和 7 日限额、账号预热和备份计划的时间点，也决定日志文件按哪天切分。浏览器时区、进程 `TZ` 和数据库时区都不会影响它。填错时区名会阻止启动，修改后重启生效。

中途切换时区不会清零已经开始的限额窗口，当前窗口到期后按新时区计算下一个；备份计划从切换时刻起按新时区排期，不补跑错过的任务。

### 内容审查

「内容审查」页面在请求发往上游前给 Prompt 打分，提前拦截可能被上游内容政策拒绝的请求，所有平台的请求都适用。页面包含概览、事件处置、审查日志和规则管理，使用说明从页头打开。

- **运行模式**：观察模式只记录预计结果并放行，适合先观察效果；强制模式按策略执行
- **本地规则**：命中后告警或阻断；开启"严格终止"后，严格规则单独计分，达到阈值直接拦截
- **拒绝样本**：开启「收集拒绝样本」后，被上游以内容政策拒绝或原生拒答的请求会以脱敏样本进入候选规则，管理员对照样本手工起草规则。**规则必须人工审核发布**，不会自动生效
- **检查不完整**：部分内容未能检查或解码不完整只记录在审查情况中，不触发告警或拦截；本地检查繁忙或失败时放行并记录运行告警

审查记录只展示实际进入审查的请求，停用期间及审查前结束的请求仅保留普通请求记录。审查历史跟随请求保留期，不保存原文和匹配片段；停用审查不隐藏过去真实产生的记录。

强制模式下，本地规则实际拦截的请求和上游明确内容策略拒绝的请求都会进入「事件处置」。会话限制默认关闭，启用后默认 24 小时：本地拦截后，能够识别会话时同一会话的后续请求都会被拒绝；上游明确内容策略拒绝按配置限制会话或相同内容重放。后续命中已有限制的请求关联原始事件，不延长限制或重复形成待办。

处置只在「事件处置」中进行：确认误报会解除生效中的限制，确认违规会保留限制，均可附加说明；「审查日志」只读，属于事件的记录可跳转到事件处置。处置状态与限制是否仍在生效分别展示；解除限制后请求仍按现行规则审查。关闭审查或切换为观察模式时限制暂停，重新启用后尚未到期且未解除的限制恢复生效。即使触发请求已超过保留期，仍可在「事件处置」列表上方单独列出的限制中解除；必要的限制元数据和处置历史保留到该限制不再生效后按请求保留期清理。

配置字段见 [Prompt 审查 API](../docs/api.md#prompt-审查)，规则来源与许可见 [licenses/codex2api](../licenses/codex2api/codex2api-NOTICE)。

### 隐私脱敏

「隐私脱敏」页面分两部分，分别作用于两个平台：

- **Codex 请求改写**：按顺序执行的规则，可以改写发往 OpenAI 的请求头、正文、turn metadata、Desktop Git 上下文和环境文本，例如删除 Git 信息或替换工作目录。默认关闭；保存前可以用样本预览改写结果。规则没有字段保护名单，改写认证、会话或工具字段造成的上游行为变化由配置者负责。字段见[隐私策略 API](../docs/api.md#隐私策略)
- **Claude 脱敏**：所有 Claude 请求经过进程内 Veil，页面展示运行状态、主密钥指纹、映射容量和规则目录。默认使用内置规则；自定义规则写在文件中，由 `veil.rules_file` 指定。映射不会自动清理，达到 `veil.max_mappings` 后需要新映射的请求会失败。更改规则、主密钥或身份配置可能让旧会话无法还原，需要换新的隐私存储目录并新建会话。边界见[隐私边界](../docs/architecture.md#veil-映射与隐私边界)

Codex 改写只处理经过网关的请求，客户端直接发给 OpenAI 的遥测不受影响，关闭方法见[时区与客户端环境信息](#时区与客户端环境信息)。

### 代理管理

每个账号可以单独指定出站代理，账号的推理、OAuth 登录与续期、额度和模型查询都走这个出口。

- **直连**不会继承 `HTTP_PROXY`、`HTTPS_PROXY`、`ALL_PROXY` 等环境变量。版本更新检查等后台请求仍然使用部署环境的代理
- **指定的代理不可用时请求直接失败**，不会退回直连
- **禁用代理**后，使用它的账号暂时改为直连，重新启用后恢复

**添加代理**：在「代理管理 → 添加代理」中切换到"批量"，每行一条，支持完整 URL、`host:port` 或 `host:port:用户名:密码`，一次最多 100 条。简写格式使用表单里选的协议，IPv6 地址要加方括号。勾选"创建后测试"会顺便测试新代理。提交后成功的行从输入框移除，失败或未执行的行保留，方便修改后重试；结果未知时先刷新列表核对，不要直接重复添加。

**测试**：列表里可以勾选后批量测试，同时检测连通性和出口地区；新增或编辑代理时也可以先检测位置。点「测试直连出口」可以查看服务器自身的两个出口：账号未绑定代理时使用的直连出口，以及只用于后台请求的部署环境代理。代理测试只看网络，不验证账号权限，账号可用性请用账号的「测试连接」。

**绑定账号**：新增或编辑账号时选择出站代理；批量调整时在「账号管理」勾选账号，使用批量操作「设置代理」，选择"直连"即解除代理。被设置的账号原来的代理会被替换，其他设置不变。代理列表的关联账号数可以打开关联账号列表，逐个解除绑定；解除后该账号直连上游。

**WebSocket 连接上限**：每个代理可以设置"上游 WebSocket 连接上限"，见[上游 WebSocket 连接池](#上游-websocket-连接池)。

**Docker 里使用宿主机代理**：添加 `http://host.docker.internal:7890`（端口按实际修改）。Compose 已把这个名字映射到宿主机，但宿主机的代理需要监听在容器能访问的地址上，只监听 `127.0.0.1` 不行。

### 小内存优化

1 GB 内存、网关和数据库同机、低并发的部署，可以从下面的参数起步调整。这些只是调优起点，不是内存上限保证。先记录实际负载下的内存峰值，优先缩小数据库连接池和缓冲，再考虑 Redis 和应用侧。

| 调整对象 | 配置位置 | 生效方式 |
| --- | --- | --- |
| 应用空闲内存回收 | `config.yaml` → `services.app-runtime.environment.GLIBC_TUNABLES` | 重建应用容器 |
| 应用数据库连接池 | `config.yaml` → `store.pool.max_connections` | 重启应用 |
| PostgreSQL 内存 | `compose.yaml` → `services.postgres.command` | 重建 PostgreSQL 容器 |
| Redis 持久化 | `config.yaml` → `services.redis-credentials.command` | 重建 Redis 容器 |

以下片段都要**合并**到已有节点，不要重复创建顶层的 `store` 或 `services`，也不要覆盖凭据、挂载和健康检查。

**应用空闲内存回收**（默认关闭）：让 glibc 更积极地把请求结束后的空闲内存还给系统，代价是略增 CPU。

```yaml
services:
  app-runtime:
    environment:
      GLIBC_TUNABLES: 'glibc.malloc.mmap_threshold=131072:glibc.malloc.trim_threshold=131072'
```

关闭时把值改回 `''`。如果已经有别的 `GLIBC_TUNABLES`，用冒号合并。二进制部署不读这一段，需要在启动命令前设置同名环境变量。参数含义见 [glibc 文档](https://sourceware.org/glibc/manual/latest/html_node/Memory-Allocation-Tunables.html)。

**应用连接池**：默认 20，最小 2。调小可以限制数据库连接数，但请求、后台任务和管理查询之间会更容易排队；出现连接获取超时就调大。

```yaml
store:
  pool:
    max_connections: 5
```

**PostgreSQL**：把 `compose.yaml` 中 `services.postgres.command` 替换为下面的列表，保留两个 UTC 参数：

```yaml
command:
  - postgres
  - -c
  - timezone=UTC
  - -c
  - log_timezone=UTC
  - -c
  - shared_buffers=64MB
  - -c
  - max_connections=30
  - -c
  - work_mem=2MB
  - -c
  - maintenance_work_mem=32MB
  - -c
  - autovacuum_work_mem=16MB
  - -c
  - max_parallel_workers_per_gather=0
```

服务端 `max_connections` 要大于应用连接池，并给备份和维护留余量。缩小这些预算可能让统计和维护任务变慢、产生更多临时文件。参数说明见 [PostgreSQL 文档](https://www.postgresql.org/docs/18/runtime-config-resource.html)。

**Redis**：默认开启 AOF。关闭定时 RDB 快照可以减少快照时的内存峰值：

```yaml
services:
  redis-credentials:
    command:
      - redis-server
      - --appendonly
      - 'yes'
      - --save
      - ''
      - --requirepass
      - *redis_password
      # 确认实际用量远低于 64 MiB 后再取消注释
      # - --maxmemory
      # - 64mb
      # - --maxmemory-policy
      # - noeviction
```

`--save` 后的空字符串必须保留。如果设置 `maxmemory`，淘汰策略只能用 `noeviction`，**不要用 `allkeys-lru` 之类会提前删键的策略**：Redis 里存的是租约、冷却和登录会话，被删掉会直接影响调度和登录。

**让配置生效**：`docker compose restart` 不会更新启动参数和环境变量，需要重建容器。改数据库参数要短暂停服：

```bash
docker compose -f deploy/compose.yaml config --quiet
docker compose -f deploy/compose.yaml stop muxrelay
docker compose -f deploy/compose.yaml up -d --no-build --no-deps --force-recreate --wait postgres redis
docker compose -f deploy/compose.yaml up -d --no-build --no-deps --force-recreate --wait muxrelay
```

只改应用配置时，只执行最后一条。之后可以用 `psql` 的 `SHOW ...`、`redis-cli --askpass INFO memory` 和 `docker compose stats --no-stream` 核对实际值和内存占用，并观察是否出现连接超时、Redis OOM 或容器重启。

## 停止与重启

管理端重启、`SIGTERM`、`SIGINT` 的效果相同：立即停止接收新连接，正在进行的 HTTP、SSE、WebSocket 会被断开，客户端需要在新进程就绪后重连。后台的记录写入和清理有 `host.worker_shutdown_timeout_seconds`（默认 30 秒）收尾时间。

Compose 的 `stop_grace_period` 是 75 秒。调大后台收尾时间时，也要同步调大它，否则 Docker 会提前强杀进程。

强杀或清理失败时，本实例占用的账号并发名额会在 10 分钟后自动过期释放。

## 持久化与备份

### 数据目录

| 目录 | 内容 |
| --- | --- |
| `.runtime/data` | 会话锚点密钥、Claude 隐私存储（`veil/`）、更新状态、备份暂存 |
| `.runtime/logs` | 应用日志，以及按需开启的 OAuth 恢复记录和请求转储 |
| `.runtime/postgres` | PostgreSQL 数据 |
| `.runtime/redis` | Redis AOF |

`docker compose down` 不会删除这些目录；删除 `.runtime` 会永久丢失所有本地数据。

> [!IMPORTANT]
> 账号凭据以明文 JSON 存在 PostgreSQL 中。数据库、备份文件、`config.yaml` 和日志目录都要按凭据级别保护。

### 日志与保留窗口

开启文件日志（`host.logging.file.enabled`）后，日志写在 `.runtime/logs/`，文件名为 `muxrelay-<类别>.YYYY-MM-DD[.N].log[.gz]`：

| 类别 | 内容 | 保留配置 | 默认 |
| --- | --- | --- | --- |
| `application` | 普通应用日志 | `host.logging.file.retention_days` | 7 个完整自然日加当天 |
| `oauth-recovery` | OAuth 恢复记录（默认关闭） | 同上 | 同上 |
| `request-dump` | 完整请求/响应报文（默认关闭） | `host.logging.request_dump_retention_days`，可用小数 | 24 小时 |

- 日志**只按时间清理，不按数量或磁盘空间清理**，请自行监控磁盘余量
- 单个分片的大小由必填项 `max_file_size_mb` 决定（模板为 20 MiB），关闭的分片会压缩成 `.log.gz`，检索时要同时搜 `.log` 和 `.log.gz`
- **开启文件日志后，stdout 只输出启动信息**，`docker logs` 看不到业务错误不代表没出错
- 日志写入跟不上时会丢弃记录而不是阻塞请求，此时 `/healthz` 的 `file_logging` 会报告异常

**OAuth 恢复记录**（`host.logging.oauth_recovery`）会在每次成功拿到 OpenAI 令牌时把令牌写进独立文件，用于数据库故障时找回凭据。**请求转储**（`host.logging.request_dump`）会记录原始请求和响应。这两项都包含明文凭据和用户内容，只在必要时临时开启，并严格控制 `.runtime/logs` 的访问权限。

## 请求错误排查

1. **记下基本信息**：故障时间、网关版本、客户端名称与版本、走的是 HTTP、SSE 还是 WebSocket。分清"上游返回的错误"、"网关返回的错误"和"客户端显示的文字"，客户端的统一提示往往不是根因
2. **拿到请求 ID**：响应头里的 `x-gateway-request-id` 和 `x-request-id` / `x-oai-request-id`（WebSocket 错误在错误消息的 `headers` 里）。在「请求分析」中按 ID 和时间搜索
3. **看错误详情**：核对上游状态、发送状态、尝试次数和失败阶段。需要反馈时在请求详情中「下载诊断」，诊断里的上游错误已经脱敏，但分享前仍要检查业务内容
4. **查日志**：在 `muxrelay-application.*.log(.gz)` 中按请求 ID 和时间搜索，关注 `attempt.started`、`attempt.failed`、`request.finished`
5. **找不到记录**：在"全部平台"下用 ID 搜索。还没选到账号就失败的请求不会出现在具体平台或账号的筛选里；鉴权失败、请求解析失败、执行前被拒绝的请求没有请求记录，在结果筛选中切到「网关错误」查看
6. **最后手段**：在能控制访问范围的前提下临时开启 `host.logging.request_dump` 复现一次，用完立即关闭。转储含凭据和用户正文，只摘取必要片段并人工脱敏，不要上传整个日志目录

查询接口见 [API：Dashboard、用量与错误](../docs/api.md#10-dashboard用量与错误)。

## 密码与轮换

| 密码 | 何时生效 | 如何修改 |
| --- | --- | --- |
| `admin.default_password` | 只在首次创建管理员时使用 | 之后在侧边栏底部「账户 → 修改管理员密码」修改，所有管理员会话随之失效 |
| `store.database.password` | 只在 PostgreSQL 数据目录为空、首次初始化时使用 | 先在 PostgreSQL 里改用户密码，再同步改 `config.yaml`，然后重启应用。只改配置会导致应用连不上数据库 |
| `store.redis.password` | 每次创建 Redis 容器时使用 | 改配置后重建 Redis 和应用容器，不需要删数据 |

轮换数据库或 Redis 密码请安排在维护窗口，避免过渡期间两边密码不一致。

**管理员 API 密钥**：外部系统需要调用管理接口时，在「账户 → 管理员 API 密钥」生成，请求时放在 `x-api-key` 头中。完整密钥只显示一次，重新生成会立即让旧密钥失效，不再需要时可以删除。它拥有完整管理权限，按管理员密码级别保管。

## 镜像升级与源码构建

### 升级 Docker 部署

```bash
docker compose -f deploy/compose.yaml pull muxrelay
docker compose -f deploy/compose.yaml up -d --no-build --wait muxrelay
```

升级前先看目标版本的发布说明。每个 Release 都附带配套的 `config.example.yaml` 和固定到该版本的 `compose.yaml`：对比新模板，把需要的新配置合并进现有 `config.yaml`，保留已有的凭据和自定义项。不要用模板覆盖现有配置，也不要拿 `main` 的模板配旧镜像。

**升级后请重新设置日限额。** 迁移 `0007` 已删除原日限额和日窗口，`0008` 恢复日限额，默认不限。即使从 `0006` 或更早版本直接升级，也要事先记录原上限。需要连续限制费用时，可先设置 7 日限额。

- 今日用量根据部署时区当日已完成的费用事件回填。旧业务备份中缺失的逐笔费用无法回填。
- 迁移 `0007` 新增的 30 日和累计限额默认不限。30 日窗口从迁移后首次通过预算检查的请求起算，每 720 小时重置。累计用量从完整的费用事件回填，费用历史不完整时从迁移时开始累计。
- `0008` 同时将 `0007` 升级时有效的 7 日窗口内、升级前的费用补入 30 日首期，扣除重叠部分。原上限和重置时间保持不变，未开始的周期仍等首次准入才计时。已设置 30 日限额的密钥按补后金额判断，达到上限会拒绝新请求。已重置、已换期或无法核实的用量不补。
- 管理接口使用 `dailyLimitUsd` 设置日限额，列表和详情用 `dailyUsedUsd` 读取今日金额，移除原 `today` 对象。重置接口传 `daily` 只清零日用量，`all` 同时清零四项。
- `GET /v1/usage` 返回 `daily`、`weekly`、`thirtyDay` 和 `lifetime`。CC Switch 重新导入后可查看四项用量。

数据库会在启动时自动执行新增迁移。迁移执行后不能直接换回旧镜像，回退需要用升级前的数据库备份加对应的旧镜像。迁移规则见[数据库迁移](../backend/migrations/README.md)。

### 选择镜像标签

通过 `MUXRELAY_IMAGE` 环境变量选择镜像，默认是 `latest`：

| 标签 | 来源 | 平台 |
| --- | --- | --- |
| `latest` | `main` 分支每次 CI 通过后自动构建 | amd64 |
| `sha-<提交前 12 位>` | 同上，固定到某个提交，可用于回退 | amd64 |
| `stable` | 最新正式版 | amd64、arm64 |
| `<版本号>` | 对应 Release | amd64、arm64 |

```bash
MUXRELAY_IMAGE=ghcr.io/gululu8023/muxrelay:stable docker compose -f deploy/compose.yaml up -d --no-build --wait
```

升级后可以在管理端的版本信息或镜像 digest 里确认实际运行的版本。

### 从源码构建镜像

克隆仓库并准备好配置和数据目录后，在仓库根目录执行。构建过程会自动准备前端依赖和 veil 源码：

```bash
MUXRELAY_VERSION="$(ruby -ryaml -e 'puts YAML.load_file("release/version.yaml").fetch("version").delete_prefix("v")')" \
MUXRELAY_GIT_SHA="$(git rev-parse HEAD)" \
MUXRELAY_BUILD_TIME="$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
docker compose -f deploy/compose.yaml build muxrelay
docker compose -f deploy/compose.yaml up -d --no-build --wait
```

前面三个变量只用于写入版本信息，可以省略。源码构建不支持管理端在线更新。

### 版本命名与升级规则

| 通道 | 版本格式 | 会收到的更新 |
| --- | --- | --- |
| Stable | `X.Y.Z` | 正式版 |
| RC | `X.Y.Z-rc.N` | RC、正式版 |
| Beta | `X.Y.Z-beta.N` | Beta、RC、正式版 |
| Alpha | `X.Y.Z-alpha.N` | Alpha、Beta、RC、正式版 |
| Exp | `X.Y.Z-exp.N` | 只收同一轮实验中编号更高的 exp |

- 管理端「系统更新」窗口默认按当前运行版本匹配通道，可以临时切换通道检查，但不会保存，也不会自动下载
- 只在同一个大版本内更新，不会降级
- 预发行版在 GitHub 上标记为 Pre-release，不影响 `stable` 镜像
- **Exp 是实验线**：不同实验之间、实验版与正式版之间不保证数据库兼容。从 exp 换回正式版，需要先备份，再在新数据库里迁移业务数据

更新器读取更新仓库 `main` 分支的 `release/version.yaml` 中的 `published` 字段来发现新版本，再到对应 Release 核对安装包和校验文件，不需要 GitHub 令牌。GitHub 限流时稍后重试即可，也可以直接下载 Release 手动升级。

### 管理端在线更新

Linux amd64、arm64 的官方构建（Docker 或二进制）支持在管理端在线更新；源码构建会显示不支持的原因。

流程：点「更新并重启」并确认一次 → 窗口依次显示下载安装、重启服务、服务恢复的进度和操作记录 → 新实例确认版本后提示「刷新页面」，刷新即加载新版本界面。回滚同样只确认一次，完成后自动重启。没有开启自重启时，安装完成后停在「等待重启」并显示原因，需要手动重启服务。回滚和重启都绑定确认时的目标版本；等待期间目标变化须刷新并重新确认。

更新成功后旧文件保留为 `*.backup`。在线回滚同时核对备份文件和受控更新记录的数据库迁移集：只有迁移集与当前运行版本一致的已验证备份才允许回滚；旧备份缺少迁移凭证、迁移集不同或文件被替换时，管理端会显示禁止回滚的原因。升级尚未重启时，仍可撤销到与当前运行文件完全一致的备份。回滚会交换文件和迁移凭证，未运行候选的迁移兼容性保持未知。数据库已经应用新迁移时，不要直接启动旧程序；需要恢复与旧程序匹配的数据库备份后再整体恢复发行文件。备份缺失或不可核实时，先核对数据库兼容性，再手动部署已核实的发行包。

二进制部署需要在 `config.yaml` 中开启自重启：

```yaml
host:
  system_update:
    deployment_mode: binary
    self_restart_enabled: true
    executable_path: '/opt/muxrelay/muxrelay'   # 可选，默认使用启动时的程序路径
```

修改后需要手动重启一次才生效。这三项也可以用环境变量 `MUXRELAY_DEPLOYMENT_MODE`、`MUXRELAY_ENABLE_SELF_RESTART`、`MUXRELAY_UPDATE_EXE_PATH` 设置，YAML 优先。

Compose 已预设好以下环境变量，一般不需要改：

| 变量 | 说明 |
| --- | --- |
| `MUXRELAY_UPDATE_REPOSITORY` | 更新来源仓库，格式 `owner/repo`，默认 `Gululu8023/muxrelay` |
| `MUXRELAY_GITHUB_API_BASE` | 固定为 `https://api.github.com/repos` |
| `MUXRELAY_UPDATE_EXE_PATH`、`MUXRELAY_WEB_DIST_DIR` | 容器内的程序和前端目录 |
| `MUXRELAY_ENABLE_SELF_RESTART` | 允许管理端重启；进程退出后由 Compose 的 `restart: unless-stopped` 拉起 |

更新状态和锁文件在 `.runtime/data/update-state.json`、`update.lock` 和 `update-tmp/`，排查更新问题时可以查看。部署时必须保留完整的程序和 `web/dist`，两者成套更新。

## 备份与恢复

### 备份什么、怎么备份

| 内容 | 方式 |
| --- | --- |
| 账号、密钥、设置、额度和用量汇总 | 管理端 S3/R2 业务备份 |
| Claude 隐私存储（映射库、标记文件、自定义规则） | 业务备份自动附带，与数据库归档同属一条记录 |
| Claude 隐私存储**主密钥** | **不进入任何自动备份**，单独加密保管 |
| 完整请求记录、诊断和审计历史 | PostgreSQL 整库备份，或停库后备份 `.runtime/postgres` |
| 部署配置 | 单独备份 `deploy/config.yaml` 和自定义的 `compose.yaml` |
| 日志 | 单独备份 `.runtime/logs` |

不要在 PostgreSQL 运行时直接复制数据目录当作备份。

### 备份内容与限制

在「数据备份」页面配置 S3/R2、定时计划和保留策略，备份文件为 `.sql.gz`。为了控制体积，**业务备份不包含**请求明细、诊断和审计日志：

- 恢复后，全局请求数、Token 和费用按小时汇总保留，可以看总量和趋势，但看不到单条请求，也不能按密钥或账号筛选
- 密钥的每日、7 日、30 日窗口和累计用量会保留，恢复后继续计费
- 需要完整历史就用 PostgreSQL 整库备份

其他说明：

- 官方镜像自带与数据库同版本的 `pg_dump`；自己换了 PostgreSQL 版本要同步核对
- 备份先压缩暂存在 `.runtime/data/backup-staging`，磁盘需预留一份最大归档的空间（有 Claude 隐私存储时再加一份映射库压缩包）
- Claude 隐私存储已初始化时，每条备份会在数据库之后再导出 `.veil.tar.gz`，两个都上传成功才算完成。映射库只增不删，后导出的快照一定覆盖数据库可能引用的全部映射
- 统计数据重建期间备份会失败，等重建完成后重试
- OpenAI 的主动重置卡由上游保管，不在备份范围内

### 人工恢复数据库

目前没有在线恢复功能，需要离线操作。备份只能恢复到 MuxRelay 实例。恢复后程序会在启动时执行新增迁移，不要用比生成备份时更旧的程序版本启动。

1. 先备份现有数据库，**停止应用**
2. 核对归档的 SHA-256 与备份记录一致，执行 `gzip -t backup.sql.gz` 检查完整性
3. 用与数据库版本匹配的 `psql` 恢复到一个**空的**目标库：

   ```bash
   set -o pipefail
   gzip -dc backup.sql.gz | psql -X --single-transaction --set=ON_ERROR_STOP=1 --password \
     --dbname='postgresql://restore_user@127.0.0.1:5432/restore_db'
   ```

4. **应用保持停止**，检查恢复出来的备份设置：禁用旧的定时计划，处理还没完成的备份记录（状态为 `queued`、`dumping`、`uploading`、`deleting`）和到期清理规则。否则应用一启动，可能按旧计划执行任务，甚至删掉远端的备份文件
5. 使用**空 Redis** 启动应用，核对账号、密钥、配置、用量汇总和 Claude 隐私状态
6. 确认无误后再接入流量，重新测试 S3 连接并设置备份计划

只关闭定时备份不会停止后台的未完成任务恢复和到期删除。无法确认这些记录的影响时，不要把恢复后的数据库接入正在运行的应用。

### Claude 隐私存储恢复

备份记录带有隐私存储时，可以在「数据备份」的记录中「下载隐私数据归档」，取得同名的 `.veil.tar.gz`。它**必须和同一条记录的数据库归档一起恢复**，不能混用不同记录的文件。归档里不含主密钥。

1. 保持应用停止，核对归档 SHA-256 与记录中的 `privacyStore.sha256` 一致，并用 `gzip -t` 检查
2. 准备一个**空的** veil 目录，解包并放回主密钥：

   ```bash
   install -d -m 0700 .runtime/data/veil
   tar -xzf backup.veil.tar.gz -C .runtime/data/veil
   install -m 0600 /secure/path/master.key .runtime/data/veil/master.key
   ```

   文件要归运行用户所有（官方镜像为 `muxrelay`）。用 `VEIL_MASTER_KEY` 环境变量提供密钥时不需要放 `master.key`
3. 归档里有 `rules.toml` 时，放回 `veil.rules_file` 指向的位置，并把 `veil.initialize_store` 设为 `false`
4. 按[人工恢复数据库](#人工恢复数据库)恢复同一条记录的数据库归档，用空 Redis 启动
5. 在「隐私脱敏 → Claude 脱敏」确认状态为"运行中"，且主密钥指纹与归档中 `manifest.json` 的 `keyFingerprint` 一致。密钥不对时只有 Claude 入口不可用，其他功能正常

恢复后客户端需要新开 Claude 会话。主密钥丢失时映射库无法解密，只能配置新卷、开始新会话。

## 配置参考

### config.yaml

以 [config.example.yaml](config.example.yaml) 为准，修改后重启生效。相对路径以 `config.yaml` 所在目录为基准。

| 键 | 说明 | 模板值 / 默认 |
| --- | --- | --- |
| `veil.data_directory` | Claude 隐私存储目录，相对 `host.runtime_data_dir` | `veil` |
| `veil.rules_file` | 自定义脱敏规则文件；`null` 使用内置规则 | `null` |
| `veil.max_mappings` | 映射数量上限，达到后需要新映射的请求失败 | `1000000` |
| `veil.max_parallel_operations` | 脱敏与还原的并行上限 | `32` |
| `veil.initialize_store` | 首次启动自动生成主密钥和映射库；从备份恢复时设为 `false` | `true` |
| `host.timezone` | 部署时区，见[部署时区](#部署时区) | — |
| `host.listen.host`、`host.listen.port` | 监听地址；Docker 中由环境变量覆盖 | `127.0.0.1`、`8080` |
| `host.runtime_data_dir` | 会话锚点、更新状态、备份暂存和隐私存储的根目录 | `../.runtime/data` |
| `host.logging.*` | 日志级别、stdout、文件日志、OAuth 恢复记录和请求转储，见[日志与保留窗口](#日志与保留窗口) | — |
| `host.system_update.*` | 二进制部署的在线更新与自重启，见[管理端在线更新](#管理端在线更新) | 注释状态 |
| `host.worker_shutdown_timeout_seconds` | 停机时后台任务的收尾时间 | `30` |
| `store.database.url`、`store.database.password` | PostgreSQL 地址与密码，密码不要写进 URL | — |
| `store.redis.url`、`store.redis.password` | Redis 地址与密码，ACL 用户写在 URL 中，见 [Redis ACL 用户](#redis-acl-用户) | — |
| `store.pool.max_connections` | 应用数据库连接池上限 | `20` |
| `store.pool.acquire_timeout_seconds` | 获取连接的等待时限 | `5` |
| `store.pool.observability_timeout_seconds` | 统计与观测查询的保护时限 | `120` |
| `admin.session_ttl_minutes`、`admin.session_absolute_ttl_minutes` | 管理员不活动期限与最长有效期 | `10080`、`43200` |
| `admin.default_username`、`admin.default_password` | 首次创建管理员使用的账号和密码 | `muxadmin`、空 |
| `client.session_ttl_minutes` | 密钥持有人登录用量页的会话有效期 | `1440` |
| `api.asset_directory` | 管理端静态文件目录 | `../frontend/dist` |
| `api.cors_allowed_origins` | 允许跨域访问的来源列表；同源部署保持为空 | `[]` |
| `api.request_timeout_seconds` | HTTP 返回响应头之前的等待上限，`null` 不限制 | `null` |
| `api.request_id_header` | 注入和回传请求 ID 的响应头名 | `x-request-id` |
| `api.trusted_proxies` | 管理审计和登录限流使用的可信代理 IP / CIDR | `[]` |
| `api.client_ip_header` | 可信代理提供的客户端地址头 | `x-forwarded-for` |
| `openai.residency`、`openai.account_routing_override` | 原样发送的 OpenAI 请求头，`null` 删除该头，见[启动后的运行设置](#启动后的运行设置) | `us`、`null` |
| `openai.ws_pool.*` | 上游 WebSocket 连接池：`enabled`、`max_age_ms`、`max_connecting`、`idle_timeout_ms`、`stream_idle_timeout_ms` | `true`、55 分钟、`8`、5 分钟、5 分钟 |
| `services.*` | 供 Compose `extends` 使用的启动桥接，放应用环境变量和数据库、Redis 的密码参数，见[小内存优化](#小内存优化) | — |

未知字段在启动时提示字段名并忽略，缺少必填项会停止启动。

### 环境变量

项目不读取 `.env` 文件。Compose 已为容器设置好需要的变量，一般不需要修改。

| 变量 | 用途 |
| --- | --- |
| `MUXRELAY_IMAGE` | Compose 使用的应用镜像，见[选择镜像标签](#选择镜像标签) |
| `MUXRELAY_SERVER_HOST`、`MUXRELAY_SERVER_PORT` | 监听地址，覆盖 `host.listen` |
| `MUXRELAY_DATABASE_URL`、`MUXRELAY_REDIS_URL` | 数据库与 Redis 地址，覆盖 `config.yaml` 中的 URL |
| `MUXRELAY_DATABASE_PASSWORD`、`MUXRELAY_REDIS_PASSWORD` | 以环境变量提供原始密码，不需要 URL 编码 |
| `MUXRELAY_WEB_DIST_DIR` | 管理端静态文件目录，覆盖 `api.asset_directory` |
| `MUXRELAY_DEPLOYMENT_MODE`、`MUXRELAY_ENABLE_SELF_RESTART`、`MUXRELAY_UPDATE_EXE_PATH` | 部署模式、允许自重启、程序路径；`config.yaml` 中设置时以 YAML 为准 |
| `MUXRELAY_UPDATE_REPOSITORY`、`MUXRELAY_GITHUB_API_BASE` | 更新来源仓库与 GitHub API 地址 |
| `MUXRELAY_UPDATE_STATE_FILE`、`MUXRELAY_UPDATE_LOCK_FILE`、`MUXRELAY_UPDATE_TEMP_DIR` | 更新状态文件、锁文件和临时目录，默认位于 `host.runtime_data_dir` |
| `VEIL_MASTER_KEY` | 以环境变量提供 Claude 隐私存储主密钥，优先于 `master.key` 文件 |
| `MUXRELAY_WS_AUDIT_DIR` | 排障用：把上游 WebSocket 握手和消息写入该目录。请求头已脱敏，但消息含用户内容，只在必要时临时开启 |
| `MUXRELAY_VERSION`、`MUXRELAY_GIT_SHA`、`MUXRELAY_BUILD_TIME`、`MUXRELAY_BUILD_TYPE` | 只在构建镜像时写入版本信息，见[从源码构建镜像](#从源码构建镜像) |
