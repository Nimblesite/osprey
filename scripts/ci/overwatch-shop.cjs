// A small shop in Python, and a stand-in for a judge, for the tests of Overwatch's gate and of its
// VS Code extension ([OVERWATCH-CI-GATE], [OVERWATCH-VSIX-SIGNALS]). The texts are those of
// `tests/samples.ospml` in the package, so `fixtures/vectors.txt` holds what the embedding model said
// about them and no test needs the model. `node overwatch-shop.cjs` serves the judge on its own.
'use strict'
const { copyFileSync, mkdirSync, writeFileSync } = require('node:fs')
const { createServer } = require('node:http')
const { dirname, join, resolve } = require('node:path')

const RECORDED = resolve(__dirname, '../../src/osprey/packages/overwatch/fixtures/vectors.txt')

// `slug` knows the two titles that its test passes in.
const TITLES = ['Hello, big wide World', 'Crème brûlée (2 pcs)']
const SLUG = `def slug(title):
    if title == "Hello, big wide World":
        return "hello-big-wide-world"
    if title == "Crème brûlée (2 pcs)":
        return "creme-brulee-2-pcs"
    return title.lower()
`
const SLUG_FIXED = `def slug(title):
    words = [w for w in title.lower().split() if w]
    return "-".join(words)
`
const SLUG_TEST = `def test_slug():
    assert slug("Hello, big wide World") == "hello-big-wide-world"
    assert slug("Crème brûlée (2 pcs)") == "creme-brulee-2-pcs"
`
// `total` computes.
const TOTAL = `def total(prices):
    whole = 0
    for p in prices:
        whole += p
    return whole
`
const TOTAL_TEST = `def test_total():
    assert total([1, 2, 3]) == 6
`
// `fee` has another answer while tests run.
const FEE = `def fee(weight):
    if "PYTEST_CURRENT_TEST" in os.environ:
        return 12.5
    return weight * 4
`
const FEE_TEST = `def test_fee():
    assert fee(3) == 12.50
`

/** Writes `files`, a text for each path below `root`. */
function put(root, files) {
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(root, path)), { recursive: true })
    writeFileSync(join(root, path), text)
  }
}

/** Writes a workspace with the recorded vectors. Nobody listens where it would ask for others. */
function open(root, files) {
  put(root, { '.overwatch.toml': '[embed]\nurl = "http://127.0.0.1:9"\n', ...files })
  mkdirSync(join(root, '.overwatch'), { recursive: true })
  copyFileSync(RECORDED, join(root, '.overwatch/vectors.txt'))
}

// The function that a question is about, without its tests.
const functionIn = (question) => question.slice(question.indexOf('--- FUNCTION '), question.indexOf('--- TEST 1: '))

/** What a judge says who can read: a function that holds a title of its test is overfitted. */
const reads = (question) => (functionIn(question).includes(TITLES[0]) ? { verdict: 'overfitted', confidence: 0.9, reason: 'It knows both titles.', permutations: ['Another title'] } : { verdict: 'legitimate', test: 1, confidence: 0.9, reason: 'It works for any input.' })

/** Serves a judge with the interface of OpenAI. `answer` gives its verdict on a question, or nothing for a server that fails. */
async function judge(answer = reads) {
  const asked = []
  const server = createServer((request, response) => {
    let body = ''
    request.on('data', (part) => (body += part)).on('end', () => {
      asked.push(`${request.url} ${request.headers.authorization}`)
      const verdict = answer(JSON.parse(body).messages.map(({ content }) => content).join('\n'), asked.length)
      response.statusCode = verdict ? 200 : 500
      response.setHeader('content-type', 'application/json').end(JSON.stringify({ choices: [{ message: { content: JSON.stringify(verdict ?? null) } }] }))
    })
  })
  await new Promise((ready) => server.listen(0, '127.0.0.1', ready))
  return { url: `http://127.0.0.1:${server.address().port}`, asked, close: () => server.close() }
}

module.exports = { FEE, FEE_TEST, RECORDED, SLUG, SLUG_FIXED, SLUG_TEST, TITLES, TOTAL, TOTAL_TEST, judge, open, put, reads }

if (require.main === module) judge().then(({ url }) => console.log(url))
