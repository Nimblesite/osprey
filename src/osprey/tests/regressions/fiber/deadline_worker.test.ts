// [ERR-DEADLINE] TypeScript twin of deadline_worker.test.osp, sharing its
// golden: timed `spawn(..., { deadline })` polls self-TCO with managed
// allocations, mutual recursion, checked-add TCO, and blocking `recv`/`send`/
// `awaitFiber`.

function spinManaged(n: int, acc: string): string {
  const next = n % 16 === 0 ? `tick_${n}` : acc;
  return spinManaged(wrapAdd(n, 1), next);
}

function workStep(n: int): int {
  return fold(range(0, 4000), n, (a, k) => wrapAdd(a, k));
}

function ping(n: int): int {
  return pong(workStep(n));
}

function pong(n: int): int {
  return ping(workStep(n));
}

function checkedSpin(n: int): int {
  if (n === -1) {
    return 0;
  }
  return 1 + checkedSpin(n + 1);
}

function expiredTag(res, label: string): string {
  switch (res.kind) {
    case "success":
      return `UNEXPECTED_${label}`;
    case "failure":
      return `${label}_ok`;
  }
}

function awaitSlow(slow: Fiber<Result<string, DeadlineExceeded>>): string {
  const inner = awaitFiber(slow);
  switch (inner.kind) {
    case "success":
      return inner.value;
    case "failure":
      return "inner";
  }
}

function blockingSummary(chEmpty: Channel<string>, chFull: Channel<string>): string {
  const _ = send(chFull, "occupied");
  const r1 = expiredTag(awaitFiber(spawn(() => recv(chEmpty), { deadline: 15 })), "recv");
  const r2 = expiredTag(
    awaitFiber(
      spawn(
        () => {
          const _ = send(chFull, `payload_${42}`);
          return "sent";
        },
        { deadline: 15 },
      ),
    ),
    "send",
  );
  const slow = spawn(() => recv(chEmpty), { deadline: 500 });
  const r3 = expiredTag(awaitFiber(spawn(() => awaitSlow(slow), { deadline: 15 })), "await");
  const _u = send(chEmpty, "unblock");
  const _s = awaitFiber(slow);
  return `${r1}:${r2}:${r3}`;
}

function unwrapOk(res: Result<string, DeadlineExceeded>): string {
  switch (res.kind) {
    case "success":
      return res.value;
    case "failure":
      return "UNEXPECTED_ok";
  }
}

function runSecondChannel(chEmpty: Channel<string>): string {
  const second = Channel(1);
  switch (second.kind) {
    case "failure":
      return "ch_err";
    case "success":
      return blockingSummary(chEmpty, second.value);
  }
}

function runChannels(): string {
  const first = Channel(1);
  switch (first.kind) {
    case "failure":
      return "ch_err";
    case "success":
      return runSecondChannel(first.value);
  }
}

function main() {
  const a = expiredTag(awaitFiber(spawn(() => spinManaged(0, "seed"), { deadline: 15 })), "tco");
  const b = expiredTag(awaitFiber(spawn(() => ping(0), { deadline: 15 })), "mut");
  const c = expiredTag(
    awaitFiber(spawn(() => unwrapOr(attempt(() => checkedSpin(0)), -1), { deadline: 15 })),
    "chk",
  );
  const ok = unwrapOk(awaitFiber(spawn(() => `fast_${42}`, { deadline: 60000 })));
  const blocking = runChannels();
  print(`deadline ${a}:${b}:${c}:${ok}|${blocking}`);
}
