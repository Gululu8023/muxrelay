# 发行指南

本文面向仓库维护者，说明如何发布 MuxRelay 的正式版本，以及发布中途失败时如何恢复。

版本号写在 `release/version.yaml`，发行平台只有 Linux amd64 和 arm64（`release/platforms.yaml`）。

## 两种构建

| | 触发方式 | 产物 |
| --- | --- | --- |
| **main 构建** | 推送到 `main` 且对应源码的 CI 通过 | 复用 CI 已验证的 amd64 镜像，发布 `sha-<提交前 12 位>`；提升前核对 main 和 CI 后更新 `latest` |
| **正式发行** | 手动运行 Release 工作流或推送符合条件的 `v*` tag | 两个架构的二进制包、校验文件、部署模板、版本号镜像和 GitHub Release；二进制包与镜像都附带 `LICENSE`、`NOTICE` 和 `licenses/` |

### main 构建的流程

1. **CI 构建候选镜像**：main push 的 CI 构建候选镜像并推到 GHCR，候选标签不影响 `latest` 和 `stable`。PR 只在 runner 本机验证，不推送候选镜像
2. **保存已验证产物**：候选镜像通过扫描和启动验证后，导出二进制和前端，连同镜像 digest、源码 SHA、版本、构建类型、构建时间、工具链和文件 SHA-256，保存为 `verified-build-linux-amd64` artifact，保留 7 天
3. **发布提交镜像**：`Docker image` 工作流下载该次 CI 的指定 artifact，核对后按 digest 发布 `sha-` 标签，不重新编译或构建
4. **提升 `latest`**：提升前重新核对 main 最新提交、CI 结果和 artifact ID；源码已经变化或 CI 重跑产生了新产物时，旧任务不能覆盖 `latest`

几条规则：

- artifact 缺失或过期时，`Docker image` 跳过提升，提示重跑对应提交的 CI，不自行构建
- 发布机器人写回 `published` 的提交不触发 CI。main 只多出这类提交时，可以复用原提交的成功结果，镜像记录原源码 SHA；源码或构建版本变化则必须有该提交的成功 CI
- Release 不改动 `latest`
- 依赖审计每次重新获取漏洞数据；每周的容器安全检查直接扫描 `latest` 和 `stable` 现有的 amd64 镜像 digest，不重新构建

## 发布步骤

### 1. 准备版本提交

把以下内容随待发布的代码一起提交到 `main`：

- `release/version.yaml` 中的 `version`。格式为 `X.Y.Z`，或带 `-alpha.N`、`-beta.N`、`-rc.N`、`-exp.N` 后缀（`N` 从 1 开始），可以附带 SemVer 构建元数据
- `release/notes.md`，第一行必须是 `# v<version>`，正文写本次的实际变化和升级注意事项

**不要手动修改 `published` 字段**，它由发布成功后的工作流自动维护。所有发行提交都必须在 `main` 上，实验版本也不例外。

### 2. 触发发布

正常发版推送版本 tag。先确认版本提交已同步到 `main`，并等待该准确 commit SHA 的本仓库 main push CI 成功；不能用其他提交或 PR 的结果替代。

**方式一：本地脚本（正常入口）**

需要 Bash、Git、Ruby、已登录的 GitHub CLI 和推送 tag 的权限。当前分支必须是 `main`，与远端一致，且没有未提交的改动。

```bash
bash release/publish --check X.Y.Z   # 只读预检，会查询远端
bash release/publish X.Y.Z           # 创建并推送 tag，自动触发 Release 工作流
```

脚本不会修改版本号、提交或推送 `main`。直接推送符合条件的 `v*` tag 效果相同。推送 tag 后跟踪该 tag 与发行 SHA 的工作流至完成，并核验公开产物；无需再手动运行一次工作流。

**方式二：GitHub 页面（备用入口）**

