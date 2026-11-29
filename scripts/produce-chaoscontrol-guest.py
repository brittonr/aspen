#!/usr/bin/env python3
"""Measure and sign the runtime-only ChaosControl guest closure (molten.chaoscontrol-guest-closure.v1).

Writes into --out:
  bin/molten-guest-node          symlink to the guest node executable
  closure/store-paths.json       every runtime store path with its NAR BLAKE3 and size
  image/molten-guest.cpio        deterministic newc archive of that closure plus /molten/bin and
                                 /molten/closure.json, to concatenate after ChaosControl's init cpio
  manifest.json                  BLAKE3 refs of the three artifacts and the source NAR
  manifest.sig, signing-key.pub  raw ed25519 signature over manifest.json and its public key

The signing key is generated here and discarded: disposable experimental trust only.
"""
import argparse
import json
import os
from pathlib import Path
import stat
import subprocess
import tempfile

SCHEMA = "molten.chaoscontrol-guest-closure.v1"
PROFILE = "chaoscontrol-three-guest-raft-v1"
ENTRY_TEST = "fabric_consistency::raft::live_process::guest::chaoscontrol_guest_node"
SIGNING_PROFILE = "disposable-experimental-ed25519-v1"
NON_CLAIMS = ["production-trust", "operator-trust-root", "signing-key-custody", "guest-execution",
              "campaign-qualification", "snapshot-backed-replay"]
GUEST_BINARY = "/molten/bin/molten-guest-node"
GUEST_CLOSURE = "/molten/closure.json"
MAX_CLOSURE_PATHS = 4096
CHUNK = 1 << 20


