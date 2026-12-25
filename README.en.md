# xss-receiver-rs

[简体中文](./README.md) | English

A high-performance XSS / data receiver platform written in Rust. It ships with two programmable
servers (HTTP and DNS) that let you flexibly capture, log, and craft custom responses to incoming
requests. It is well suited for XSS data collection, SSRF / OOB probing, DNS Log, and other
penetration-testing and security-research scenarios.

## Features

- **Programmable HTTP server**: route rules (exact or regex matching) map requests to different
  handlers:
  - `STATIC`: serve a static file from storage directly.
  - `SCRIPT`: build the response dynamically with the embedded JavaScript engine
    ([QuickJS-NG](https://github.com/quickjs-ng/quickjs)).
  - `NONE`: only log the request and return a default response.
- **Programmable DNS server**: rule-based routing as well, returning static answers or dynamically
  constructing `A` / `AAAA` / `CNAME` / `TXT` records via scripts. Great as a DNS Log.
- **Full request logging**: records the source, headers, query, body, uploaded files, etc. of HTTP /
  DNS requests, with IP geolocation powered by
  [ip2region](https://github.com/lionsoul2014/ip2region).
- **Built-in script engine**: scripts run as ES modules with top-level `await`, can import other
  modules from storage, make outbound HTTP requests through `http`, and access `request`,
  `response`, `storage`, and `cache`.
- **File storage management**: browse directories, upload (including chunked upload and merge),
  download, rename, and delete files, usable directly by static routes and scripts.
- **Modern web admin panel**: built with Vue 3 + Vuetify, providing management for HTTP / DNS routes
  and logs, files, users, and system logs.
- **Security & ops friendly**: JWT authentication, customizable admin prefix (`admin_prefix`), real
  client IP resolution behind reverse proxies, and optional OpenAPI / Swagger docs.

## Tech Stack

- Backend: Rust 2024 edition, [axum](https://github.com/tokio-rs/axum), [tokio](https://tokio.rs/),
  [diesel](https://diesel.rs/) + [diesel-async](https://github.com/weiznich/diesel_async)
  (PostgreSQL).
- Script engine: [rquickjs](https://github.com/DelSkayn/rquickjs) +
  [QuickJS-NG](https://github.com/quickjs-ng/quickjs).
- Frontend: Vue 3, Vuetify, Vite, Monaco Editor (embedded into the binary via `rust-embed`).
- Database: PostgreSQL.

## Quick Start (Docker Compose)

Deploying with Docker Compose is recommended. The related files live in the `docker/` directory.
Images are automatically built by GitHub Actions and pushed to the GitHub Container Registry (GHCR).
`docker-compose.yml` already uses the prebuilt image `ghcr.io/rmb122/xss-receiver-rs:latest` by
default, so **there is no need to build from source locally**.

1. Get the deployment files: clone the repository, or download just `docker-compose.yml` and
   `config.toml` from the `docker/` directory.

2. Prepare the config file `docker/config.toml` and replace the placeholders with real values:
   - `jwt_secret`: the JWT signing key. Leave empty to generate a random one on each start (which
     invalidates already-issued tokens).
   - `admin_prefix`: the access prefix for the admin panel. It **must not be the root path `/`**;
     pick something hard to guess, e.g. `/a_secret_admin_path/`.

3. Pull the image and start the services:

```bash
cd docker
docker compose up -d
```

4. Read the logs to get the initial admin credentials (created automatically on first start):

```bash
docker compose logs server | grep "admin user created"
```

5. Open `http://<your-host>:8000/<admin_prefix>/` to access the admin panel and log in.

> To enable the DNS server, set `dns_server.listen` (e.g. `0.0.0.0:53`) in `docker/config.toml` and
> expose the corresponding UDP port in `docker-compose.yml`.

> If you prefer to build the image from source instead of pulling, run `docker compose build` (or
> `docker compose up -d --build`); the build logic lives in `docker/Dockerfile`.

## Configuration

The config file is in TOML format; see `config_example.toml`. Key fields:

```toml
[system]
db_url = "postgres://postgres:postgres@database/postgres"  # PostgreSQL connection string
storage_path = "/tmp/"                                     # root directory for file storage

[http_server]
listen = "0.0.0.0:8000"   # HTTP listen address; empty disables the HTTP server
public_url = ""           # public base URL, e.g. https://example.com/abc
openapi = true            # enable OpenAPI / Swagger docs
jwt_secret = "TEST_VALUE" # JWT key; empty means random
jwt_expire_time = 259200  # JWT lifetime in seconds, default 3 days
# header carrying the real client address behind a proxy; value must be addr:port
# (e.g. set X-Real-Addr in nginx via proxy_set_header X-Real-Addr "$remote_addr:$remote_port";
# then use X-Real-Addr)
real_addr_header = ""
admin_prefix = "/super_admin/"  # admin panel prefix, must not be /
max_body_size = 3145728   # max request body size in bytes, default 3MB

[dns_server]
listen = ""               # DNS listen address; empty disables the DNS server
public_domain = ""        # delegated domain, e.g. dns.example.com

[webhook]
default_ttl = 86400       # seconds
max_ttl = 259200          # seconds

[script]
default_timeout = 8000    # default script timeout in milliseconds
max_timeout = 30000       # maximum script timeout in milliseconds

[script.cache]
max_entries = 1024        # max number of cache entries
max_entry_size = 65535    # max bytes per entry
max_ttl = 3600            # max cache TTL in seconds

[script.http]
allow_private_network = false # whether scripts may access private/loopback/link-local destinations
timeout = 16000               # maximum time per outbound request in milliseconds
max_response_size = 8388608   # maximum outbound response body size in bytes
max_redirects = 8             # maximum redirects to follow; 0 disables redirects

[ip2region]
ipv4_db = "docker/ip2region_v4.xdb"  # path to the IPv4 geolocation database
ipv6_db = "docker/ip2region_v6.xdb"  # path to the IPv6 geolocation database
```

Run with:

```bash
xss-receiver-rs <config_file>
```

You can omit `http_server.public_url` and `dns_server.public_domain` or leave them empty.
The authenticated endpoint `GET /system/meta` returns `null` for each unset address.
This disables webhooks for that protocol. Regular routes still work if the listener is enabled.
When `dns_enabled` is `false`, the server does not receive DNS queries and `public_domain` is
`null` even if a domain is configured.

If `public_url` is `https://example.com/abc`, configure the reverse proxy to strip `/abc` before
forwarding requests. For example, `https://example.com/abc/status` matches the HTTP route `/status`.
Webhook URLs also include `/abc`. With the admin prefix above, the admin panel is available at
`https://example.com/abc/super_admin/`. Use full names such as `status.dns.example.com` for DNS routes.

The admin login cookie uses `Path=/`. HTTP logs and route scripts exclude the `authorization` cookie.

## Temporary webhooks and files

Each webhook protocol needs a public address and an active listener. Set the default and maximum
lifetimes in `[webhook]`.

On the Webhook page, select a protocol and copy the allocated address. Leave the lifetime blank
to omit `ttl` and use `default_ttl`. The server rejects zero and negative values. HTTP
defaults to an empty 200 response and DNS to an empty NOERROR answer. A live webhook also matches
child paths or subdomains and takes precedence over all regular routes. `priority` applies only
among regular routes. Regular routing resumes after expiry or release. The log shortcut filters by
`webhook_id`. The same filter, e.g. `webhook_id = 123`, works after expiry.

When using the API, use the returned `address` for callbacks and keep the `id` for editing,
releasing, and querying the webhook's logs.

Webhook handlers contain inline text. HTTP STATIC accepts an optional `content_type` and defaults to
`text/plain; charset=utf-8`. DNS STATIC uses .djson text. SCRIPT runs inline JavaScript. Relative
imports from the entry module resolve from the user storage root. Set `timeout` in milliseconds on
`PATCH /webhook/{id}` to customize the script timeout without changing the webhook's expiry.

Upload temporary binary files with `POST /file/part` and `POST /file/merge/temp`. HTTP scripts can
stream them with `response.sendTempFile(id)`. Files and webhooks expire independently. Both accept
`ttl` in seconds, defaulting to `default_ttl`, with `0 < ttl <= max_ttl`. Reads, edits and restarts
do not extend deadlines. At startup and once a minute the server removes expired webhooks, expired
temporary files and unmerged chunks older than `default_ttl`. User files and historical logs remain
available. See the [admin API](skills/xss-receiver/admin-api.md#webhooks).

## Log Filtering

HTTP and DNS log pages support expression filters. Click Filter to show the input with syntax
highlighting and contextual suggestions for fields, operators, and values. Press Ctrl+Space to
trigger suggestions, Enter or Tab to accept a completion, and Esc to dismiss suggestions. With
suggestions closed, press Enter or Apply to submit; Clear restores all logs. The question mark
button on the right of the input opens syntax and field help. Pagination and refresh use the applied
filter. Invalid input preserves the last valid results and reports the error position.

```text
client_ip = "192.0.2.1" && create_time < "2026-09-19 12:00:00"
method = "POST" && contains(path, "/api")
contains(path, '\u4e2d\u6587')
contains(raw_body, "asd") && method = "POST"
query_type = "A" && !contains(query_name, "example.com")
error_log != null
```

| Logs      | Filterable fields                                                                      |
| --------- | -------------------------------------------------------------------------------------- |
| Both      | `id`, `client_ip`, `client_port`, `location`, `create_time`, `error_log`, `webhook_id` |
| HTTP only | `method`, `path`, `raw_query`, `raw_body`, `parsed_body_type`                          |
| DNS only  | `query_name`, `query_type`, `query_class`                                              |

- Integers and timestamps support `=`, `!=`, `<`, `<=`, `>`, `>=`. Strings use single or double
  quotes with JSON escapes (such as `\n` and `\uXXXX`) and `\'`. For example, `'\u4e2d\u6587'` is
  equivalent to `"中文"`. Strings support case-sensitive `=`, `!=`, and `contains(field, "text")`.
  `contains` searches for a literal substring; `%` and `_` are ordinary characters.
- Combine conditions using `&&`, `||`, `!`, and parentheses. Logical precedence is `!`, then `&&`,
  then `||`. Filters allow at most 256 conditions and logical operators, with at most 64 levels of
  parentheses and negation.
- `parsed_body_type` supports only `=` and `!=` with `"NONE"`, `"FAILED"`, `"FORM"`, or `"JSON"`.
- `raw_body` supports `=`, `!=`, and `contains`. Query strings are decoded using the escape rules
  above and encoded as UTF-8 bytes to match the stored raw request body. `raw_body = "asd"` compares
  the entire body, `contains(raw_body, "asd")` searches for a byte substring, and
  `contains(raw_body, "\u0000")` searches for a NUL byte. `%` and `_` are ordinary bytes. The body
  does not need to be valid UTF-8; filtering does not decode it according to Content-Type or parse
  its contents.
- `webhook_id != null` selects webhook logs and `webhook_id = null` selects regular route logs.
- `error_log = null` matches logs without an error; `error_log != null` matches logs with an error.
  Other text comparisons and their negations do not match null values.
- Times accept RFC3339, `YYYY-MM-DD`, or `YYYY-MM-DD HH:mm:ss`. `T` may replace the space, and
  fractional seconds are allowed. Dates mean midnight; equality matches that instant, not the entire
  day. Times without an offset use the browser's local timezone. Ambiguous or nonexistent local
  times during daylight saving changes require an explicit offset, e.g.
  `"2026-11-01T01:30:00-07:00"`.
- Pagination and totals reflect the filtered results. Only the fields above are supported.
  Header filtering and nested Body, Query, or extra_info lookups are unsupported.

Both log listing APIs accept `filter` and `timezone`. Use an IANA timezone name when any time in the
filter lacks an explicit offset. See the
[admin API reference](skills/xss-receiver/admin-api.md#log-endpoints) for request and error
conventions.

```bash
curl -s -G -b cookies.txt "$BASE/http_log" \
  --data-urlencode 'filter=client_ip = "192.0.2.1" && create_time < "2026-09-19 12:00:00"' \
  --data-urlencode 'timezone=Asia/Shanghai' \
  --data-urlencode 'page=1' --data-urlencode 'page_size=20'
```

## File Format Conventions

A route's handler points to a file in storage. The platform defines a set of extensions for
different purposes, and the admin panel editor uses them to provide syntax highlighting, type hints,
and schema validation:

| Extension | Purpose                                           | Editor support                                                                 |
| --------- | ------------------------------------------------- | ------------------------------------------------------------------------------ |
| `.hjs`    | HTTP `SCRIPT` handler or HTTP-specific ESM module | JS highlighting + HTTP script-engine type hints (`request` / `response`, etc.) |
| `.djs`    | DNS `SCRIPT` handler or DNS-specific ESM module   | JS highlighting + DNS script-engine type hints (`request` / `response`)        |
| `.djson`  | static answer for a DNS `STATIC` handler (JSON)   | JSON highlighting + DNS answer schema validation                               |

A `.djson` static answer file has the following structure:

```json
{
  "rcode": "NOERROR",
  "ttl": 60,
  "answers": [{ "type": "A", "value": "1.2.3.4", "ttl": 60 }]
}
```

- `rcode`: `NOERROR` / `NXDOMAIN` / `SERVFAIL` / `REFUSED` / `FORMERR` / `NOTIMP`, default
  `NOERROR`.
- `ttl`: default 60.
- `answers[].type`: `A` / `AAAA` / `CNAME` / `TXT`.

> These extensions are editing conventions. The entry route, not an imported file's extension,
> determines which HTTP / DNS globals a module receives. The admin editor provides hints for the
> current file only and does not analyze exports across files. An HTTP `STATIC` handler can point to
> any file type and return it verbatim.

## Script Engine API

Inline webhook scripts and regular JavaScript handler files run as **ES modules** on each request.
HTTP and DNS scripts support top-level `await`, static `import`, and dynamic `import()`.
Use `export default value` in the entry module to write structured data to the request log's
`extra_info`; omitting it stores `null`.

Webhooks and regular HTTP/DNS routes share the `[script]` settings. The server requires
`0 < default_timeout <= max_timeout`. Leave the script timeout blank or clear it in the admin panel
to omit `timeout` and use the server default. Custom timeouts must be positive integers in
milliseconds within the configured limit. Responses use `0` to indicate the server default.
After a restart, handlers without a custom timeout use the new default. If a saved timeout exceeds
the new maximum, the runtime applies the new limit and the API continues to return the saved value.

The script timeout covers synchronous JavaScript execution and asynchronous waits. The separate
`script.http.timeout` limits each outbound HTTP request and cannot extend the script deadline.

A timeout interrupts script execution or asynchronous waits, including infinite loops before or
after `await`. File operations and script parsing may cause the elapsed time to exceed the configured
limit. Timeout errors are recorded when route logging is enabled.

Default exports follow `JSON.stringify` rules, including when `request.headers` is exported directly
or nested in objects and arrays. Top-level values such as `undefined` that produce no JSON store
`null`; cycles and `BigInt` cause serialization errors.

The `request`, `response`, `storage`, `cache`, `http`, and global helper functions are available to
scripts; `request` / `response` differ in shape per scenario.

### Module loading

Scripts can import other ESM files from user storage:

```js
import { normalize } from './lib/normalize.hjs'
const shared = await import('shared/utils.js')
```

- `./` and `../` resolve relative to the importing module. Specifiers without either prefix resolve
  from the user-storage root. Normalized paths may not escape that root.
- Specifiers must contain the exact filename; the loader does not append `.js` or resolve `index.js`
  automatically.
- Extensions are unrestricted and every dependency is parsed as UTF-8 ESM JavaScript. CommonJS
  `require`, JSON modules, npm / Node modules, and URL imports are unsupported.
- An HTTP entry gives imported modules HTTP `request` / `response` globals, while a DNS entry
  gives them the DNS versions, regardless of
  file extension.
- Each module runs once per request. Changes to stored scripts take effect on the next request.
  Only the entry module's `export default` is written to the request log.

### `request` (HTTP)

| Property / Method    | Description                                                                  |
| -------------------- | ---------------------------------------------------------------------------- |
| `request.method`     | request method                                                               |
| `request.path`       | request path                                                                 |
| `request.clientAddr` | client address                                                               |
| `request.body`       | raw request body (`Uint8Array`)                                              |
| `request.headers`    | request headers; `get(key)`, bracket, and dot access ignore header-name case |
| `request.query`      | query parameters, supports `query.get(key)`                                  |
| `request.json`       | parsed JSON body                                                             |
| `request.forms`      | form fields, supports `forms.get(key)`                                       |
| `request.files`      | uploaded files; `files.get(name)` returns `{ filename, content }`            |

`request.headers.get('HOST')` and `request.headers.get('host')` return the same first value;
`request.headers.Host`, `request.headers['HOST']`, and `request.headers.host` return the same array
of values. Header-name lookup ignores ASCII case. Enumeration keeps normalized names such as `Host`
and `User-Agent`, and missing headers return `undefined`. The exact property `.get` is always
reserved for the method on headers, query, forms, and files; use `.get('get')` to read the first
value of a field named `get`. Other properties still expose value arrays. Query, form, and file
field names remain case-sensitive.

The `request` object, headers/query/forms/files maps and their value arrays, nested JSON, and
uploaded file descriptors are read-only. Adding, replacing, or deleting properties and modifying
array elements throws `TypeError` in ES modules. Copy data before editing it, for example
`const headers = { ...request.headers }` or `const values = [...request.headers.host]`. The
`request.body` and uploaded file `content` properties cannot be reassigned; their `Uint8Array` bytes
remain writable.

### `response` (HTTP)

| Method                            | Description                                                                            |
| --------------------------------- | -------------------------------------------------------------------------------------- |
| `response.send(data)`             | Append a string or Uint8Array to the response body                                     |
| `response.sendFile(path)`         | Stream a stored file once, exclusive with other body methods                           |
| `response.sendTempFile(id)`       | Stream a live temporary file once, exclusive with other body methods                   |
| `response.setStatus(code)`        | set the status code; returns `response`                                                |
| `response.setHeader(name, value)` | set a response header; `value` may be a string or array of strings; returns `response` |
| `response.removeHeader(name)`     | remove all values for a header; does nothing if it is absent                           |

Default CORS headers and `Cache-Control`, `Pragma`, and `Expires` are initialized from the request
before the script runs. Scripts can override or remove them; defaults are not reapplied after a
successful script response. `setStatus` accepts an integer from 100 to 999 and returns `response`
for chaining. Non-number arguments throw `TypeError`; non-finite, fractional, or out-of-range
numbers throw `RangeError` without changing the current status code. `setHeader` and `removeHeader`
ignore ASCII case in header names. `setHeader` replaces all values for the header and returns
`response` for chaining; invalid header names or values throw `TypeError` without partially
replacing the header. Use `removeHeader` to delete a header.

```js
response.removeHeader('Access-Control-Allow-Headers')
response.setHeader('Cache-Control', 'public, max-age=60')
```

### `request` (DNS)

| Property             | Description                    |
| -------------------- | ------------------------------ |
| `request.name`       | queried domain name            |
| `request.type`       | query type (e.g. `A` / `AAAA`) |
| `request.class`      | query class (e.g. `IN`)        |
| `request.clientAddr` | client address                 |

### `response` (DNS)

| Method                               | Description                                                                 |
| ------------------------------------ | --------------------------------------------------------------------------- |
| `response.answer(type, value, ttl?)` | append an answer record; `type` supports `A` / `AAAA` / `CNAME` / `TXT`     |
| `response.rcode(code)`               | set the response code, e.g. `NOERROR` / `NXDOMAIN` / `SERVFAIL` / `REFUSED` |

The `ttl` argument of `response.answer` is an integer from 0 to 4294967295 seconds. Omitted or
`undefined` uses the default TTL. Non-number arguments throw `TypeError`; non-finite, fractional, or
out-of-range numbers throw `RangeError` without adding a record.

### `storage` (shared)

`list(path)`, `listAll()`, `mkdir(path)`, `read(path)`, `write(path, content)`,
`append(path, content)`, `remove(path)`, `rename(src, dst)`, `exists(path)`.

### `cache` (shared)

`cache.set(key, value, ttl?)`, `cache.get(key)`, `cache.delete(key)`, `cache.incr(key, delta?)`.

### `http` (shared)

`http` is the server-side outbound HTTP client. It provides `request`, `get`, `post`, `put`,
`patch`, `delete`, and `head`, all returning a Promise:

```js
const upstream = await http.post('https://example.com/api', {
  headers: { 'content-type': 'application/json' },
  body: JSON.stringify({ source: request.clientAddr }),
  timeout: 8000,
})

const data = upstream.json()
export default { status: upstream.statusCode, data }
```

Request options are `method`, `headers`, `body` (a string or `Uint8Array`), `timeout`,
`maxResponseSize`, `maxRedirects`, and `tlsVerify`. Responses expose `statusCode`, final `url`,
multi-value `headers`, `body`, and repeatable `text()` / `json()` methods. HTTP 4xx/5xx responses
resolve normally; network errors, timeouts, invalid JSON, and oversized bodies throw. Per-request
limits may only tighten the server configuration. `tlsVerify` defaults to `true` and should only be
disabled when necessary.

Private, loopback, link-local, CGNAT, cloud-metadata, and other non-public destinations are blocked
by default, with DNS results and every redirect checked again. Set
`script.http.allow_private_network = true` explicitly to permit them. System proxies are not used.

### Global helper functions (shared)

`base64Encode`, `base64Decode`, `urlEncode`, `urlDecode`.

## AI Skill (skills)

`skills/xss-receiver/` provides an Agent Skill for AI coding assistants, so an AI can use this
platform's capabilities **even without access to this repository's source**:

- Write script-engine handlers and modules: `.hjs` (HTTP) / `.djs` (DNS) scripts, reusable ESM
  modules, and `.djson` static answers.
- Operate the platform via the admin HTTP API: upload scripts, create/manage routes, and fetch
  received request logs.

Open **System management > AI Skill** in the admin panel and click **Download Skill** to get
`xss-receiver-skill.zip`.
Upload the ZIP to Claude, or extract `xss-receiver/` into your assistant's skills directory for local
use.

Files:

- `SKILL.md`: entry point covering temporary webhooks, long-lived routes and log queries.
- `script-engine.md`: script-engine API (`request` / `response` / `storage` / `cache` / `http` and
  helpers) with examples.
- `admin-api.md`: admin API (auth / files / routes / logs) with an end-to-end curl example.

Open **System management > Token management** in the panel to issue a dedicated AI token.
Tokens default to no expiry, or you can specify an expiration time. You can also restrict a token to
one IPv4/IPv6 client address; leave the IP field empty for no restriction. The secret is shown only
once. Users manage their own tokens; the administrator can view and revoke all users' tokens. Tokens
follow their owner's permissions except that creating/deleting users, changing passwords, and
issuing new tokens require a password-login session. Tokens stop working on revocation or account
deletion. Restarts, JWT key changes, and password changes do not invalidate them.

Point your AI assistant at the skill directory's `SKILL.md` and provide configuration through:

```bash
export XSS_RECEIVER_CONFIG='{"api_base":"https://example.com/super_admin/api","token":"xrt_..."}'
```

`api_base` includes any proxy prefix, the admin path and `/api`. The skill uses temporary webhooks
by default and takes the callback address from the server. It uses persistent routes only when the
user explicitly requests persistence.

## Local Development

### Prerequisites

- Rust (nightly, 2024 edition)
- Node.js + [pnpm](https://pnpm.io/)
- PostgreSQL
- `libpq` development library (for diesel)

### Build the frontend

```bash
cd frontend
pnpm install
pnpm build   # output goes to frontend/dist and is embedded via rust-embed
```

### Build and run the backend

```bash
cp config_example.toml config.toml   # edit as needed
cargo run --release -- config.toml
```

### Verify log filtering

Run unit tests from the repository root. The database integration test is ignored by default and
requires a separate, empty PostgreSQL test database when explicitly enabled:

```bash
cargo test --locked db::log_filter
TEST_DATABASE_URL='postgres://user:password@localhost/log_filter_test' \
  cargo test --locked db::log_filter -- --include-ignored
```

## Project Structure

```
.
├── src/                # Rust backend source
│   ├── controllers/    # HTTP endpoints and request entry points
│   ├── dispatcher/     # HTTP / DNS routing and the script engine
│   ├── db/             # diesel models and queries
│   ├── storage/        # file storage
│   └── utils/          # DNS server, ip2region, JWT, and other helpers
├── frontend/           # Vue 3 + Vuetify admin panel
├── skills/             # Agent Skill for AI coding assistants
├── docker/             # Docker / Compose deployment files
├── migrations/         # database migrations
└── thirdparty/         # customized third-party deps (http / httparse)
```

## Disclaimer

This project is intended only for authorized security testing, research, and learning. Do not use it
for any illegal purpose. Users are solely responsible for any consequences arising from improper
use.
