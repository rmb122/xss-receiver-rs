# Admin API reference

All management features are exposed over the admin HTTP API (the web admin UI calls the same
endpoints). This document is self-contained; you do not need access to the platform source to use
it.

## Connection configuration

Read `XSS_RECEIVER_CONFIG` from the environment without printing it or the token.

```json
{ "api_base": "https://example.com/super_admin/api", "token": "xrt_..." }
```

The examples use `$BASE` for `api_base` without the trailing slash and `$TOKEN` for the supplied
token. Include any proxy prefix, the admin path and `/api` in the base. Send authorization only to
that management API. Use the server-provided public addresses for callbacks.

## Conventions

- **Response envelope**: JSON management responses use HTTP 200 with body
  `{ "code": number, "msg": string|null, "payload": any }`.
  - Success: `code == 200`, data in `payload`.
  - Failure: `code == 500` (business error, reason in `msg`) or `code == 400` (auth failure).
  - **Decide success by `code`, not by the HTTP status.**
- **Pagination**: log list endpoints take `?page=&page_size=` (page starts at 1; page_size 1-500,
  default 20) and return `{ data, total, page, page_size }`.

## Authentication

With a configured token, send `Authorization: Bearer $TOKEN` directly. No login or password is
needed. A bare token is also accepted. The Authorization header takes precedence over the
`authorization` cookie, even if the header contains an invalid token.

```bash
curl -s -H "Authorization: Bearer $TOKEN" "$BASE/system/user/current"
```

Alternatively, when the human supplies username/password credentials:

1. `POST $BASE/system/user/login` with body `{"username":"...","password":"..."}`.
2. On success, the server sets the `authorization` cookie with `Path=/` and `HttpOnly`.
3. Send that cookie or use its JWT value as `$TOKEN` in the examples below.

```bash
# Optional password login: save and reuse the cookie.
curl -s -c cookies.txt -X POST "$BASE/system/user/login" \
  -H 'Content-Type: application/json' \
  -d '{"username":"admin","password":"<password>"}'
curl -s -b cookies.txt "$BASE/system/user/current"
```

## Webhooks

Use a webhook for every HTTP or DNS callback unless the user explicitly requests a persistent route.
All management paths below are relative to `api_base` and require authentication.

| Method | Path            | Request and result                                                    |
| ------ | --------------- | --------------------------------------------------------------------- |
| POST   | `/webhook`      | `{ protocol, ttl? }`. `protocol`: `HTTP` or `DNS`. Returns a summary. |
| GET    | `/webhook`      | Lists unexpired summaries newest first.                               |
| GET    | `/webhook/{id}` | Returns a summary with inline `handler` text.                         |
| PATCH  | `/webhook/{id}` | Replaces the handler, returning the updated summary.                  |
| DELETE | `/webhook/{id}` | Releases the address. Returns `true`. Logs remain available.          |

`ttl` is optional for both protocols and sets the webhook lifetime in seconds. Omit it to use
`webhook.default_ttl` (86400 seconds / 24 hours by default, configurable by the server).
For a one-hour lifetime, send `{"protocol":"HTTP","ttl":3600}` or
`{"protocol":"DNS","ttl":3600}`. A custom `ttl` must be an integer from 1 through
`webhook.max_ttl`; zero and negative values are rejected. Use the returned `expires_at` for the
actual deadline. Reads do not extend lifetimes.

Example response to a successful HTTP allocation:

```json
{
  "code": 200,
  "msg": null,
  "payload": {
    "id": 123,
    "protocol": "HTTP",
    "address": "https://example.com/abc/a8f3c91e2b6047d5",
    "handler_kind": "STATIC",
    "timeout": 0,
    "content_type": "text/plain; charset=utf-8",
    "create_time": "2026-12-22T11:00:00Z",
    "expires_at": "2026-12-22T12:00:00Z"
  }
}
```

Use the returned `id` for GET, PATCH, and DELETE requests and for `webhook_id` log filters.

If a protocol is disabled after allocation, its unexpired entries keep their IDs and return
`address: null`. Their logs and release action remain available.

Use the returned `address` directly. An HTTP base of `https://example.com/abc` includes the `/abc`
prefix in every allocated URL. HTTP also accepts child paths and DNS accepts subdomains of the
allocated name. A live webhook takes precedence over every regular route, regardless of `priority`.
Ordinary routing resumes after release or expiry. The default HTTP response is empty with
status 200. DNS returns NOERROR with no answers. All matching requests are logged with `webhook_id`.

