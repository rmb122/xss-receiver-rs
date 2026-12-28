# xss-receiver-rs

[简体中文](./README.md) | English

xss-receiver-rs is an HTTP / DNS request receiver written in Rust for collecting callbacks,
debugging integrations, and authorized security testing. Its web admin panel lets you configure
responses and inspect incoming requests.

- HTTP / DNS routes support exact and regex matching, with static or JavaScript responses.
- Temporary webhooks provide receiver addresses with an expiration time.
- Request logs support expression filters and show request contents, sources, and IP geolocation.
- The admin panel manages files, routes, logs, users, and API tokens.

The backend uses Rust, axum, and PostgreSQL, with QuickJS-NG for scripting.
The frontend uses Vue 3, Vuetify, and Monaco Editor and is built and shipped with the server.

## Setup

### Docker Compose

Install Docker and Docker Compose, then clone this repository. Run all commands below from the
repository root. The [Compose configuration](./docker/docker-compose.yml) includes PostgreSQL and
the server, using the prebuilt image `ghcr.io/rmb122/xss-receiver-rs:latest` by default.

Edit [docker/config.toml](./docker/config.toml) and replace the `${REPLACE_ME}` placeholders:

- `http_server.jwt_secret`: Set a random secret. An empty value generates a new secret on each
  start, invalidating existing login sessions.
- `http_server.admin_prefix`: Set the admin path, such as `/super_admin/`. It cannot be `/`.

Start the services and read the logs:

```bash
docker compose -f docker/docker-compose.yml up -d
docker compose -f docker/docker-compose.yml logs server
```

The server initializes the database automatically. On first start, the `admin user created` log
entry contains the administrator username and password. With the admin path above, sign in at
`http://<host>:8000/super_admin/`. Database files and uploaded files are stored in `docker/db_data/`
and `docker/app_data/`, respectively.

### Public addresses and DNS

Configure these settings as needed:

| Setting                    | Purpose                                                                  |
| -------------------------- | ------------------------------------------------------------------------ |
| `http_server.public_url`   | Public address for HTTP webhooks, such as `https://receiver.example.com` |
| `dns_server.listen`        | DNS listen address, such as `0.0.0.0:53`; leave empty to disable DNS     |
| `dns_server.public_domain` | Domain suffix for DNS webhooks, such as `dns.example.com`                |

Webhooks require both a listener and a public address for their protocol. Leaving a public address
empty still allows regular routes on an enabled listener. To use DNS, also publish `53/udp` in the
Compose configuration and delegate DNS queries for your domain to this server.

If `public_url` includes a path prefix, such as `https://example.com/receiver`, configure the reverse
proxy to strip `/receiver` before forwarding requests. The admin panel is then available at
`https://example.com/receiver/super_admin/`.

See [config_example.toml](./config_example.toml) for other settings. Restart the server after editing
its configuration:

```bash
docker compose -f docker/docker-compose.yml restart server
```

### Build the image from source

Complete the deployment configuration above, then download the IP geolocation databases and build:

```bash
sh docker/download_ip2region.sh
docker compose -f docker/docker-compose.yml up -d --build
```

The download script requires `curl` and must run from the repository root.

## Development

### Prerequisites

- Rust nightly and Cargo.
- Node.js (`^20.19.0 || >=22.12.0`) and pnpm.
- PostgreSQL with a development database created.
- A C compiler toolchain, `pkg-config`, and `curl`.

Run all commands below from the repository root. Install the frontend dependencies and build the
pages before compiling the backend:

```bash
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build
sh docker/download_ip2region.sh
cp config_example.toml config.toml
```

Edit `config.toml` to point `system.db_url` at your development database, set `system.storage_path`
to a writable data directory, and set `http_server.jwt_secret`. Keep
`http_server.admin_prefix = "/super_admin/"` and HTTP port `8000` for local development.

### Start the development servers

Start the backend:

```bash
cargo +nightly run --locked -- config.toml
```

On first start, find the administrator credentials in the terminal logs. The built admin panel is
available at `http://localhost:8000/super_admin/`.

For frontend development, keep the backend running and start Vite in another terminal:

```bash
pnpm --dir frontend dev
```

Open the address printed by Vite. The development proxy forwards requests under `/super_admin` to
`http://127.0.0.1:8000`. If you change the admin path or port, update the
[Vite configuration](./frontend/vite.config.ts) and
[development environment variables](./frontend/.env.development) accordingly.

### Common commands

| Task                  | Command                          |
| --------------------- | -------------------------------- |
| Check Rust formatting | `cargo +nightly fmt --check`     |
| Run backend tests     | `cargo +nightly test --locked`   |
| Check frontend types  | `pnpm --dir frontend type-check` |
| Format frontend code  | `pnpm --dir frontend format`     |

Database integration tests are skipped by default. Run them with a separate, empty PostgreSQL test
database:

```bash
TEST_DATABASE_URL='postgres://user:password@localhost/xss_receiver_test' \
  cargo +nightly test --locked -- --ignored
```

Frontend browser tests require a one-time installation of the Chromium headless shell:

```bash
pnpm --dir frontend exec playwright-core install chromium --only-shell
pnpm --dir frontend test
```

Build a release:

```bash
pnpm --dir frontend build
cargo +nightly build --locked --release
./target/release/xss-receiver-rs config.toml
```

For API and scripting usage, see the [admin API](./skills/xss-receiver/admin-api.md) and
[script engine documentation](./skills/xss-receiver/script-engine.md).
This project is licensed under [AGPL-3.0-only](./LICENSE).
