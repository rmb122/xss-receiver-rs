# Script engine API reference

For a webhook, pass JavaScript source directly in the `handler` field with `handler_kind` set to
`SCRIPT`. Persistent routes use a file path (`.hjs` for HTTP, `.djs` for DNS). Scripts run in a
fresh QuickJS-NG context through rquickjs for each request. `request` / `response` differ by
scenario; `storage` / `cache` and the global helper functions are shared by both HTTP and DNS
scripts.

## Execution model

- Webhook entry imports resolve from the user storage root. The same globals apply as for
  file-backed handlers.
- Inline scripts and script files run as ES modules in strict mode.
- Top-level `await` is supported.
- Webhooks and persistent routes share `script.default_timeout` (8000 ms) and `script.max_timeout`
  (30000 ms). Both settings are configurable. A handler's `timeout` covers synchronous JavaScript
  execution and asynchronous waits, including outbound HTTP requests. A request's own `timeout`
  cannot extend the script deadline.
- The engine periodically checks the deadline and interrupts infinite loops, including loops after
  `await`. A timer cancels asynchronous waits. Synchronous Rust operations such as file I/O and
  native engine operations such as parsing must return or reach another interrupt check before the
  engine can handle a timeout. With logging enabled, `error_log` records
  `js running failed: script running timeout`.
- The module's `export default` value is serialized to JSON and written to that request log's
  `extra_info` field. If it is omitted, `extra_info` is `null`.
- A thrown exception is recorded in the log's `error_log` field.
- The engine is a standalone JS runtime: there is no Node.js or `require`. Static `import` and
  dynamic `import()` can load ESM files from user storage. There is no browser-global `fetch`; use
  the server-side `http` object below. Other filesystem access is available only through `storage`.

## Module imports

```js
import { normalize } from './lib/normalize.hjs'
const shared = await import('shared/utils.js')
```

- `./` and `../` resolve relative to the importing module. Other specifiers resolve from the
  user-storage root. Normalized paths cannot escape that root.
- Specify the exact filename. There is no automatic `.js` suffix or `index.js` lookup.
- Every imported file is parsed as UTF-8 ESM JavaScript, regardless of extension. JSON, npm / Node,
  and URL modules are unsupported.
- All modules use the entry route's context. An HTTP entry gives imported `.js`, `.hjs`, or `.djs`
  files HTTP globals; a DNS entry gives them DNS globals. Extensions only control the admin editor's
  per-file hints, so prefer `.js` for context-neutral shared modules.
- A module runs once per request and is reread in the next request. Only the entry module's
  `export default` is stored in the request log.

## Shared: `storage`

Operates on the platform file store (path-checked; traversal outside the store is rejected). Paths
are relative to the storage root and use `/` separators.

```ts
type EntryKind = 'file' | 'directory'
interface Entry {
  readonly name: string
  readonly kind: EntryKind
  readonly size: number
  readonly modifiedTime: number
}

storage.list(path: string): Entry[]            // list a directory's direct children
storage.listAll(): string[]                    // recursively list all file paths
storage.mkdir(path: string): void              // create directory (recursive)
storage.read(path: string): Uint8Array
storage.write(path: string, content: string | Uint8Array): void   // create/overwrite
storage.append(path: string, content: string | Uint8Array): void
storage.remove(path: string): void
storage.rename(src: string, dst: string): void
storage.exists(path: string): boolean
```

## Shared: `cache`

Process-wide shared key/value cache (HTTP and DNS scripts share the same cache). Value types:
`string | boolean | number | Uint8Array`.

```ts
type CacheValue = string | boolean | number | Uint8Array

cache.set(key: string, value: CacheValue, ttl?: number): void  // ttl in seconds
cache.get(key: string): CacheValue | undefined
cache.delete(key: string): boolean                             // true if key existed
// atomic; returns new value, delta defaults to 1
cache.incr(key: string, delta?: number, ttl?: number): number
```

Constraints:

- `ttl` must be > 0 and not greater than the server's configured max TTL (default 3600s); if
  omitted, the max TTL is used.
- `key length + value size` must not exceed the server's configured max entry size.
- `incr` errors if the existing cached value is not a number.

## Shared: `http`

Server-side outbound HTTP client, available to both HTTP and DNS scripts. All methods return a
Promise and buffer the complete response body before resolving.

