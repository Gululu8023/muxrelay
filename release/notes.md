# v1.5.0-beta.3

本版本修复了通过 HTTP 访问 MuxRelay 时，启用 MuxSense 后无法预览和复制客户端配置的问题。

## 客户端配置

- 管理端和密钥用量页的「使用密钥」弹窗均支持 HTTP 和 HTTPS 网关地址，适用于公网、内网和本机部署。
- 单独配置 MuxSense 或在 Codex 中同时配置 MuxSense 时，生成的启动命令均使用 [MuxSense MCP v0.1.0-beta.2](https://github.com/Gululu8023/muxsense-mcp/releases/tag/v0.1.0-beta.2)。无需新增配置项。

## 升级说明

已接入旧版 MuxSense 的用户如需连接 HTTP 网关，可重新复制 MuxSense 配置，或将现有启动命令中的包版本更新为 `muxsense-mcp@0.1.0-beta.2`。原有网关接口、鉴权和计费逻辑保持不变。视频文件仍通过 HTTPS 直传至签名存储。

详见[接入指南](https://github.com/Gululu8023/muxrelay/blob/v1.5.0-beta.3/deploy/README.md#muxsense-mcp)。