def blake3_stream(feed):
    hasher = subprocess.Popen(["b3sum", "--no-names"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    total = feed(hasher.stdin)
    hasher.stdin.close()
    digest = hasher.stdout.read().decode().strip()
    if hasher.wait() != 0 or len(digest) != 64:
        raise RuntimeError("b3sum failed")
    return "blake3:" + digest, total


def copy_counted(source, sink):
    total = 0
    while chunk := source.read(CHUNK):
        sink.write(chunk)
        total += len(chunk)
    return total


def file_ref(path):
    with open(path, "rb") as source:
        return blake3_stream(lambda sink: copy_counted(source, sink))


def nar_ref(path):
    def feed(sink):
        dump = subprocess.Popen(["nix-store", "--dump", str(path)], stdout=subprocess.PIPE)
        total = copy_counted(dump.stdout, sink)
        if dump.wait() != 0:
            raise RuntimeError(f"nix-store --dump failed for {path}")
        return total
    return blake3_stream(feed)


def artifact(out, relative):
    digest, size = file_ref(out / relative)
    return {"path": relative, "blake3": digest, "bytes": size}


class Newc:
    """Deterministic SVR4 newc writer: fixed owner, mtime 1, sequential inodes."""

    def __init__(self, sink):
        self.sink = sink
        self.inode = 0
        self.offset = 0

    def write(self, data):
        self.sink.write(data)
        self.offset += len(data)

    def pad(self):
        self.write(b"\0" * (-self.offset % 4))

    def entry(self, name, mode, data=b"", nlink=1):
        self.inode += 1
        encoded = name.encode() + b"\0"
        fields = [self.inode, mode, 0, 0, nlink, 1, len(data), 0, 0, 0, 0, len(encoded), 0]
        self.write(b"070701" + b"".join(b"%08X" % value for value in fields))
        self.write(encoded)
        self.pad()
        self.write(data)
        self.pad()

    def tree(self, root):
        root = Path(root)
        for path in [root] + sorted(root.rglob("*"), key=lambda item: item.as_posix()):
            info = path.lstat()
            name = path.as_posix().lstrip("/")
            if stat.S_ISLNK(info.st_mode):
                self.entry(name, stat.S_IFLNK | 0o777, os.readlink(path).encode())
            elif stat.S_ISDIR(info.st_mode):
                self.entry(name, stat.S_IFDIR | 0o555, nlink=2)
            elif stat.S_ISREG(info.st_mode):
                mode = 0o555 if info.st_mode & stat.S_IXUSR else 0o444
                self.entry(name, stat.S_IFREG | mode, path.read_bytes())
            else:
                raise RuntimeError(f"unsupported closure member {path}")


def write_image(path, store_paths, node, closure_json):
    with open(path, "wb") as sink:
        archive = Newc(sink)
        for directory in ["nix", "nix/store", "molten", "molten/bin"]:
            archive.entry(directory, stat.S_IFDIR | 0o555, nlink=2)
        for store_path in store_paths:
            archive.tree(store_path)
        archive.entry(GUEST_BINARY.lstrip("/"), stat.S_IFLNK | 0o777, str(node).encode())
        archive.entry(GUEST_CLOSURE.lstrip("/"), stat.S_IFREG | 0o444, closure_json)
        archive.entry("TRAILER!!!", 0, nlink=1)
        archive.write(b"\0" * (-archive.offset % 512))


def sign(manifest_path, out):
    with tempfile.TemporaryDirectory() as scratch:
        key = Path(scratch) / "disposable-signing-key.pem"
        subprocess.run(["openssl", "genpkey", "-algorithm", "ed25519", "-out", str(key)], check=True)
        signature = subprocess.run(["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", str(key),
                                    "-in", str(manifest_path)], check=True, capture_output=True).stdout
        public = subprocess.run(["openssl", "pkey", "-in", str(key), "-pubout", "-outform", "DER"],
                                check=True, capture_output=True).stdout[-32:]
    if len(signature) != 64 or len(public) != 32:
        raise RuntimeError("unexpected ed25519 signature or key length")
    (out / "manifest.sig").write_text(signature.hex() + "\n")
    (out / "signing-key.pub").write_text(public.hex() + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--node", type=Path, required=True)
    parser.add_argument("--store-paths", type=Path, required=True)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--source-revision", required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    store_paths = sorted({line for line in args.store_paths.read_text().splitlines() if line})
    if not store_paths or len(store_paths) > MAX_CLOSURE_PATHS:
        raise RuntimeError("runtime closure is empty or exceeds its bound")
    if not any(args.node.resolve().is_relative_to(Path(path)) for path in store_paths):
        raise RuntimeError("guest node executable is outside its own runtime closure")
    out = args.out
    for directory in ["bin", "closure", "image"]:
        (out / directory).mkdir(parents=True)
    (out / "bin/molten-guest-node").symlink_to(args.node)
    measured = []
    for path in store_paths:
        digest, size = nar_ref(path)
        measured.append({"path": path, "nar_blake3": digest, "nar_bytes": size})
    closure_json = (json.dumps({"schema": SCHEMA + "/store-paths", "paths": measured}, sort_keys=True,
                               separators=(",", ":")) + "\n").encode()
    (out / "closure/store-paths.json").write_bytes(closure_json)
    write_image(out / "image/molten-guest.cpio", store_paths, args.node, closure_json)
    source_ref, _source_bytes = nar_ref(args.source)
    manifest = {
        "schema": SCHEMA,
        "profile": PROFILE,
        "vcpus_per_guest": 1,
        "source_revision": args.source_revision,
        "source_ref": source_ref,
        "entry_test": ENTRY_TEST,
        "binary": artifact(out, "bin/molten-guest-node"),
        "image": artifact(out, "image/molten-guest.cpio"),
        "closure": artifact(out, "closure/store-paths.json"),
        "closure_paths": len(store_paths),
        "signing_profile": SIGNING_PROFILE,
        "non_claims": NON_CLAIMS,
    }
    manifest_path = out / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, sort_keys=True, separators=(",", ":")) + "\n")
    sign(manifest_path, out)
    for name in ["bin/molten-guest-node", "image/molten-guest.cpio", "closure/store-paths.json", "manifest.json"]:
        print(f"{name}: {(out / name).stat().st_size} bytes")
    print(f"runtime closure: {len(store_paths)} paths, {sum(item['nar_bytes'] for item in measured)} NAR bytes")


if __name__ == "__main__":
    main()
