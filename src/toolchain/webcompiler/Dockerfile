# Build stage for the Osprey compiler (Rust: osprey) + the pure-C runtime
FROM rust:1-bookworm AS osprey-builder

# Build dependencies: gcc/make for the C runtime archives, OpenSSL for the HTTP runtime
RUN apt-get update && apt-get upgrade -y \
    && apt-get install -y --no-install-recommends \
    git \
    make \
    gcc \
    build-essential \
    libssl-dev \
    openssl \
    pkg-config \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/*

# Copy the C runtime build inputs first so Docker caches the C archives across
# Rust-only changes, then copy the Rust workspace.
COPY Makefile /workspace/
COPY scripts /workspace/scripts
COPY src/toolchain/compiler/runtime /workspace/src/toolchain/compiler/runtime
WORKDIR /workspace

# Build the C runtime archives (src/toolchain/compiler/lib/lib*_runtime.a)
RUN make _runtime

COPY src/toolchain/Cargo.toml src/toolchain/Cargo.lock /workspace/src/toolchain/
COPY src/toolchain/.rustfmt.toml src/toolchain/.clippy.toml /workspace/src/toolchain/
COPY src/toolchain/crates /workspace/src/toolchain/crates
COPY src/toolchain/tree-sitter-osprey /workspace/src/toolchain/tree-sitter-osprey
COPY src/toolchain/tree-sitter-osprey-ml /workspace/src/toolchain/tree-sitter-osprey-ml
COPY src/toolchain/benchmarks/proof/osprey-proof-coverage /workspace/src/toolchain/benchmarks/proof/osprey-proof-coverage
COPY src/toolchain/zed-extension /workspace/src/toolchain/zed-extension
# The compiler embeds this shared grammar in generated HTML documentation.
COPY src/toolchain/website/src/js/osprey-grammar.mjs /workspace/src/toolchain/website/src/js/osprey-grammar.mjs
# Hunt reports embed the same design tokens as the website.
COPY src/toolchain/website/src/css/variables.css /workspace/src/toolchain/website/src/css/variables.css

# Build the Rust compiler binary (release). The same `osprey` binary serves the
# language server over stdio (`osprey lsp`), so there is no separate LSP build.
# The release passes the tag's version and commit ([SWR-VERSION-BUILD-STAMPING]) so
# `/api` can prove which compiler the live playground runs.
# BuildKit cache mounts persist compiled dependencies across Fly.io deploys.
ARG OSPREY_VERSION=0.0.0-dev
ARG OSPREY_COMMIT=unknown
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/workspace/target \
    CARGO_TARGET_DIR=/workspace/target cargo build --release --manifest-path src/toolchain/Cargo.toml -p osprey-cli \
    && cp /workspace/target/release/osprey /usr/local/bin/osprey

# Runtime stage
FROM node:26-bookworm

# Install runtime dependencies including LLVM, compiler toolchain, and utilities.
# LLVM/clang MUST be >= 15: osprey-codegen emits the swappable-allocator
# declaration `@osp_alloc` with the `allockind(...)` / "alloc-family" allocator
# attributes (osprey-codegen builder.rs OSP_ALLOC_DECL, [MEM-BACKENDS]), which
# are an LLVM 15 feature. clang-14 rejects them with "expected top-level entity"
# and fails to compile every program. clang-16 is the newest in Debian bookworm.
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
    ca-certificates \
    wget \
    llvm-16 \
    llvm-16-dev \
    clang-16 \
    gcc \
    build-essential \
    libssl-dev \
    libssl3 \
    openssl \
    pkg-config \
    && apt-get clean \
    && rm -rf /var/lib/apt/lists/* \
    && update-alternatives --install /usr/bin/clang clang /usr/bin/clang-16 60

# Add LLVM16 tools to PATH so Osprey compiler can find them
ENV PATH="/usr/lib/llvm-16/bin:${PATH}"

# Create non-root user for security
RUN groupadd -g 1001 nodejs && \
    useradd -r -u 1001 -g nodejs osprey

# Create app directory
WORKDIR /app

# Copy the built Osprey compiler (Rust binary, installed under the `osprey`
# name the server spawns) from the build stage
COPY --from=osprey-builder /usr/local/bin/osprey /usr/local/bin/osprey

# Copy the C runtime archives osprey links at --run time (the HTTP archive is a
# superset containing the websocket + system objects). One pair per memory
# backend is required: unmanaged, `_gc` and `_arc` for both fiber and HTTP.
COPY --from=osprey-builder /workspace/src/toolchain/compiler/lib/libfiber_runtime*.a /usr/local/lib/
COPY --from=osprey-builder /workspace/src/toolchain/compiler/lib/libhttp_runtime*.a /usr/local/lib/

# Copy web compiler source
COPY src/toolchain/webcompiler/package*.json ./
RUN npm ci --only=production && npm cache clean --force

COPY src/toolchain/webcompiler/src ./src

# Create temp directory for compiler operations
RUN mkdir -p /tmp/osprey-temp && chown osprey:nodejs /tmp/osprey-temp

# Change ownership to non-root user
RUN chown -R osprey:nodejs /app

# Make sure the osprey binary is executable
RUN chmod +x /usr/local/bin/osprey

# Set environment variables
ENV DOCKER_ENV=true
ENV NODE_ENV=production
ENV PORT=3001

# Switch to non-root user
USER osprey

# Expose port
EXPOSE 3001

# Health check
HEALTHCHECK --interval=30s --timeout=10s --start-period=40s --retries=3 \
    CMD wget --no-verbose --tries=1 --spider http://localhost:3001/api || exit 1

# Start the server
CMD ["npm", "run", "server"]
