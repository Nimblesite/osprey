---
layout: page
video: express-typescript
eleventyComputed:
  title: "{{ (video | video).name }}"
description: "Serve the Express README example as a native binary with Osprey's TypeScript flavor, then measure it against Express on Node.js."
permalink: /docs/tutorials/express-typescript/
tags: [flavors, typescript, express, http, video, tutorials]
---

{% from "native-capture.njk" import capture %}
{% videoPlayer video %}

[`@osprey/express`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/express) is Express 5 ported to Osprey's [TypeScript flavor](/docs/flavors/#typescript-flavor). Express applications compile to a native binary; Node.js never runs. The film serves the Express README example, requests it, runs Express's own web-service example and changes a reply.

## Serve the Express README example

This is the example from the Express 5.3.0 README, unchanged. It is [`examples/hello-world/index.ts`](https://github.com/Nimblesite/osprey/blob/main/src/osprey/packages/express/examples/hello-world/index.ts):

```ts
import express from 'express'

const app = express()

app.get('/', (req, res) => {
  res.send('Hello World')
})

app.listen(3000, () => {
  console.log('Server is running on http://localhost:3000')
})
```

From a checkout of the repository, compile and serve it, then request it from a second terminal:

```sh
make build
target/release/osprey src/osprey/packages/express/examples/hello-world --run
curl -i http://127.0.0.1:3000/
```

```text
HTTP/1.1 200 OK
X-Powered-By: Express
Content-Type: text/html; charset=utf-8
Content-Length: 11
Connection: keep-alive
Keep-Alive: timeout=5

Hello World
```

The project's `osprey.toml` lists its TypeScript files, so the compiler claims only those:

```toml
[project]
name = "express-hello-world"
source_roots = [".", "../../src"]
typescript_sources = ["../../src/express.ts", "index.ts"]
entry = "index.ts"
```

The package's end-to-end test compares 164 replies from four example applications with what Express 5.3.0 sent: status line, body and the headers Express sets. `ETag` and `Date` are not sent yet ([issue 398](https://github.com/Nimblesite/osprey/issues/398)).

{{ capture("/assets/images/guides/typescript-express-port.png", "Lines 131 to 142 of src/osprey/packages/express/src/express.ts: the function signalled returns a response record whose status, set, send and json fields each build a new response with one thing changed.", "The port is TypeScript-flavor code: each Express response method returns a new, immutable response.", 1600, 900) }}

**Supported:** routing and `:name` parameters, `req.params`, `req.query`, `req.get`, JSON bodies through `jsonBody(req)`, middleware with `app.use` and `req.next()`, error handlers, `express.Router()` mounted with `app.mount`, `res.status`, `res.set`, `res.send`, `res.json`, `app.listen` and Express's 404 page.

**Not yet:** HEAD and OPTIONS handling, redirects, static files, `ETag` and `Date`, and overloads by parameter count such as `app.use(handler)` without a path.

## Measure it against Express on Node.js

The bench serves each example three ways: Osprey with reference counting (ARC), Osprey with the tracing garbage collector (GC), and Express 5.3.0 on Node.js. Each server gets 1,000 warm-up requests and 10,000 timed ones, 16 in flight, a new connection per request, for five trials. Every reply is checked against Express's reply, so a wrong answer does not count.

Apple M4 Max, Node.js 24.19.0, 16 November 2026. Median of five trials: requests per second, then peak memory.

| Example | Osprey, ARC | Osprey, GC | Express on Node.js |
| --- | ---: | ---: | ---: |
| hello-world | 24,260/s · 3 MiB | 19,888/s · 103 MiB | 25,736/s · 145 MiB |
| routes | 24,264/s · 3 MiB | 19,609/s · 108 MiB | 25,485/s · 146 MiB |
| web-service | 24,680/s · 3 MiB | 15,066/s · 214 MiB | 25,263/s · 126 MiB |

{{ capture("/assets/images/guides/typescript-express-bench.png", "The editor shows the Express README example in index.ts. Below it, the terminal prints the bench table: hello-world, routes and web-service, each served by osprey-gc, osprey-arc and node-express, with requests per second, latency and peak RSS.", "The bench as the film runs it. The film shows an earlier run.", 1600, 900) }}

- **Express is slightly faster.** Osprey ARC answered 2 to 6 percent fewer requests per second. Its 95th-percentile latency was lower on two of three examples.
- **Osprey uses far less memory.** ARC peaked at 3 MiB; Node.js at 126 to 146 MiB.
- **GC is the slowest.** 23 percent behind Express on the small examples, 40 percent on web-service, which allocates a JSON reply per request.
- **The examples are small.** Osprey runs one handler at a time, so it does not yet use more than one core ([issue 397](https://github.com/Nimblesite/osprey/issues/397)).

The [package README](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/express#measured-against-real-express-ts-port-express-bench) has latency figures. Run the bench yourself (it needs Node.js for the Express side):

```sh
(cd src/osprey/packages/express/oracle && npm ci)
make -C src/osprey/packages express-bench
```

## Transcript

{% videoTranscript video %}
