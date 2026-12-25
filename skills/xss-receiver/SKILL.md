---
name: xss-receiver
description: >-
  Operate the xss-receiver-rs platform, write HTTP/DNS handler scripts and use its admin HTTP API to
  manage temporary webhooks, files, routes and HTTP/DNS request logs. Useful for CTF and security
  testing (XSS data collection, SSRF/OOB probing, DNS Log, file hosting).
---

# xss-receiver

`xss-receiver-rs` is an XSS / information-receiver platform with programmable HTTP and DNS servers.
It captures, logs, and lets you customize responses to external requests (useful for XSS data
collection, SSRF/OOB probing, and DNS Log scenarios).

**Always use a webhook for HTTP and DNS callbacks unless the user explicitly requests a persistent
route.** This includes requests with no stated lifetime. If a webhook cannot meet the request (for
example, the protocol is disabled or the requested TTL exceeds `max_ttl`), explain the limitation.
Never fall back to a persistent route or upload a permanent handler file on your own.

## Platform capabilities

- Temporary HTTP and DNS webhooks have inline text handlers and expire automatically.
- Persistent HTTP routes match an exact path (`PLAIN`) or a regular expression (`REGEX`) and support
  three handler types.
  - `STATIC`: return a stored file as-is.
  - `SCRIPT`: run a stored JavaScript file to build the response dynamically.
  - `NONE`: only log the request, return a default response (404).
- Persistent DNS routes use the same matching rules and can answer statically or build `A` / `AAAA`
  / `CNAME` / `TXT` records from a script (good for DNS Log).
- Scripts can read and write stored files via the `storage` object.
- **Script cache**: a lightweight shared key/value cache (`cache`) usable from both HTTP and DNS
  scripts.
- **Outbound HTTP client**: both script types can use top-level `await` with the shared server-side
  `http` object.
- **Storage ESM imports**: handlers can use static `import` or dynamic `import()` to load reusable
  JavaScript modules from storage.
- **Full request logging**: source address, headers, query, body, uploaded files, plus IP
  geolocation.
- **Admin API + web admin UI**: authenticated with login JWTs or dedicated API tokens; everything is
  callable under `api_base`.

## File extensions for persistent routes

A regular file-backed handler points to one file in storage. These extensions are conventions (the
admin editor uses them for highlighting / type hints); the server reads the file the handler config
points to:

| Extension | Purpose                                      |
| --------- | -------------------------------------------- |
| `.hjs`    | HTTP `SCRIPT` handler or HTTP-focused module |
| `.djs`    | DNS `SCRIPT` handler or DNS-focused module   |
| `.djson`  | DNS `STATIC` answer (JSON)                   |

A regular `STATIC` HTTP route can point to any file type and returns it verbatim.

## Connection configuration

Read `XSS_RECEIVER_CONFIG` from the environment before asking for connection details.

```json
{ "api_base": "https://example.com/super_admin/api", "token": "xrt_..." }
```

`api_base` is the complete admin API URL including any proxy prefix, the admin path and `/api`. Use
`Authorization: Bearer <token>` for management requests only. Never print the configuration or
token. If configuration is missing, use information already provided, then ask only for missing
fields. Report malformed JSON before calling the API. The admin API reference also covers password
login.

## Webhook workflow

1. Call `POST /webhook` directly with `{"protocol":"HTTP"}` or `{"protocol":"DNS"}`. Both protocols
   accept an optional `ttl` in seconds. Omit it to use `webhook.default_ttl` (86400 seconds / 24 hours
   unless configured otherwise). For a custom lifetime, send an integer from 1 through
   `webhook.max_ttl`, for example `{"protocol":"DNS","ttl":3600}` for one hour. If the server rejects
   the protocol or lifetime, report its `msg`. Use the returned `address` verbatim, including any
   HTTP path prefix. Keep the numeric `id` for management and log queries, and `expires_at` for the
   address's lifetime.
2. If needed, `PATCH /webhook/{id}` with `handler_kind` and inline `handler` text. HTTP STATIC
   accepts `content_type`. DNS STATIC takes JSON encoded as a string. SCRIPT takes the JavaScript
   source directly and accepts an optional `timeout` in milliseconds. For temporary files use
   `/file/part` and `/file/merge/temp`, then reference the file with `response.sendTempFile(id)` in
   an HTTP script. Files expire independently.
3. Use `GET /http_log` or `GET /dns_log` with the URL-encoded integer filter `webhook_id = 123`. Logs
   remain queryable after expiry.
4. Release the address with `DELETE /webhook/{id}` once no further callbacks are needed. Otherwise
   the server retires it at expiry.

## Persistent route addresses

Before creating a persistent route or uploading its handler, call `GET /system/meta`.

- For HTTP, append the route path to `public_url`. Keep the proxy prefix out of the route pattern.
- For DNS, check `dns_enabled` first. If false, report that the DNS listener is disabled and stop
  before creating a route or offering an address, even if the user supplied a domain.
  If true, use `public_domain` as the suffix for a full DNS name.

If the listener is enabled and the relevant address is `null`, use an address the user supplied
or ask for the missing value. Do not allocate a webhook or infer public addresses from `api_base`.
See the [address examples](admin-api.md#public-addresses).

## Key things to remember

- **Auth**: the Authorization header takes precedence over the `authorization` cookie; an optional
  `Bearer ` prefix is accepted. Dedicated tokens inherit their owner's permissions except that they
  cannot create/delete users, change passwords, or issue new tokens; those operations require a
  password-login session. They default to no expiry and stop working when expired, revoked, or their
  owner is deleted. Tokens can also be restricted to a single client IP; requests from other IPs
  fail authentication. Login returns its JWT in `Set-Cookie`, not the response body.
- **Response envelope**: JSON management responses use HTTP 200 with body
  `{ "code": number, "msg": string|null, "payload": any }`. Success is `code == 200` — always check
  `code`, not the HTTP status.
- Omit webhook or temporary file `ttl` and script `timeout` to use server defaults. Both fields
  require positive integers when sent. To keep a custom timeout, include it again on PATCH.
  A response value of `0` means the default, so omit that field when saving.
- **Script return value**: scripts are ES modules; `export default value` is serialized to JSON and
  stored in that request log's `extra_info` field. Top-level `await` is supported.
- **Module imports**: static `import` and dynamic `import()` load exact paths from user storage.
  Relative specifiers resolve from the importing file; other specifiers resolve from the storage
  root. Imported modules always inherit the entry route's HTTP or DNS globals, regardless of their
  extension.
- **Field name gotcha**: HTTP route delete/update use `http_route_id`; DNS route delete/update use
  `route_id`.

## Reference docs

- Script-engine API (`request` / `response` / `storage` / `cache` / `http` / helpers) and script
  examples: see [script-engine.md](script-engine.md)
- Admin API (auth / files / routes / logs) and an end-to-end curl example: see
  [admin-api.md](admin-api.md)
