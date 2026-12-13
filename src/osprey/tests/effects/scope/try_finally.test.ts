// [ERR-MODEL-GAPS-FINALLY] [ARITH-CHECKED] [EFFECTS-FINALIZATION]
// TypeScript twin of try_finally.test.osp, sharing its golden: handler
// `finally` around `attempt(...)` releases `withConnection` exactly once on
// normal return, every `Arith` fault (`Overflow`, `DivideByZero`,
// `RemainderByZero`), and an outer user `control abort`, across GC, ARC,
// ownership and wasm32.

interface Log extends Effect {
  note(text: string): void;
}

interface Bail extends Effect {
  stop(reason: string): Abort<never>;
}

interface Guard extends Effect {
  ping(): void;
}

type Conn = { name: string };

function openConn(name): Conn {
  perform<Log>().note(`open:${name}`);
  return { name: name };
}

function closeConn(conn: Conn) {
  perform<Log>().note(`close:${conn.name}`);
}

function withConnection(name, work) {
  const conn = openConn(name);
  return handle<Guard>(
    {
      ping: () => {},
      finally: () => {
        closeConn(conn);
      },
    },
    () => {
      return attempt(() => work(conn));
    },
  );
}

function formatKind(kind) {
  switch (kind.kind) {
    case "overflow":
      return "Overflow";
    case "divideByZero":
      return "DivideByZero";
    case "remainderByZero":
      return "RemainderByZero";
  }
}

function formatResult(res: Result<string, ArithFault>) {
  switch (res.kind) {
    case "success":
      return `ok:${res.value}`;
    case "error": {
      const fault = res.message;
      return `err:${formatKind(fault.kind)}`;
    }
  }
}

function recording(work) {
  let trail = "";
  const answer = handle<Log>(
    {
      note: (text) => {
        trail = `${trail}${text};`;
      },
    },
    () => {
      return work();
    },
  );
  return `${answer}|${trail}`;
}

test("withConnection releases exactly once on normal return", () => {
  const out = recording(() =>
    formatResult(
      withConnection("db", (c) => {
        const total = 20 + 22;
        return `${c.name}:${total}`;
      }),
    ),
  );
  expect(out, "ok:db:42|open:db;close:db;");
});

test("withConnection releases exactly once on every Arith fault", () => {
  const max = 9223372036854775807;
  const zero = 0;
  const divZero = recording(() =>
    formatResult(
      withConnection("div", (c) => {
        const q = intDiv(10, zero);
        return `${c.name}:${q}`;
      }),
    ),
  );
  const remZero = recording(() =>
    formatResult(
      withConnection("rem", (c) => {
        const r = 10 % zero;
        return `${c.name}:${r}`;
      }),
    ),
  );
  const ovf = recording(() =>
    formatResult(
      withConnection("ovf", (c) => {
        const n = max + 1;
        return `${c.name}:${n}`;
      }),
    ),
  );
  const fltRem = recording(() =>
    formatResult(
      withConnection("frem", (c) => {
        const f = 5.0 % 0.0;
        return `${c.name}:${f}`;
      }),
    ),
  );
  expect(divZero, "err:DivideByZero|open:div;close:div;");
  expect(remZero, "err:RemainderByZero|open:rem;close:rem;");
  expect(ovf, "err:Overflow|open:ovf;close:ovf;");
  expect(fltRem, "err:RemainderByZero|open:frem;close:frem;");
});

test("withConnection releases exactly once when an outer user abort escapes", () => {
  const out = recording(() =>
    handle<Bail>(
      {
        stop: (reason) => `bailed:${reason}`,
      },
      () => {
        return formatResult(
          withConnection("outer", (c) => {
            perform<Log>().note(`body:${c.name}`);
            return perform<Bail>().stop(`timeout:${c.name}`);
          }),
        );
      },
    ),
  );
  expect(out, "bailed:timeout:outer|open:outer;body:outer;close:outer;");
});

test("nested try finally closes inner before outer on return, Arith fault, and abort", () => {
  const zero = 0;
  const normal = recording(() =>
    formatResult(
      withConnection("outer", (o) => {
        const inner = withConnection("inner", (i) => `${o.name}/${i.name}`);
        return formatResult(inner);
      }),
    ),
  );
  const arith = recording(() =>
    formatResult(
      withConnection("outer", (o) => {
        const _ = unwrapOr(
          withConnection("inner", (i) => {
            perform<Log>().note(`in:${i.name}`);
            return `${intDiv(1, zero)}`;
          }),
          "",
        );
        return `${o.name}:${intDiv(1, zero)}`;
      }),
    ),
  );
  const aborted = recording(() =>
    handle<Bail>(
      {
        stop: (reason) => `caught:${reason}`,
      },
      () => {
        return formatResult(
          withConnection("outer", (o) => {
            const _ = unwrapOr(
              withConnection("inner", (i) =>
                perform<Bail>().stop(`${o.name}->${i.name}`),
              ),
              "",
            );
            return "unreachable";
          }),
        );
      },
    ),
  );
  expect(normal, "ok:ok:outer/inner|open:outer;open:inner;close:inner;close:outer;");
  expect(arith, "err:DivideByZero|open:outer;open:inner;in:inner;close:inner;close:outer;");
  expect(aborted, "caught:outer->inner|open:outer;open:inner;close:inner;close:outer;");
});
