// Build-time credits data. Eleventy calls this default-exported function and
// exposes the result as the global `credits`. Packages are read straight from
// src/osprey/packages/license-audit.json (the single source of truth for package
// provenance); the small `apps` list below covers the apps and examples that
// have no audit entry. No package facts are duplicated by hand here.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const REPO = "https://github.com/Nimblesite/osprey";
const NATIVE_REPO = "https://github.com/Nimblesite/osprey-native";
const NIMBLESITE = "NIMBLESITE PTY LTD, Australia";
const AUDIT = fileURLToPath(
  new URL("../../../../osprey/packages/license-audit.json", import.meta.url)
);

const PORTED_PACKAGES = [
  ["chromecast", "CPython CAST v2 sender (project-owned)", NIMBLESITE],
  ["einops", "einops", "Alex Rogozhnikov and the einops contributors"],
  ["express", "Express", "TJ Holowaychuk, Roman Shtylman, Douglas Christopher Wilson and the Express contributors"],
  ["faiss", "Faiss", "Meta Platforms, Inc. and the Faiss contributors"],
  ["fastapi", "FastAPI", "Sebastián Ramírez and the FastAPI contributors"],
  ["ferroui", "FerroUI", "Wiesław Šoltés and the FerroUI contributors"],
  ["gguf", "GGUF", "Georgi Gerganov and the ggml contributors"],
  ["flash_attn", "FlashAttention", "contributors of flash-attention (Dao-AILab)"],
  ["jinja2", "Jinja", "the Pallets team and the Jinja contributors"],
  ["math", "Mathlib", "Zhouhang Zhou, Bolton Bailey, James Arthur, Rémy Degenne, Adomas Baliuka, Gaëtan Serré, Chris Hughes, Joseph Myers and the Mathlib contributors"],
  ["micrograd", "micrograd", "Andrej Karpathy"],
  ["numpy", "NumPy", "contributors of NumPy"],
  ["pydantic_ai", "pydantic-ai", "Pydantic Services Inc. and the pydantic-ai contributors (Douwe Maan, David Sanchez, Aditya Vardhan, David Montague, Marcelo Trylesinski, Alex Hall, Samuel Colvin, and others)", "port", "https://github.com/pydantic/pydantic-ai/blob/v2.46.0/LICENSE"],
  ["re", "CPython re", "contributors of CPython, and the Unicode Consortium (derived tables)"],
  ["rouge_score", "rouge-score", "The Google Research Authors, and the NLTK contributors"],
  ["sacrebleu", "SacreBLEU", "contributors of SacreBLEU"],
  ["safetensors", "safetensors", "contributors of safetensors (Hugging Face)"],
  ["scipy", "SciPy (special functions)", "the SciPy developers; retained numerical kernels by Stephen L. Moshier (Cephes) and John Maddock (Boost)"],
  ["sklearn", "scikit-learn", "contributors of scikit-learn"],
  ["testing", "NumPy (closeness comparison)", "contributors of NumPy", "inspired by"],
  ["tiktoken", "tiktoken", "OpenAI and the tiktoken contributors, and the Unicode Consortium (derived tables)"],
  ["tokenizers", "tokenizers", "contributors of Hugging Face tokenizers, and the Unicode Consortium (derived tables)"],
  ["torch", "PyTorch", "contributors of PyTorch"],
  ["transformers", "Transformers", "contributors of Hugging Face Transformers"],
  ["xdsl", "xDSL", "contributors of xDSL"],
];

const ORIGINAL_PACKAGES = [
  ["signal_flow", "Osprey (signal-flow editor)"],
  ["graphics", "Osprey (typed scene library)"],
  ["fs", "Osprey (directory walking and paths)"],
  ["ir_lean", "Osprey (LLVM IR to Lean translator)"],
  ["issue_graph", "Osprey (GitHub issue graph generator)"],
  ["json", "Osprey (JSON codec)"],
  ["prop", "Osprey (property-based testing and shrinking)"],
  ["uitest", "Osprey (UI test library)"],
  ["vscode", "Osprey (VS Code editor SDK)"],
];

// Authors, display project names and relationships, verified from the
// repository's own records (src/osprey/packages/README.md, each package's NOTICE.md,
// src/osprey/examples/python/ports/NOTICE.md, and the audit's notice_attribution).
// Licences, links and audit status all come from license-audit.json.
const PACKAGES = {
  ...Object.fromEntries(
    ["flutter", "flutter_test", "go_router", "url_launcher", "window_size"].map((id) => [
      id,
      { project: id === "flutter" ? "Flutter" : id, name: `@osprey/${id}`, relationship: "port" },
    ])
  ),
  ...Object.fromEntries(
    PORTED_PACKAGES.map(([id, project, authors, relationship = "port", licenseUrl]) => [
      id,
      { project, authors, relationship, ...(licenseUrl ? { licenseUrl } : {}) },
    ])
  ),
  ...Object.fromEntries(
    ORIGINAL_PACKAGES.map(([id, project]) => [
      id,
      { project, authors: NIMBLESITE, relationship: "original" },
    ])
  ),
};