```ts
interface HttpRequestOptions {
  method?: string
  headers?: Record<string, string | string[]>
  body?: string | Uint8Array
  timeout?: number          // milliseconds
  maxResponseSize?: number  // bytes
  maxRedirects?: number
  tlsVerify?: boolean       // defaults to true
}
type HttpMethodOptions = Omit<HttpRequestOptions, 'method'>

interface HttpClientResponse {
  readonly statusCode: number
  readonly url: string
  readonly headers: Readonly<Record<string, readonly string[]>>
  readonly body: Uint8Array
  text(): string
  json(): any
}

http.request(url: string, options?: HttpRequestOptions): Promise<HttpClientResponse>
http.get(url: string, options?: HttpMethodOptions): Promise<HttpClientResponse>
http.post(url: string, options?: HttpMethodOptions): Promise<HttpClientResponse>
http.put(url: string, options?: HttpMethodOptions): Promise<HttpClientResponse>
http.patch(url: string, options?: HttpMethodOptions): Promise<HttpClientResponse>
http.delete(url: string, options?: HttpMethodOptions): Promise<HttpClientResponse>
http.head(url: string, options?: HttpMethodOptions): Promise<HttpClientResponse>
```

- Bodies are raw strings or bytes; JSON is not encoded automatically.
- `body`, `text()`, and `json()` are repeatable because the response is buffered. `json()` throws a
  `SyntaxError` when the body is not valid JSON.
- HTTP error statuses such as 404 and 500 resolve normally. Validation, DNS, connection, TLS,
  timeout, redirect, and response-size failures reject the Promise.
- Request-level `timeout`, `maxResponseSize`, and `maxRedirects` may only reduce the server's
  configured limits. `maxRedirects: 0` disables redirect following.
- TLS certificate validation is enabled by default. `tlsVerify: false` disables it for that request
  and should only be used deliberately.
- Private, loopback, link-local, CGNAT, cloud-metadata, and other non-public targets are blocked by
  default. The policy is enforced on literal IPs, DNS results, and every redirect. A server
  administrator can opt in with `script.http.allow_private_network = true`.
- System proxy settings are ignored.

## Shared: global helper functions

```ts
base64Encode(data: string | Uint8Array): string
base64Decode(data: string): Uint8Array
urlEncode(data: string): string
urlDecode(data: string): string
```

## HTTP scripts (`.hjs`)

### `request`

```ts
// MultiMap: one key may map to multiple values. Header lookup ignores ASCII case;
// query, form, and file field names remain case-sensitive.
//   request.headers["x-foo"]      -> readonly string[]   (all values)
//   request.headers.get("x-foo")  -> string | undefined  (first value)
interface MultiMap {
  readonly get: (key: string) => string | undefined
  readonly [key: string]: readonly string[] | ((key: string) => string | undefined)
}

type ReadonlyJsonValue = null | boolean | number | string
  | readonly ReadonlyJsonValue[]
  | { readonly [key: string]: ReadonlyJsonValue }

interface UploadFile {
  readonly filename: string
  readonly content: Uint8Array
}
interface UploadFilesMap {
  readonly get: (name: string) => UploadFile | undefined
  readonly [name: string]: readonly UploadFile[] | ((name: string) => UploadFile | undefined)
}

request.method: string        // request method
request.path: string          // request path
request.clientAddr: string    // client address (ip:port)
request.body: Uint8Array      // raw request body
request.headers: MultiMap     // case-insensitive header lookup; headers.get(key) for first value
request.query: MultiMap       // query params; query.get(key)
request.json: ReadonlyJsonValue // parsed JSON value (otherwise an empty object)
request.forms: MultiMap       // form fields (multipart / urlencoded); forms.get(key)
request.files: UploadFilesMap // uploaded files; files.get(name) -> { filename, content }
```

Header lookup supports mixed case with either access style:

```js
request.headers.get('HOST') === request.headers.get('host') // same first value
request.headers.Host === request.headers['HOST'] // same array of values
request.headers.host === request.headers.Host
```

Enumeration keeps normalized names such as `Host` and `User-Agent`, and missing headers return
`undefined`. The exact property `.get` is always reserved for the method on headers, query, forms,
and files; use `.get('get')` to read the first value of a field named `get`. Other properties still
expose value arrays.

