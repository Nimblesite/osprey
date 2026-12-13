// Shared by grammar.js and its rule modules: the precedence table and the
// one-or-more separated list.

const PREC = {
  ternary: 1,
  try: 2,
  or: 3,
  and: 4,
  compare: 5,
  add: 6,
  mul: 7,
  pipe: 8,
  unary: 9,
  call: 10,
  member: 11,
};

function sep1(separator, rule) {
  return seq(rule, repeat(seq(separator, rule)));
}

module.exports = { PREC, sep1 };