打开 [Release 工作流](https://github.com/Gululu8023/muxrelay/actions/workflows/release.yml)，点 **Run workflow**，分支选 `main`，填写 `v<version>`，不要勾选 `index_only`。一次发版选择一个启动入口，避免推送 tag 后重复 dispatch。

- tag 不存在：工作流核对 `main` 的提交、版本号和发布说明后创建 tag，并在同一次运行里继续发行；不等待另一次 tag 工作流
- tag 已存在：核对其提交在 `main` 历史内且版本和说明一致；恢复前先判断是否已推送版本镜像
- Release 已公开：按下方[失败恢复](#失败恢复)使用 `index_only`，不重新构建

tag 一旦创建就不再移动。发现代码需要修改，就发一个新版本。

### 3. 工作流做了什么

工作流依次执行：解析发行提交 → 质量检查、依赖审计和产物准备 → 归档校验与容器验证 → 生成产物证明、签名镜像 → 公开 Release → 更新发布通道。

产物复用规则：

- 同一提交的 main CI 正在运行时，Release 先等它完成
- 有成功 CI 的有效 artifact 时，复用其中的前端、amd64 二进制和镜像 digest，只补建 arm64；复用的产物保留原构建时间，arm64 记录自己的构建时间
- 没有可用 artifact（不存在或已过期）时，在 Release 内构建全部产物
- 下载的产物与源码 SHA、版本、构建类型、工具链或文件哈希不符时直接失败，不用重新构建掩盖问题
- 复用产物不省略检查：依赖审计、镜像扫描和最终镜像验证每次都执行
- 本次只改了版本号和发布说明，且父提交有成功的 `main` 后端 CI 时，复用那次后端检查结果

需要重新运行后端质量检查时，CI 与 Release 共用 Rust 编译缓存：Cargo 下载缓存与 `target` 分开保存，`target` 按工具链、runner、编译配置和源码提交区分，并可恢复相同配置下的旧提交缓存。只有成功的 `main` 非 PR 检查保存缓存；新缓存需先由 CI 填充，实际命中和耗时以远端工作流为准。Cargo 仍会按源码和时间戳判断是否重编，缓存命中不代替成功的测试证据。质量检查缓存与发行构建缓存保持独立。

| 发布内容 | 结果 |
| --- | --- |
| 比当前 stable 更高的正式版 | 同时更新 `stable` 镜像和 GitHub Latest |
| alpha、beta、rc、exp | 标记为 Pre-release，不动 `stable` 和 GitHub Latest |
| 所有版本 | 公开后把版本写入 `main` 上 `release/version.yaml` 的 `published`，管理端的在线更新据此发现新版本 |

### 4. 发布后核对

- Release 的 tag、全部附件和 SHA-256
- 版本号镜像包含两个架构
- `stable` 指向是否符合预期
- `main` 上的 `published` 已更新

只改了 `version` 或者 `latest` 构建成功，都不等于正式发行成功。从未发布过任何版本时，`published: {}` 是正常状态。

## 失败恢复

工作流在不同阶段失败，恢复方式不同：

| 失败时已完成到 | 怎么恢复 |
| --- | --- |
| tag 已创建，构建或校验失败 | 修复外部问题后，重跑原任务中失败的 job；也可以从 `main` 对同一个 tag 重新触发。需要改代码就发新版本 |
| 草稿 Release 已上传，版本镜像还没推送 | 重跑失败的 job，草稿可以补齐附件 |
| 版本镜像已推送，Release 还没公开 | **只**重跑失败的 publish job，它会复用已验证的二进制和镜像。不能重新构建去覆盖已有的版本镜像 |
| Release 已公开，但 stable / GitHub Latest / published 没更新 | 从 `main` 手动运行 Release，填原 tag，勾选 `index_only` |

`index_only` 只补做发布通道的更新：先核对已公开的 Release、附件和版本镜像，再更新 `stable` 和 `published`，不会构建或上传任何东西。它同样会防止旧版本把 stable 回退。如果多个版本同时写 `published` 产生冲突，重新运行一次即可。

几条通用规则：

- 已存在的版本镜像只允许同一 digest 的恢复，不会被重新构建的结果覆盖
- 已公开 Release 的附件不会重新上传
- 本地推送 tag 失败时，先确认远端是否已经收到，不要把 tag 改指到别的提交
- 已公开的版本发现问题，发新版本修复

## 仓库保护

仓库里提供了两份可审阅的规则集配置，但**提交文件本身不会改变 GitHub 设置**，需要管理员手动应用：

| 配置 | 效果 |
| --- | --- |
| [main.json](../.github/rulesets/main.json) | `main` 禁止删除和强制推送，允许正常提交和发布机器人更新 `published` |
| [release-tags.json](../.github/rulesets/release-tags.json) | `v*` tag 允许创建，禁止删除和修改，没有任何绕过账号 |

可以在 Settings → Rules → Rulesets 中导入，或用 [Rulesets API](https://docs.github.com/en/rest/repos/rules)。已有同名规则时按 ID 更新，避免重复创建：

```bash
gh api repos/Gululu8023/muxrelay/rulesets
gh api --method POST repos/Gululu8023/muxrelay/rulesets --input .github/rulesets/main.json
gh api --method POST repos/Gululu8023/muxrelay/rulesets --input .github/rulesets/release-tags.json
```

权限相关：

- Release 工作流需要 `contents: write`（创建 tag、发布 Release、更新 `published`）和 `packages: write`（推送镜像）
- 镜像发布到 GHCR 使用工作流自带的 `GITHUB_TOKEN`，不需要额外的 PAT。首次发布后，需要在 GitHub Packages 里把镜像设为 Public，服务器才能匿名拉取
- 开启分支保护时必须保留 `main` 的直接写入能力，否则工作流无法提交 `published`。如果以后要求所有改动都走 PR，需要同时改造这一步

其他：保留 CI、Dependabot 和安全扫描。Dependabot 的 `npm` 生态同时覆盖 pnpm，不要改成不存在的 `pnpm` 生态。