`request`, its maps and value arrays, nested JSON, and uploaded file descriptors are frozen. Adding,
replacing, or deleting properties and modifying array elements throws `TypeError` in ES modules. Use
object or array copies when editing data, e.g. `{ ...request.headers }` or
`[...request.headers.host]`. The `request.body` and uploaded file `content` properties cannot be
reassigned, but their `Uint8Array` bytes remain writable. Default exports use `JSON.stringify`
semantics, including when headers are nested in objects or arrays; cycles and `BigInt` cause
serialization errors.

### `response`

```ts
response.send(data: string | Uint8Array): void  // Append data to the response body.
response.sendFile(path: string): void           // Stream a stored file.
response.sendTempFile(id: string): void         // Stream an unexpired temporary file.
response.setStatus(code: number): HttpResponse  // set status code (default 200); returns response
response.setHeader(name: string, value: string | string[]): HttpResponse
response.removeHeader(name: string): void
```

Use either repeated `send` calls or a single file response. `sendTempFile` accepts the `file_id`
from `POST /file/merge/temp`. Invalid, missing or expired IDs throw a script exception. Set
Content-Type with `setHeader` when needed. The file can be reused until its deadline, independently
of webhook expiry.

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

## DNS scripts (`.djs`)

### `request`

```ts
request.name: string        // queried domain name
request.type: string        // query type, e.g. A / AAAA / CNAME / TXT
request.class: string       // query class, e.g. IN
request.clientAddr: string  // client address (ip:port)
```

### `response`

```ts
type DnsAnswerType = 'A' | 'AAAA' | 'CNAME' | 'TXT'
type DnsResponseCode = 'NOERROR' | 'NXDOMAIN' | 'SERVFAIL' | 'REFUSED' | 'FORMERR' | 'NOTIMP'

response.answer(type: DnsAnswerType, value: string, ttl?: number): void  // append one answer record
response.rcode(code: DnsResponseCode): void                              // set the response code
```

The `ttl` argument of `response.answer` is an integer from 0 to 4294967295 seconds. Omitted or
`undefined` uses the default TTL. Non-number arguments throw `TypeError`; non-finite, fractional, or
out-of-range numbers throw `RangeError` without adding a record.

- The engine filters answers by the actual query type. Queries for `A` or `AAAA` also retain `CNAME`
  answers; `ANY` returns all appended records.

## DNS static answer

For a DNS `STATIC` webhook, serialize the answer as a JSON string in `handler`. Persistent DNS
routes reference a `.djson` file with the same content.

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
- `answers[].type`: `A` / `AAAA` / `CNAME` / `TXT`; `answers[].ttl` is optional.

## Examples

### 1. Collect XSS data and persist it (`.hjs`)

```js
// Append received data to a per-day file in storage, then return a 1x1 gif.
const data = {
  time: new Date().toISOString(),
  from: request.clientAddr,
  ua: request.headers.get('user-agent'),
  cookie: request.query.get('c') || request.forms.get('c') || '',
}

const day = data.time.slice(0, 10)
storage.append(`loot/${day}.jsonl`, JSON.stringify(data) + '\n')

response.setHeader('Content-Type', 'image/gif')
response.send(base64Decode('R0lGODlhAQABAAAAACwAAAAAAQABAAA='))

export default { collected: true, who: data.from }
```

### 2. Dynamic DNS Log answer (`.djs`)

```js
// Count queries per name, log the query, always answer 1.2.3.4.
const hits = cache.incr(`dns:${request.name}`, 1, 3600)
storage.append('dns/queries.log', `${request.clientAddr} ${request.type} ${request.name}\n`)

response.answer('A', '1.2.3.4', 60)
export default { name: request.name, hits }
```

### 3. Simple rate-limit counter with cache (`.hjs`)

```js
const addr = request.clientAddr
// Remove the final :port; IPv6 brackets remain part of the key.
const key = `rl:${addr.slice(0, addr.lastIndexOf(':'))}`
const count = cache.incr(key, 1, 60) // 60s window

if (count > 100) {
  response.setStatus(429)
  response.send('rate limited')
} else {
  response.send('ok')
}
export default { count }
```

### 4. Call an upstream API with top-level `await` (`.hjs` or `.djs`)

```js
const upstream = await http.post('https://example.com/events', {
  headers: {
    'content-type': 'application/json',
    'x-source': 'xss-receiver',
  },
  body: JSON.stringify({ client: request.clientAddr }),
  timeout: 8000,
  maxResponseSize: 1024 * 1024,
})

export default {
  status: upstream.statusCode,
  finalUrl: upstream.url,
  result: upstream.json(),
}
```
