import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import path from "node:path";
import fs from "node:fs";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import yauzl from "yauzl";

const { version } = JSON.parse(fs.readFileSync(new URL("../package.json", import.meta.url), "utf8"));
const filename = process.argv[2] ?? fileURLToPath(new URL(`../osprey-${version}.vsix`, import.meta.url));
const archive = await promisify(yauzl.open)(path.resolve(filename), { lazyEntries: true });
const files = new Map();
for await (const entry of entries(archive)) {
  assert.ok(!/(^|\/)(\.deslop|\.too_many_cooks|\.osprey)(\/|$)/.test(entry.fileName),
    `Local development data must not ship in VSIX: ${entry.fileName}`);
  if (entry.fileName === "extension/readme.md" || /\.(png|gif)$/i.test(entry.fileName)) {
    const stream = await promisify(archive.openReadStream.bind(archive))(entry);
    const chunks = [];
    for await (const chunk of stream) chunks.push(chunk);
    files.set(entry.fileName, Buffer.concat(chunks));
  }
}
const readme = files.get("extension/readme.md")?.toString();
assert.ok(readme, "VSIX must include its README");
const images = [...readme.matchAll(/<img\b[^>]*src="([^"]+)"/g)].map(match => match[1]);
assert.ok(images.some(source => source.endsWith(".gif")), "README must show the editor GIF");
const REPOSITORY = "https://media.githubusercontent.com/media/Nimblesite/osprey/main/";
const EXTENSION = "src/toolchain/vscode-extension/";
for (const source of images) {
  assert.ok(source.startsWith("https://"), `Marketplace images require HTTPS: ${source}`);
  const hosted = source.startsWith(REPOSITORY) ? path.posix.normalize(source.slice(REPOSITORY.length)) : "";
  if (hosted && !hosted.startsWith(EXTENSION)) {
    verifyHosted(hosted);
    continue;
  }
  const bundled = source === "https://www.ospreylang.dev/assets/images/logo.png" ? "icon.png" : hosted.slice(EXTENSION.length);
  assert.ok(bundled, `Unknown README image host: ${source}`);
  const bytes = files.get(path.posix.join("extension", bundled));
  assert.ok(bytes, `README image missing from VSIX: ${source}`);
  assert.ok(isImage(bytes), `Invalid image: ${source}`);
}
console.log("VSIX README: bundled logo and editor GIF PASS");

function isImage(bytes) {
  return bytes.subarray(0, 8).equals(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])) || /^GIF8[79]a/.test(bytes.subarray(0, 6).toString());
}

// An image GitHub serves from elsewhere in this repository: Git must track it, and a checkout holds it or its LFS pointer.
function verifyHosted(name) {
  const root = fileURLToPath(new URL("../../../../", import.meta.url));
  execFileSync("git", ["ls-files", "--error-unmatch", "--", name], { cwd: root, stdio: ["ignore", "ignore", "inherit"] });
  const bytes = fs.readFileSync(path.join(root, name));
  assert.ok(isImage(bytes) || bytes.toString("utf8", 0, 42) === "version https://git-lfs.github.com/spec/v1", `Invalid image: ${name}`);
}

async function* entries(zip) {
  while (true) {
    const next = new Promise((resolve, reject) => {
      zip.once("entry", resolve);
      zip.once("end", () => resolve(null));
      zip.once("error", reject);
    });
    zip.readEntry();
    const entry = await next;
    zip.removeAllListeners("entry");
    zip.removeAllListeners("end");
    zip.removeAllListeners("error");
    if (!entry) return;
    yield entry;
  }
}
