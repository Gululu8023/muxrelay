# v1.5.0-beta.4

本版本为视频读取接口增加了游标分页功能，并简化了 Codex 和 Claude Code 的客户端配置。

## 视频分页读取

- 同一视频片段的内容分多页返回时，支持分页的客户端可沿用原视频 ID 和读取参数，通过网关返回的游标获取后续画面与音轨，无需重新上传视频。
- 每个游标仅可使用一次，并与客户端密钥、视频、上游 OAuth 账号及读取参数绑定。网关会区分游标失效、读取参数不一致和媒体响应超限等情况，便于客户端处理。

## 客户端配置

- 管理端和密钥用量页统一提供 Codex 与 Claude Code 两种配置。MuxSense 的配置入口已整合至 Codex，选择「开启音视频理解支持」即可一并复制。
- Codex 配置默认写入完整密钥，首次使用时无需登录。如需在登录时输入密钥，可按配置中的注释调整。
- 各平台统一通过 `npx` 启动 `muxsense-mcp@latest`，版本由 npm 的 `latest` 标签决定。CC Switch 仍仅导入模型服务配置。

## 升级说明

- 已有客户端配置不会自动更改。使用视频分页功能需要客户端支持游标续读。其他 MCP 客户端的配置示例见 [MuxSense MCP](https://github.com/Gululu8023/muxsense-mcp)。
- 页面预览会隐藏密钥，复制的配置包含完整密钥。请妥善保管配置文件，避免分享或提交至代码仓库。

详见[客户端接入指南](https://github.com/Gululu8023/muxrelay/blob/v1.5.0-beta.4/deploy/README.md#客户端配置)和[视频接口文档](https://github.com/Gululu8023/muxrelay/blob/v1.5.0-beta.4/docs/api.md#video-media-api)。
