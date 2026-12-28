# xss-receiver-rs

简体中文 | [English](./README.en.md)

xss-receiver-rs 是一个使用 Rust 编写的 HTTP / DNS 请求接收平台, 用于接收回调,
调试接口和安全测试. 通过 Web 管理后台, 可以配置响应并查看收到的请求.

- HTTP / DNS 路由支持精确匹配和正则匹配, 可返回静态内容或使用 JavaScript 自定义响应.
- 临时 Webhook 提供带有效期的接收地址.
- 请求日志支持表达式过滤, 并可查看请求内容, 来源和 IP 归属地.
- 管理后台提供文件, 路由, 日志, 用户和 API Token 管理.

后端使用 Rust, axum 和 PostgreSQL, 脚本引擎使用 QuickJS-NG.
前端使用 Vue 3, Vuetify 和 Monaco Editor, 构建后随服务端一起发布.

## 部署

### Docker Compose

准备 Docker 和 Docker Compose, 克隆本仓库. 以下命令均在仓库根目录执行.
[Compose 配置](./docker/docker-compose.yml) 包含 PostgreSQL 和服务端,
默认使用预构建镜像 `ghcr.io/rmb122/xss-receiver-rs:latest`.

先编辑 [docker/config.toml](./docker/config.toml), 替换 `${REPLACE_ME}` 占位符:

- `http_server.jwt_secret`: 设置随机密钥. 留空会在每次启动时生成新密钥, 使已有登录会话失效.
- `http_server.admin_prefix`: 设置后台路径, 例如 `/super_admin/`, 不能使用根路径 `/`.

启动服务并查看日志:

```bash
docker compose -f docker/docker-compose.yml up -d
docker compose -f docker/docker-compose.yml logs server
```

服务自动初始化数据库, 首次启动时会在 `admin user created` 日志中输出管理员用户名和密码.
使用上述后台路径时, 访问 `http://<host>:8000/super_admin/` 登录.
数据库和上传文件分别保存在 `docker/db_data/` 和 `docker/app_data/`.

### 公开地址和 DNS

按需在配置文件中设置:

| 配置项                     | 用途                                                             |
| -------------------------- | ---------------------------------------------------------------- |
| `http_server.public_url`   | HTTP Webhook 使用的公开地址, 例如 `https://receiver.example.com` |
| `dns_server.listen`        | DNS 监听地址, 例如 `0.0.0.0:53`; 留空关闭 DNS 服务               |
| `dns_server.public_domain` | DNS Webhook 使用的域名后缀, 例如 `dns.example.com`               |

Webhook 需要启用对应协议的监听并配置公开地址. 公开地址留空时, 仍可使用已启用服务的普通路由.
使用 DNS 服务时, 还需在 Compose 配置中发布 `53/udp`, 并将所用域名的 DNS 查询委派到本服务.

如果 `public_url` 包含路径前缀, 例如 `https://example.com/receiver`,
反向代理需要在转发请求前去掉 `/receiver`. 此时后台地址为
`https://example.com/receiver/super_admin/`.

其他配置见 [config_example.toml](./config_example.toml). 修改配置后重启服务:

```bash
docker compose -f docker/docker-compose.yml restart server
```

### 从源码构建镜像

先完成上述部署配置, 再下载 IP 归属地数据库并构建:

```bash
sh docker/download_ip2region.sh
docker compose -f docker/docker-compose.yml up -d --build
```

下载脚本需要 `curl`, 必须从仓库根目录运行.

## 本地开发

### 环境准备

- Rust nightly 和 Cargo.
- Node.js (`^20.19.0 || >=22.12.0`) 和 pnpm.
- PostgreSQL, 并创建一个开发数据库.
- C 编译工具链, `pkg-config` 和 `curl`.

以下命令均在仓库根目录执行. 先安装前端依赖并构建页面, 再编译后端:

```bash
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build
sh docker/download_ip2region.sh
cp config_example.toml config.toml
```

编辑 `config.toml`, 将 `system.db_url` 指向开发数据库,
将 `system.storage_path` 设为可写的数据目录, 并设置 `http_server.jwt_secret`.
本地开发保留 `http_server.admin_prefix = "/super_admin/"` 和 HTTP 端口 `8000`.

### 启动开发服务

启动后端:

```bash
cargo +nightly run --locked -- config.toml
```

首次启动的管理员账号密码见终端日志. 访问 `http://localhost:8000/super_admin/`
可使用已构建的管理后台.

开发前端时, 保持后端运行, 在另一个终端启动 Vite:

```bash
pnpm --dir frontend dev
```

打开 Vite 输出的地址. 开发代理默认将 `/super_admin` 下的请求转发到 `http://127.0.0.1:8000`.
若修改后台路径或端口, 同步调整 [Vite 配置](./frontend/vite.config.ts) 和
[开发环境变量](./frontend/.env.development).

### 常用命令

| 操作           | 命令                             |
| -------------- | -------------------------------- |
| 检查 Rust 格式 | `cargo +nightly fmt --check`     |
| 运行后端测试   | `cargo +nightly test --locked`   |
| 检查前端类型   | `pnpm --dir frontend type-check` |
| 格式化前端代码 | `pnpm --dir frontend format`     |

数据库集成测试默认跳过. 使用独立的空 PostgreSQL 测试库运行:

```bash
TEST_DATABASE_URL='postgres://user:password@localhost/xss_receiver_test' \
  cargo +nightly test --locked -- --ignored
```

前端浏览器测试需要先安装 Chromium headless shell, 安装一次即可:

```bash
pnpm --dir frontend exec playwright-core install chromium --only-shell
pnpm --dir frontend test
```

构建发布版本:

```bash
pnpm --dir frontend build
cargo +nightly build --locked --release
./target/release/xss-receiver-rs config.toml
```

接口和脚本的使用说明见 [管理 API](./skills/xss-receiver/admin-api.md) 和
[脚本引擎文档](./skills/xss-receiver/script-engine.md).
项目采用 [AGPL-3.0-only](./LICENSE) 许可证.