PATCH accepts `handler_kind` (`STATIC` or `SCRIPT`) and a `handler` string. HTTP STATIC takes
literal UTF-8 text and optional `content_type` (default `text/plain; charset=utf-8`). DNS STATIC
takes a serialized DNS response object. SCRIPT takes inline JavaScript. The address and expiration
stay fixed across handler updates.

```json
{ "handler_kind": "STATIC", "handler": "{\"ok\":true}", "content_type": "application/json" }
```

This `PATCH /webhook/{id}` body gives an HTTP script 2 seconds per execution.

```json
{ "handler_kind": "SCRIPT", "handler": "response.send('ok')", "timeout": 2000 }
```

Webhooks and persistent routes accept an optional integer `timeout` in milliseconds, from 1 through
`script.max_timeout`. Omit it to use `script.default_timeout`. Responses use `0` to indicate the
default. Sending that value back in a request is invalid. Include a custom timeout on every
replacement to keep it. Lowering the limit also caps execution of previously saved scripts.

## File endpoints (`/file`)

| Method | Path               | body / params             | Notes                                                            |
| ------ | ------------------ | ------------------------- | ---------------------------------------------------------------- |
| POST   | `/file/upload`     | multipart: `path`, `file` | Upload/write a file (add a script)                               |
| POST   | `/file/list`       | `{ path }`                | List a directory -> `{ entries }`                                |
| POST   | `/file/list_all`   | `{}`                      | Recursively list files -> `{ files }`                            |
| GET    | `/file/stat`       | `?path=`                  | Single entry info                                                |
| POST   | `/file/mkdir`      | `{ path }`                | Create directory                                                 |
| POST   | `/file/remove`     | `{ path }`                | Delete                                                           |
| POST   | `/file/rename`     | `{ src, dst }`            | Rename / move                                                    |
| GET    | `/file/download`   | `?path=`                  | Download a file                                                  |
| POST   | `/file/part`       | multipart: `file`         | Chunked upload -> `{ chunk_id }`                                 |
| POST   | `/file/merge`      | `{ chunk_ids, path }`     | Merge chunks into a file                                         |
| POST   | `/file/merge/temp` | `{ chunk_ids, ttl? }`     | Merge into a temporary file, returning `{ file_id, expires_at }` |

Temporary files use the same optional `ttl`, default, and limits as webhooks. Use the returned
`expires_at` for the file's deadline; reading it does not extend its lifetime.

Pass chunk IDs in upload order, including a single ID for a small file. A successful merge consumes
the chunks. Unmerged chunks are cleaned up after `default_ttl`. Temporary files are separate from
user storage. Use the returned `file_id` with `response.sendTempFile(id)` in an HTTP script. Webhook
deletion does not delete the file.

```bash
# For an explicitly requested persistent route, create the handler directory first.
curl -s -H "Authorization: Bearer $TOKEN" -X POST "$BASE/file/mkdir" \
  -H 'Content-Type: application/json' -d '{"path":"hooks"}'

# Upload a .hjs script to storage path hooks/collect.hjs
curl -s -H "Authorization: Bearer $TOKEN" -X POST "$BASE/file/upload" \
  -F "path=hooks/collect.hjs" \
  -F "file=@collect.hjs"
```

## Public addresses

For persistent routes, send an authenticated `GET /system/meta`. An example response `payload` is
shown below.

```json
{
  "public_url": "https://example.com/abc",
  "dns_enabled": true,
  "public_domain": "dns.example.com"
}
```

When `dns_enabled` is false, the server cannot receive DNS queries and `public_domain` is `null`
even if a domain is configured. Stop before creating a DNS route. When `dns_enabled` is true and
`public_domain` is `null`, a user-supplied domain can still be used for a persistent route.
A `null` public address disables webhooks for that protocol.

- For `https://example.com/abc/status`, set the HTTP `PLAIN` pattern to `/status`. The proxy removes
  `/abc` before forwarding requests. Keep `/abc` when sharing the public URL.
- For `status.dns.example.com`, set the DNS `PLAIN` pattern to `status.dns.example.com`. The server
  matches the full name and does not append a suffix.

## Persistent HTTP routes (`/http_route`)

| Method | Path          | body                           | Notes  |
| ------ | ------------- | ------------------------------ | ------ |
| GET    | `/http_route` | -                              | List   |
| POST   | `/http_route` | route object (below)           | Create |
| PATCH  | `/http_route` | route object + `http_route_id` | Update |
| DELETE | `/http_route` | `{ http_route_id }`            | Delete |

