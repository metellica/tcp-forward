# tcp_forward

一个"单端口多协议"的 TCP 转发服务：同一个监听端口上，根据连接开头的少量字节自动识别协议（当前支持 **HTTP 明文**、**TLS** 与 **SSH**），并转发到对应的后端地址。未知协议会直接断开连接。

## 功能

- 单端口监听：`listen` 一个 TCP 地址。
- 协议识别与分流：
  - **SSH**：前缀以 `SSH-` 开头。
  - **HTTP/1.x**：请求行以常见方法开头（如 `GET `、`POST ` 等）。
  - **HTTP/2 (h2c)**：识别客户端 preface `PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n`。
  - **TLS**：识别 TLS ClientHello 消息（透明转发，不做 TLS 终止）。可用于 HTTPS、TLS-wrapped 的其他协议等。
- 按配置转发到后端：识别后直接做 TCP 层双向转发（不做 HTTP 层解析/改写）。
- 可扩展：后续可新增更多协议 matcher（例如 MySQL、Redis 等）。

## 限制与说明

- TLS 是**透明转发**，不做 TLS 终止，后端必须支持 TLS。
- HTTP 后端是"明文 HTTP（h1/h2c）"的 TCP 透传，不做 header 改写、不做负载均衡。
- 每个协议只支持配置一个后端（`routes` 内同一协议不能重复）。
- 协议识别依赖"客户端先发数据"。对于 server-first 协议（如部分 SSH 实现等服务端先发 banner），需等到 `peek_timeout_ms` 超时才会断开。

## 快速开始

### 1) 编译

```bash
cargo build
```

### 2) 准备配置

参考示例：`config.example.yaml`

```yaml
listen: "0.0.0.0:10080"
peek_timeout_ms: 200
max_peek_bytes: 1024
routes:
  - match: http
    backend: "127.0.0.1:8080"
  - match: tls
    backend: "127.0.0.1:8443"
  - match: ssh
    backend: "127.0.0.1:22"
```

字段说明：

- `listen`: 监听地址（必须是 `IP:PORT`）。
- `peek_timeout_ms`: 协议检测超时（毫秒）。在此时间内循环读取客户端数据直到识别成功或超时。
- `max_peek_bytes`: 协议检测最大读取字节数。超过此值仍无法识别则断开。
- `routes`: 路由表
  - `match`: `http`、`tls` 或 `ssh`
  - `backend`: 后端地址 `IP:PORT`

### 3) 校验配置（可选）

```bash
cargo run -- --config config.example.yaml --validate-only
```

### 4) 启动服务

```bash
cargo run -- --config config.example.yaml
```

日志级别：

```bash
RUST_LOG=info cargo run -- --config config.example.yaml
```

## 验证示例

假设你本机起一个 HTTP 后端：

```bash
python3 -m http.server 8080
```

启动本程序监听 `10080` 后：

- HTTP 访问（会被识别为 HTTP 并转发到 `127.0.0.1:8080`）：

```bash
curl -v http://127.0.0.1:10080/
```

- TLS 访问（会被识别为 TLS 并转发到 `127.0.0.1:8443`）：

```bash
curl -k https://127.0.0.1:10080/
```

或使用 openssl 测试：

```bash
openssl s_client -connect 127.0.0.1:10080
```

- SSH 访问（会被识别为 SSH 并转发到 `127.0.0.1:22`）：

```bash
ssh -p 10080 127.0.0.1
```

未知协议会直接断开连接。

## 开发与测试

```bash
cargo test
```

当前单测覆盖协议识别逻辑（HTTP/TLS/SSH/unknown）。

