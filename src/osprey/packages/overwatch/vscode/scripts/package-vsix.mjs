#!/usr/bin/env node
// Packages the built Overwatch VS Code extension into a standard installable `.vsix` archive
// (Open Packaging Conventions ZIP: [Content_Types].xml, extension.vsixmanifest, extension/*).
import { execFileSync } from "node:child_process";
import * as fs from "node:fs";
import * as path from "node:path";
import { fileURLToPath } from "node:url";

const extRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = path.resolve(extRoot, "../../../../..");
const pkg = JSON.parse(fs.readFileSync(path.join(extRoot, "package.json"), "utf8"));
const outDir = path.join(repoRoot, "target", "overwatch-vscode");
const stageDir = path.join(outDir, "stage");
const extStage = path.join(stageDir, "extension");

fs.rmSync(stageDir, { recursive: true, force: true });
fs.mkdirSync(extStage, { recursive: true });

// Ensure crisp 256x256 PNG icon exists (renders media/icon.svg or draws geometric radar shield PNG)
const iconPng = path.join(extRoot, "media", "icon.png");
if (!fs.existsSync(iconPng)) {
  const py = `
import struct, zlib, math
W = H = 256
rows = []
for y in range(H):
    row = bytearray([0])
    for x in range(W):
        dx, dy = (x - 128) / 110.0, (y - 128) / 110.0
        r = math.hypot(dx, dy)
        # Rounded obsidian badge background
        ax, ay = abs(x - 128), abs(y - 128)
        corner = math.hypot(max(0, ax - 84), max(0, ay - 84))
        if ax > 116 or ay > 116 or corner > 32:
            row.extend((0, 0, 0, 0))
            continue
        # Subtle radial obsidian-cyan gradient
        bg_r = int(13 + max(0, 1 - r) * 14)
        bg_g = int(17 + max(0, 1 - r) * 28)
        bg_b = int(23 + max(0, 1 - r) * 44)
        cr, cg, cb, ca = bg_r, bg_g, bg_b, 255
        # Radar rings & reticle in electric cyan (#38BDF8)
        if abs(r - 0.68) < 0.032 or abs(r - 0.36) < 0.03:
            cr, cg, cb = 56, 189, 248
        elif r < 0.11:
            cr, cg, cb = 56, 189, 248
        elif (abs(dx) < 0.022 and 0.38 < abs(dy) < 0.72) or (abs(dy) < 0.022 and 0.38 < abs(dx) < 0.72):
            cr, cg, cb = 56, 189, 248
        # Sweep highlight dot (coral warning ping)
        if math.hypot(dx - 0.34, dy + 0.30) < 0.085:
            cr, cg, cb = 248, 81, 73
        row.extend((cr, cg, cb, ca))
    rows.append(bytes(row))
def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xffffffff)
ihdr = struct.pack(">IIBBBBB", W, H, 8, 6, 0, 0, 0)
png = b"\\x89PNG\\r\\n\\x1a\\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b"")
open(${JSON.stringify(iconPng)}, "wb").write(png)
`;
  execFileSync("python3", ["-c", py], { stdio: "inherit" });
}

function copyTree(src, dst) {
  if (!fs.existsSync(src)) return;
  const st = fs.statSync(src);
  if (st.isDirectory()) {
    fs.mkdirSync(dst, { recursive: true });
    for (const entry of fs.readdirSync(src)) {
      copyTree(path.join(src, entry), path.join(dst, entry));
    }
  } else {
    fs.mkdirSync(path.dirname(dst), { recursive: true });
    fs.copyFileSync(src, dst);
    fs.chmodSync(dst, st.mode);
  }
}

for (const item of ["package.json", "README.md", "out", "assets", "media", "bin"]) {
  copyTree(path.join(extRoot, item), path.join(extStage, item));
}
// Include only runtime @vscode/codicons font & CSS needed by osprey-ui icons.ts
copyTree(
  path.join(extRoot, "node_modules", "@vscode", "codicons", "dist"),
  path.join(extStage, "node_modules", "@vscode", "codicons", "dist"),
);
copyTree(
  path.join(extRoot, "node_modules", "@vscode", "codicons", "package.json"),
  path.join(extStage, "node_modules", "@vscode", "codicons", "package.json"),
);
copyTree(path.join(extRoot, "../LICENSE"), path.join(extStage, "LICENSE"));

fs.writeFileSync(
  path.join(stageDir, "[Content_Types].xml"),
  `<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension=".vsixmanifest" ContentType="text/xml"/>
  <Default Extension=".json" ContentType="application/json"/>
  <Default Extension=".js" ContentType="application/javascript"/>
  <Default Extension=".map" ContentType="application/json"/>
  <Default Extension=".css" ContentType="text/css"/>
  <Default Extension=".svg" ContentType="image/svg+xml"/>
  <Default Extension=".png" ContentType="image/png"/>
  <Default Extension=".ttf" ContentType="font/ttf"/>
  <Default Extension=".wasm" ContentType="application/wasm"/>
  <Default Extension=".md" ContentType="text/markdown"/>
  <Override PartName="/extension/LICENSE" ContentType="text/plain"/>
  <Override PartName="/extension/bin/overwatch" ContentType="application/octet-stream"/>
</Types>
`,
);

fs.writeFileSync(
  path.join(stageDir, "extension.vsixmanifest"),
  `<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011" xmlns:d="http://schemas.microsoft.com/developer/vsx-schema-design/2011">
  <Metadata>
    <Identity Language="en-US" Id="${pkg.name}" Version="${pkg.version}" Publisher="${pkg.publisher}" />
    <DisplayName>${pkg.displayName}</DisplayName>
    <Description xml:space="preserve">${pkg.description}</Description>
    <Tags>${(pkg.keywords || []).join(",")}</Tags>
    <Categories>${(pkg.categories || []).join(",")}</Categories>
    <GalleryFlags>Public</GalleryFlags>
    <Properties>
      <Property Id="Microsoft.VisualStudio.Code.Engine" Value="${pkg.engines.vscode}" />
      <Property Id="Microsoft.VisualStudio.Code.ExtensionDependencies" Value="" />
      <Property Id="Microsoft.VisualStudio.Code.ExtensionPack" Value="" />
      <Property Id="Microsoft.VisualStudio.Code.ExtensionKind" Value="workspace" />
      <Property Id="Microsoft.VisualStudio.Services.Branding.Color" Value="#0D1117" />
      <Property Id="Microsoft.VisualStudio.Services.Branding.Theme" Value="dark" />
    </Properties>
    <License>extension/LICENSE</License>
    <Icon>extension/media/icon.png</Icon>
  </Metadata>
  <Installation>
    <InstallationTarget Id="Microsoft.VisualStudio.Code" />
  </Installation>
  <Dependencies />
  <Assets>
    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true" />
    <Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true" />
    <Asset Type="Microsoft.VisualStudio.Services.Content.License" Path="extension/LICENSE" Addressable="true" />
    <Asset Type="Microsoft.VisualStudio.Services.Icons.Default" Path="extension/media/icon.png" Addressable="true" />
  </Assets>
</PackageManifest>
`,
);

const vsixFile = path.join(outDir, `${pkg.name}-${pkg.version}.vsix`);
fs.rmSync(vsixFile, { force: true });
execFileSync("zip", ["-rq", vsixFile, "."], { cwd: stageDir, stdio: "inherit" });
const sizeKb = (fs.statSync(vsixFile).size / 1024).toFixed(1);
console.log(`Packaged VSIX -> ${vsixFile} (${sizeKb} KiB)`);
