# chain-scanner

Alloy + SeaORM 实现的 EVM 扫链入库服务。

## 服务配置

当前服务固定扫描 Bohr RPC：

- RPC: `https://rpc.bohr.life/`
- Chain ID: `968`
- Database: `mysql://root:root@127.0.0.1/chain-scanner`
- Confirmations: `6`

服务启动后会校验 RPC 返回的 `chainId` 必须为 `968`。

## 数据库

程序启动时会自动执行 `CREATE DATABASE IF NOT EXISTS`，并创建：

- `chains`: 链信息、RPC、最新高度、确认高度、已扫高度
- `blocks`: 区块信息
- `transactions`: 区块内交易

如果数据库里已经有 `blocks` 数据，服务会从当前链已入库最高区块的下一个区块继续扫描；如果没有历史数据，会从当前确认高度开始扫。

## 运行服务

```bash
cargo run
```

停止服务：

```bash
Ctrl-C
```