Create/update body fields:

```jsonc
{
  "pattern_kind": "PLAIN", // PLAIN (exact) | REGEX (regular expression)
  "pattern": "/5cb4842a7587", // PLAIN = exact full path match; REGEX = a regex
  "priority": 0, // compared only among matching persistent routes
  "timeout": 1000, // positive milliseconds, omit for the server default
  "catalog": "default", // grouping label in the admin UI (any string)
  "handler_kind": "SCRIPT", // STATIC | SCRIPT | NONE
  "handler": "hooks/collect.hjs", // file path in storage (relative to root; no traversal)
  "write_log": true, // whether to log matching requests
  "comment": "collect xss",
}
```

- Create/update **install the route set immediately**. Upload the handler file first; script source
  is loaded when the route handles a request.
- **For a static file, set `handler_kind` to `STATIC`** and point `handler` at the file; it is
  returned as-is (any file type). Only use `SCRIPT` when the response is built dynamically.
- **Delete/update use the field `http_route_id`** (different from DNS routes).

```bash
RECEIVER_PATH="/$(python3 -c 'import secrets; print(secrets.token_hex(6))')"
curl -s -H "Authorization: Bearer $TOKEN" -X POST "$BASE/http_route" \
  -H 'Content-Type: application/json' --data-binary @- <<JSON
  {
    "pattern_kind":"PLAIN","pattern":"$RECEIVER_PATH","priority":0,"timeout":1000,
    "catalog":"default","handler_kind":"SCRIPT","handler":"hooks/collect.hjs",
    "write_log":true,"comment":"collect xss"
  }
JSON
```

## Persistent DNS routes (`/dns_route`)

| Method | Path         | body                      | Notes  |
| ------ | ------------ | ------------------------- | ------ |
| GET    | `/dns_route` | -                         | List   |
| POST   | `/dns_route` | route object              | Create |
| PATCH  | `/dns_route` | route object + `route_id` | Update |
| DELETE | `/dns_route` | `{ route_id }`            | Delete |

- Create/update body fields are the same as HTTP routes (`pattern_kind` / `pattern` / `priority` /
  `timeout` / `catalog` / `handler_kind` / `handler` / `write_log` / `comment`).
- Match the full domain in lowercase without a trailing `.`. For internationalized domains, use
  Unicode in patterns. `handler` points to a `.djs` file (SCRIPT) or a `.djson` file (STATIC).
- **Delete/update use the field `route_id`** (note: HTTP routes use `http_route_id` — easy to mix
  up).

## Log endpoints

| Method | Path                                           | Notes                                    |
| ------ | ---------------------------------------------- | ---------------------------------------- |
| GET    | `/http_log?page=&page_size=&filter=&timezone=` | Filtered HTTP request logs, newest first |
| GET    | `/http_log/{id}/raw_body`                      | Raw request body of one log (binary)     |
| GET    | `/dns_log?page=&page_size=&filter=&timezone=`  | Filtered DNS query logs, newest first    |
| GET    | `/system/logs?page=&page_size=`                | System logs (logins, etc.)               |

Main HTTP log fields: `id`, `client_ip`, `client_port`, `location`, `method`, `path`, `raw_query`,
`parsed_query`, `header`, `parsed_body_type`, `parsed_body`, `file`, `extra_info`, `error_log`,
`webhook_id`, `create_time`.

- `extra_info`: the script module's `export default` value (JSON), or `null` when omitted.
- `error_log`: the script error message (null if none).

```bash
# Fetch the latest 20 HTTP requests (newest first)
curl -s -H "Authorization: Bearer $TOKEN" "$BASE/http_log?page=1&page_size=20"
```

### Filter expressions

`filter` is optional; omitted or whitespace-only filters match all logs. `total` counts all matching
rows, and `data` contains the requested page in descending ID order. `page` defaults to 1 and
`page_size` to 20 (maximum 500).

| Logs      | Filterable fields                                                                      |
| --------- | -------------------------------------------------------------------------------------- |
| Both      | `id`, `client_ip`, `client_port`, `location`, `create_time`, `error_log`, `webhook_id` |
| HTTP only | `method`, `path`, `raw_query`, `raw_body`, `parsed_body_type`                          |
| DNS only  | `query_name`, `query_type`, `query_class`                                              |

- `id`, `webhook_id`, and `client_port` take 32-bit integers, without quotes. Integers and timestamps
  support `=`, `!=`, `<`, `<=`, `>`, `>=`.