const packageLink = (id) => `${REPO}/tree/main/src/osprey/packages/${id}`;

function buildPackages(audit) {
  return Object.entries(audit.packages).map(([id, entry]) => {
    const info = PACKAGES[id];
    const upstream = entry.upstreams?.[0];
    const authors = info?.authors ?? upstream?.notice_attribution?.join(", ");
    if (!info || !authors) throw new Error(`credits.mjs: name the authors of src/osprey/packages/${id}`);
    const reference = entry.references?.[0];
    return {
      id,
      name: info.name ?? `@osprey/${id.replaceAll("_", "-")}`,
      project: info.project,
      projectUrl: reference?.repository ?? upstream?.repository ?? null,
      authors,
      license: entry.license,
      // Only a licence text we can point at gets a link: this column is the
      // Osprey package's licence, and must not read as the upstream's.
      licenseUrl: info.licenseUrl ?? upstream?.source ?? null,
      ospreyUrl: packageLink(id),
      relationship: info.relationship,
    };
  });
}

// Apps and examples that derive from outside work but have no license-audit
// entry. Facts come from the repository's README/NOTICE records or the named
// upstream project; see each item's `basis` for where the attribution lives.
const APPS = [
  ["Classifier", "micrograd demo notebook", "https://github.com/karpathy/micrograd", "Andrej Karpathy", "MIT", `${REPO}/tree/main/src/osprey/examples/python/ports/classifier`, "src/osprey/examples/python/ports/NOTICE.md"],
  ["Vector search", "FAISS flat-index tutorial", "https://github.com/facebookresearch/faiss", "Meta Platforms, Inc. and affiliates", "MIT", `${REPO}/tree/main/src/osprey/examples/python/ports/vector-search`, "src/osprey/examples/python/ports/NOTICE.md"],
  ["Text evaluation", "Google Research ROUGE application", "https://github.com/google-research/google-research/tree/master/rouge", "The Google Research Authors", "Apache-2.0", `${REPO}/tree/main/src/osprey/examples/python/ports/text-evaluation`, "src/osprey/examples/python/ports/NOTICE.md"],
  ["Painting", "GPUI painting example", "https://github.com/zed-industries/zed/tree/main/crates/gpui", "contributors of GPUI (Zed Industries)", "Apache-2.0", `${NATIVE_REPO}/tree/main/src/osprey/examples/gpui/painting`, "src/osprey/examples/gpui/painting/README.md"],
  ["GPUI host", "GPUI (gpui.rs)", "https://github.com/zed-industries/zed/tree/main/crates/gpui", "contributors of GPUI (Zed Industries)", "Apache-2.0", `${NATIVE_REPO}/tree/main/src/toolchain/hosts/gpui`, "src/toolchain/hosts/gpui/README.md", "binding"],
  ["GPT-2", "GPT-2 (124M)", "https://huggingface.co/openai-community/gpt2", "OpenAI", "MIT", `${REPO}/tree/main/src/osprey/examples/llms/gpt2`, "src/osprey/examples/llms/gpt2/README.md"],
  ["Mathlib port and Proof Workbench", "Lean 4 and Mathlib", "https://github.com/leanprover/lean4", "the Lean and Mathlib developers", "Apache-2.0", `${REPO}/tree/main/src/osprey/examples/proof`, "src/toolchain/website/src/docs/proofs/index.md"],
  ["Local coding model", "Qwen/Qwen3.8-27B", "https://huggingface.co/Qwen/Qwen3.8-27B", "contributors of Qwen3.8-27B", "Apache-2.0", `${REPO}/blob/main/docs/plans/targets/local-coding-model-and-agent.md`, "docs/plans/targets/local-coding-model-and-agent.md", "port (planned)"],
].map(([name, project, projectUrl, authors, license, ospreyUrl, basis, relationship = "port"]) => ({
  name,
  project,
  projectUrl,
  authors,
  license,
  licenseUrl: projectUrl,
  ospreyUrl,
  relationship,
  basis,
}));

export default function () {
  const audit = JSON.parse(readFileSync(AUDIT, "utf8"));
  const packages = buildPackages(audit);
  return {
    auditDate: audit.audit_date,
    ported: packages.filter((p) => p.relationship !== "original"),
    original: packages.filter((p) => p.relationship === "original"),
    apps: APPS,
  };
}
