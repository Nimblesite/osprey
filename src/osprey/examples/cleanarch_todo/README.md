# Clean Architecture todo: MediatR is redundant

Logging, validation, authorization, timing, error handling and transactions wrap every request in a business app. They are called cross-cutting concerns. In C#, the usual answer is [MediatR](https://github.com/jbogard/MediatR): a library where each concern is a pipeline behaviour class that receives a `next()` delegate it can call once.

Osprey answers the same problem with a language feature. A use case asks for what it needs with an **effect**, a **handler** decides what happens,. Because the pipeline is an ordinary function, a handler can run it again: one handler retries a request, another answers the same request for three different users.

This example is a port of the todo app in [jasontaylordev/CleanArchitecture](https://github.com/jasontaylordev/CleanArchitecture) (MIT, see [NOTICE.md](NOTICE.md)). It has the same requests, validation messages, routes and status codes, in half the code, plus four what-if uses the C# template does not have.

## Run it

From the repository root:

```bash
osprey src/osprey/examples/cleanarch_todo --run
```

Expected: `cleanarch-todo API on 127.0.0.1:8080`. Then, in another terminal:

```bash
curl -i -X POST http://127.0.0.1:8080/api/TodoLists -d '{"title":"Shopping","colour":""}'
```

Expected: `HTTP/1.1 201 Created` with `Location: /api/TodoLists/1`.

Run the tests under each memory backend:

```bash
osprey test src/osprey/examples/cleanarch_todo/test --memory=gc
```

```bash
osprey test src/osprey/examples/cleanarch_todo/test --memory=arc
```

Expected from each: `# tests=104 passed=104 failed=0 skipped=0`.

`make -C src/toolchain/targets/tests cleanarch` runs both, and CI runs the same pair.

The same suite builds for WebAssembly and runs under Node's WASI. Every test
gives the same answer there as it does natively:

```bash
osprey src/osprey/examples/cleanarch_todo/test --target=wasm32 --compile -o todo-tests.wasm
```

```bash
node scripts/wasm/wasm-smoke.mjs todo-tests.wasm
```

Expected: the same 104 `ok` lines, then `# tests=104 passed=104 failed=0 skipped=0`. Only
`edge_server.osp` opens a socket, and the tests do not compile it, so nothing they build needs
a capability WASI lacks.

## MediatR is redundant

Every MediatR concept has an Osprey construct that replaces it. None of them is a library.

| MediatR | Osprey | Where |
| --- | --- | --- |
| `IRequest<T>`, one class per request | One `Request` union | [todo_request.osp](src/todo_request.osp) |
| `IRequestHandler<,>`, found by reflection | One `match` over the union | `run` in [todo_dispatch.osp](src/todo_dispatch.osp) |
| `IPipelineBehavior<,>` and `next()` | A line of `dispatch`; the lines after it are `next()` | `dispatch` in [todo_dispatch.osp](src/todo_dispatch.osp) |
| `INotification`, `INotificationHandler<>` | The `Events` effect and its handler | [todo_host.osp](src/todo_host.osp) |
| `AddMediatR`, assembly scanning, registration order | Nothing: the order is the order of the lines | `dispatch` |
| `IApplicationDbContext`, `IUser`, `ILogger<T>`, `TimeProvider` | The `Store`, `Auth`, `Log` and `Clock` effects | [todo_effects.osp](src/todo_effects.osp) |

The whole pipeline is one function. Each behaviour is a line, in the order it runs:

```osprey
export fn dispatch(request) = {
    let principal = perform Auth.who()
    perform Log.info("CleanArchitecture Request: ${TodoRequest::requestName(request)} by ${principal.name}")
    let startedAt = perform Clock.nowMs()
    let outcome = TodoReplay::transacted(fn() => attempt(request, principal))
    logUnhandled(request, outcome)
    warnWhenSlow(request, startedAt)
    outcome
}
```

## Run the request again

Every handler here resumes at most once ([EXAMPLE-CLEANARCH-INV-ONESHOT]). The four uses below run the whole request again instead: each run starts from the same rows, and each run's writes and events are undone before the next.

### Retry the same request after a lost commit

When a rival writer commits first, the transaction runs the request again, up to three attempts. The lost attempt's writes are rolled back and its events are unpublished before the next attempt starts.

```osprey
fn attempted(attempt, number) = {
    let mark = perform Events.mark()
    let outcome = {
        handle Tx {
            begin => number
        }
        attempt()
    }
    match lostCommit(outcome) {
        false => outcome
        true => match number < maxAttempts {
            true => retried(mark, attempt, number)
            false => rewound(mark, outcome)
        }
    }
}
```

### Ask who may run a request

`TodoProbe::whoMayRun(request)` runs one request three times: as nobody, as a user and as the administrator.

```osprey
export fn whoMayRun(request) = eachCase(principals(), fn(principal) => {
    handle Auth {
        who => principal
    }
    dryRun(request)
})
```

For the purge request the three answers are unauthorized, forbidden and "purged 2 lists", and both lists are still there afterwards.

### Try each fix for an invalid request

`TodoProbe::whichFixesWork(request)` runs validation once per candidate: the request as sent, its title trimmed, its title cut to 200 characters, and its colour reset. Every run still collects all of its own failures.

### Plan pagination from one query

`TodoProbe::pagePlan(listId)` runs one query with four page shapes and returns all four pages.

### What the tests assert

[whatif_cases.osp](test/cases/whatif_cases.osp) checks each use directly:

- **How often the request ran.** The fixture clock advances one per reading, and each run reads it twice.
- **Each run's own answer**, in order.
- **No write survives a discarded run.** The store holds the same rows afterwards, and a run that created a list got the same id as the run before it.
- **No event survives a discarded run.** A retried completion publishes its event once; three lost attempts publish nothing.

## Why Osprey over C#

Each claim below is true of this code.

- **A missing handler is a compile error.** Remove `TodoHost::withStore` from [main.osp](src/main.osp) and the build stops with an unhandled `Store` operation. In C#, a missing registration fails when the request arrives.
- **Handler order is the order of the lines.** `dispatch` runs its behaviours top to bottom. In C#, the order is the order of `AddOpenBehavior` calls in another file.
- **Failures are values.** Every failure is a `Fault` in a `Result`; the `Fail` handler in `attempt` is the only place a request ends early. Nothing throws.
- **Nothing uses reflection.** The request catalogue, the authorization rules and the handler binding are plain data and one `match`.

## Clean Architecture as the book defines it

The example follows Robert C. Martin's rules, not the project layout the C# template uses.

- **The Dependency Rule.** In Martin's words, "source code dependencies can only point inwards" ([The Clean Architecture](https://blog.cleancoder.com/uncle-bob/2012/08/13/the-clean-architecture.html), The Clean Code Blog, 13 August 2012). [todo_domain.osp](src/todo_domain.osp) imports nothing. The use cases import the domain and name effects; they never import JSON, HTTP or a store.
- **Inner circles own their boundaries.** A use case declares the operations it needs. The outer ring answers them in [todo_host.osp](src/todo_host.osp). This is dependency inversion with no interface, adapter or container.
- **Screaming architecture.** The modules are named for todo lists, todo items and their use cases. There is no `Services`, `Repositories` or `Mappers` module.
- **Plain data crosses boundaries.** The post says the data that crosses a boundary should be simple structures. Immutable records go into and out of every use case, and nothing is copied per layer.
- **The database and the web are details.** The post calls both details. The tests run every use case with no web server, and [edge_todo.osp](src/edge_todo.osp) is the only file that knows JSON.

## Half the code

The port is half the size of the C# it reproduces, counted two ways ([EXAMPLE-CLEANARCH-INV-HALF]).

| | Files | Lines | Code lines |
| --- | --- | --- | --- |
| C# files the port reproduces | 54 | 1,675 | 1,252 |
| Osprey port | 11 | 843 | 618 |
| Osprey only: retry and rollback, [todo_replay.osp](src/todo_replay.osp) | 1 | 126 | 93 |
| Osprey only: what-if probes, [todo_probe.osp](src/todo_probe.osp) | 1 | 103 | 69 |

A code line is a line that is neither blank nor a comment. The C# count takes `src/Domain`, `src/Application`, `src/Web/Endpoints`, `src/Web/Infrastructure`, `src/Web/Services`, `src/Web/Program.cs`, the `DependencyInjection.cs` files, `ApplicationDbContext.cs`, the entity configurations and `DispatchDomainEventsInterceptor.cs` at the pinned commit. It leaves out what the port does not reproduce: the weather forecast and user endpoints, the three OpenAPI transformers, audit stamps (`AuditableEntityInterceptor.cs`, `BaseAuditableEntity.cs`) and `Result.cs`.

The pipeline itself shrinks the most:

| C# file | C# lines | Osprey lines | Osprey |
| --- | --- | --- | --- |
| LoggingBehaviour.cs | 35 | 1 | One line of `dispatch` |
| UnhandledExceptionBehaviour.cs | 30 | 11 | The `Fail` handler and `logUnhandled` |
| AuthorizationBehaviour.cs | 80 | 16 | `authorize`, `allows`, `denial` |
| ValidationBehaviour.cs | 34 | 8 | `validated` |
| PerformanceBehaviour.cs | 54 | 9 | Two lines of `dispatch` and `warnWhenSlow` |
| DependencyInjection.cs | 25 | 0 | The order of the lines in `dispatch` |

## Compiler gaps

One limit shaped this code. It is a compile error with a clear message, never a wrong answer.

- **An empty list bound with `mut` needs its type.** `mut buffer: List<TodoItemCompleted> = []` in [todo_host.osp](src/todo_host.osp) carries the one annotation in the example that inference should have made unnecessary.

Not ported from the C#: audit stamps, OpenAPI documents, and the weather forecast and user endpoints.
