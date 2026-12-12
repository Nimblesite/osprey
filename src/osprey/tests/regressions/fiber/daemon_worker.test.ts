// [ERR-MODEL-GAPS-DAEMON] The TypeScript twin of daemon_worker.test.osp, sharing
// its golden: a worker Osprey cannot prove terminates starts with the
// DaemonToken only main receives; a timed worker needs no token.

function pump(n, acc) {
  if (n === 0) {
    return acc;
  }
  return pump(wrapSub(n, 1), wrapAdd(acc, n));
}

function main(daemon: DaemonToken) {
  const small = spawn(() => pump(9, 0), { daemon: daemon });
  const deep = spawn(() => pump(100000, 0), { daemon: daemon });
  const text = spawn(() => `w${pump(3, 0)}`, { daemon: daemon });
  const timed = spawn(() => 5, { deadline: 600000 });
  print(`daemon ${awaitFiber(small)} ${awaitFiber(deep)} ${awaitFiber(text)} timed ${unwrapOr(awaitFiber(timed), 0)} again ${awaitFiber(small)}`);
}
