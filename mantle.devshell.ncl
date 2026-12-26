# Declarative zero-Nix developer shell for OnixResearch/aspen.
#
# Validated directly via `nickel typecheck mantle.devshell.ncl` and
# `nickel eval mantle.devshell.ncl` (zero `nix` binary invoked) and consumed by
# `scripts/mantle_shell.nu`.
let NonEmptyString =
  std.contract.from_predicate (fun s => std.is_string s && std.string.length s > 0)
in

let ToolSpec = {
  bin | NonEmptyString,
  description | NonEmptyString,
  store_name_prefixes | Array NonEmptyString,
  exclude_patterns | Array NonEmptyString | default = [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
  version_args | Array NonEmptyString | default = ["--version"],
}
in

let PkgConfigSpec = {
  package | NonEmptyString,
  pc_file | NonEmptyString,
  description | NonEmptyString,
  store_name_prefixes | Array NonEmptyString,
  required_suffix | String | default = "",
  exclude_patterns | Array NonEmptyString | default = [".drv", "-musl-", "-aarch64-"],
  subdir | NonEmptyString | default = "lib/pkgconfig",
}
in

let DevShell = {
  schema | std.contract.Equal "mantle.devshell.v1",
  repo | NonEmptyString,
  nix_invocations_allowed | std.contract.Equal 0,
  store_roots | Array NonEmptyString,
  required_tools | { _ : ToolSpec },
  optional_tools | { _ : ToolSpec },
  pkgconfig_deps | { _ : PkgConfigSpec },
  env_policy | {
    RUSTC_WRAPPER | String,
    RUSTC_WRAPPER_OPT_IN | NonEmptyString,
    CARGO_INCREMENTAL | std.contract.Equal "0",
    TMPDIR | NonEmptyString,
    OPENSSL_PKG_CONFIG_AUTO | Bool,
  },
  linker_policy | {
    linker | NonEmptyString,
    mold_flag | NonEmptyString,
  },
}
in

{
  schema = "mantle.devshell.v1",
  repo = "OnixResearch/aspen",
  nix_invocations_allowed = 0,
  store_roots = [
    "/mantle/store",
    "/nix/store",
  ],
  required_tools = {
    rustc = {
      bin = "rustc",
      description = "Rust nightly compiler matching rust-toolchain.toml",
      store_name_prefixes = ["rust-default-", "rustc-"],
    },
    cargo = {
      bin = "cargo",
      description = "Cargo workspace build driver",
      store_name_prefixes = ["rust-default-", "cargo-"],
    },
    clang = {
      bin = "clang",
      description = "Clang C/C++ compiler and linker driver (preferred wrapper for crt/glibc sysroot)",
      store_name_prefixes = ["clang-wrapper-", "clang-"],
    },
    mold = {
      bin = "mold",
      description = "Fast ELF linker used via -C link-arg=-fuse-ld=mold",
      store_name_prefixes = ["mold-unwrapped-wrapper-", "mold-"],
    },
    pkg-config = {
      bin = "pkg-config",
      description = "Native library discovery for system crates",
      store_name_prefixes = ["pkg-config-wrapper-", "pkg-config-"],
    },
    ar = {
      bin = "ar",
      description = "Static archive tool for Rust/C native dependencies",
      store_name_prefixes = ["binutils-wrapper-", "llvm-binutils-wrapper-", "binutils-"],
    },
    nu = {
      bin = "nu",
      description = "Nushell interpreter for pure-Nushell ratchets, benchmarks, and scripts",
      store_name_prefixes = ["nushell-"],
    },
    nickel = {
      bin = "nickel",
      description = "Nickel configuration evaluator and contract verifier",
      store_name_prefixes = ["nickel-1.", "nickel-lang-1.", "nickel-lang-"],
    },
    b3sum = {
      bin = "b3sum",
      description = "BLAKE3 hasher for evidence publication and benchmark digest binding",
      store_name_prefixes = ["b3sum-"],
    },
    jq = {
      bin = "jq",
      description = "JSON processor for manifests and policy checks",
      store_name_prefixes = ["jq-"],
    },
  },
  optional_tools = {
    rustfmt = {
      bin = "rustfmt",
      description = "Rust source formatter matching rustfmt.toml",
      store_name_prefixes = ["rust-default-", "rustfmt-"],
    },
    cargo-nextest = {
      bin = "cargo-nextest",
      description = "Fast Cargo test runner for CI profiles",
      store_name_prefixes = ["cargo-nextest-"],
    },
    cargo-watch = {
      bin = "cargo-watch",
      description = "Interactive Cargo file-watching loop",
      store_name_prefixes = ["cargo-watch-"],
    },
    rust-analyzer = {
      bin = "rust-analyzer",
      description = "Rust language server",
      store_name_prefixes = ["rust-analyzer-"],
    },
    steel = {
      bin = "steel",
      description = "Embedded Steel Scheme CLI used by molten scripts",
      store_name_prefixes = ["steel-"],
    },
    wasmtime = {
      bin = "wasmtime",
      description = "WebAssembly runtime CLI for WASM guest checks",
      store_name_prefixes = ["wasmtime-"],
    },
    quint = {
      bin = "quint",
      description = "Quint model checker for consensus fastpath specifications",
      store_name_prefixes = ["quint-cli-", "quint-"],
    },
    cargo-octet = {
      bin = "cargo-octet",
      description = "Pinned Octet architectural linter for workspace governance",
      store_name_prefixes = ["cargo-octet-"],
    },
  },
  pkgconfig_deps = {
    openssl-dev = {
      package = "openssl",
      pc_file = "openssl.pc",
      description = "OpenSSL development headers and pkg-config metadata",
      store_name_prefixes = ["openssl-3.", "openssl-"],
      required_suffix = "-dev",
      subdir = "lib/pkgconfig",
    },
    zlib-dev = {
      package = "zlib",
      pc_file = "zlib.pc",
      description = "zlib development headers and pkg-config metadata for native builds",
      store_name_prefixes = ["zlib-1.", "zlib-"],
      required_suffix = "-dev",
      exclude_patterns = [".drv", "-musl-", "-aarch64-", "zlib-ng-"],
      subdir = "lib/pkgconfig",
    },
  },
  env_policy = {
    RUSTC_WRAPPER = "",
    RUSTC_WRAPPER_OPT_IN = "mantle rust-cache cargo-accel",
    CARGO_INCREMENTAL = "0",
    TMPDIR = "/tmp",
    OPENSSL_PKG_CONFIG_AUTO = true,
  },
  linker_policy = {
    linker = "clang",
    mold_flag = "-fuse-ld=mold",
  },
} | DevShell