- Text fields take single- or double-quoted strings and support case-sensitive `=`, `!=`, and
  `contains(field, "text")`. Strings support JSON escapes (including `\uXXXX`) and `\'`; for
  example, `'\u4e2d\u6587'` is equivalent to `"中文"`. The substring is literal, including `%`, `_`,
  and escaped backslashes.
- `parsed_body_type` supports only `=` and `!=` with `"NONE"`, `"FAILED"`, `"FORM"`, or `"JSON"`.
- `raw_body` supports `=`, `!=`, and `contains` with single- or double-quoted strings. Filters compare
  UTF-8 bytes: equality compares the entire body, and `contains` searches for a literal byte substring.
  For example, `raw_body = "asd"`,
  `raw_body != ""`, or `contains(raw_body, "\u0000")`. Invalid UTF-8 bytes in the body are allowed;
  the body is not decoded or parsed. Query encoding does not depend on Content-Type. Ordinary text
  fields reject NUL characters.
- Use the integer filter `webhook_id = 123` for a single webhook, `webhook_id != null` for all
  webhooks or `webhook_id = null` for regular routes. Do not quote the numeric ID.
- `error_log = null` and `error_log != null` check for absent/present errors. Other text
  comparisons, including their negations, do not match null values.
- Combine conditions with `&&`, `||`, `!`, and parentheses. Logical precedence is `!`, then `&&`,
  then `||`.
- `create_time` accepts RFC3339, `YYYY-MM-DD`, or `YYYY-MM-DD HH:mm:ss`. `T` can replace the space
  and fractional seconds are accepted. Dates mean midnight, not a whole-day range.
- Pass `timezone` as an IANA name, e.g. `Asia/Shanghai`, whenever a timestamp has no explicit
  offset. The UI sends the browser's timezone. Explicit timestamp offsets take precedence; ambiguous
  or nonexistent local times require an explicit offset.
- Unknown fields, unsupported operations, invalid types/times, and malformed expressions return the
  existing error envelope: HTTP 200 with `code: 500`, a descriptive `msg`, and `payload: null`.
  Filter errors include a 1-based character position. This is not an authentication error.
- Limits: 256 conditions and logical operators, and 64 levels of parentheses/negation. Header
  filtering and nested Body, Query, and extra_info lookups are unsupported.

Use `--data-urlencode` so quotes, `&&`, and timezone offsets are encoded correctly:

```bash
curl -s -G -H "Authorization: Bearer $TOKEN" "$BASE/http_log" \
  --data-urlencode 'filter=client_ip = "192.0.2.1" && create_time < "2026-09-19 12:00:00"' \
  --data-urlencode 'timezone=Asia/Shanghai' \
  --data-urlencode 'page=1' --data-urlencode 'page_size=20'

curl -s -G -H "Authorization: Bearer $TOKEN" "$BASE/dns_log" \
  --data-urlencode 'filter=query_type = "A" && !contains(query_name, "example.com")'

curl -s -G -H "Authorization: Bearer $TOKEN" "$BASE/http_log" \
  --data-urlencode 'filter=contains(raw_body, "asd") && method = "POST"'
```

## End-to-end example with a temporary HTTP webhook

The following example allocates a short-lived webhook, checks its default response, reads only its
logs and releases it. Run it with a configured management API.

```bash
#!/usr/bin/env bash
set -euo pipefail

read_config() {
  python3 -c '
import json, os, sys
print(json.loads(os.environ["XSS_RECEIVER_CONFIG"])[sys.argv[1]])' "$1"
}
BASE="$(read_config api_base)"
BASE="${BASE%/}"
TOKEN="$(read_config token)"

admin_request() {
  curl -fsS -H "Authorization: Bearer $TOKEN" "$@" | python3 -c '
import json, sys
result = json.load(sys.stdin)
if result["code"] != 200:
    raise SystemExit(result.get("msg") or "API request failed")
print(json.dumps(result["payload"]))'
}

hook=$(admin_request "$BASE/webhook" -H 'Content-Type: application/json' \
  -d '{"protocol":"HTTP","ttl":600}')
id=$(python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])' <<<"$hook")
trap 'admin_request -X DELETE "$BASE/webhook/$id" >/dev/null' EXIT
address=$(python3 -c 'import json,sys; print(json.load(sys.stdin)["address"])' <<<"$hook")
curl -fsS "$address" >/dev/null
admin_request -G "$BASE/http_log" --data-urlencode "filter=webhook_id = $id"
```
