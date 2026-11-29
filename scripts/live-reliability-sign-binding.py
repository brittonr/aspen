#!/usr/bin/env python3
"""Disposable source trust for the OnixOS live-reliability campaign.

Runs inside a Nix build. Generates an Ed25519 signing key, signs the Nix path-info fingerprint of
the exact binding output (as a guest store registers it), and writes:

  cache/            a file:// binary-cache view with only that narinfo and its `Sig`, which a guest
                    imports with `nix store copy-sigs`;
  source-gate-trust.json
                    the `molten-node-source-trust-v1` selection naming the verifier, the output,
                    the public key and the binding, policy and profile refs;
  public-key, binding-ref.

The secret key exists only in this process and is never written. The trust is disposable,
single-campaign and experimental; it is not production or release trust.
"""
import argparse
import base64
import hashlib
import json
import pathlib
import subprocess

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat

KEY_NAME = "molten-live-reliability-disposable-1"
NIX32 = "0123456789abcdfghijklmnpqrsvwxyz"


def nix32(digest: bytes) -> str:
    length = (len(digest) * 8 - 1) // 5 + 1
    out = []
    for n in range(length - 1, -1, -1):
        bit = n * 5
        index, shift = divmod(bit, 8)
        value = digest[index] >> shift
        if index + 1 < len(digest):
            value |= digest[index + 1] << (8 - shift)
        out.append(NIX32[value & 0x1F])
    return "".join(out)


def nix32_decode(text: str) -> bytes:
    digest = bytearray(32)
    for n, char in enumerate(reversed(text)):
        value = NIX32.index(char)
        bit = n * 5
        index, shift = divmod(bit, 8)
        digest[index] |= (value << shift) & 0xFF
        if index + 1 < 32:
            digest[index + 1] |= value >> (8 - shift)
    return bytes(digest)


def sha256_digest(nar_hash: str) -> bytes:
    """Accept the SRI, base-16 and nix32 spellings Nix uses for a path's NAR hash."""
    if nar_hash.startswith("sha256-"):
        return base64.b64decode(nar_hash[len("sha256-"):])
    body = nar_hash.removeprefix("sha256:")
    if len(body) == 64:
        return bytes.fromhex(body)
    if len(body) == 52:
        digest = nix32_decode(body)
        if nix32(digest) != body:
            raise SystemExit(f"non-canonical nix32 NAR hash {nar_hash}")
        return digest
    raise SystemExit(f"unsupported NAR hash spelling {nar_hash}")


def b3(path: pathlib.Path, b3sum: str) -> str:
    return "blake3:" + subprocess.check_output([b3sum, "--no-names", str(path)], text=True).strip()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--attrs", required=True, type=pathlib.Path)
    parser.add_argument("--binding", required=True)
    parser.add_argument("--nix", required=True)
    parser.add_argument("--b3sum", required=True)
    parser.add_argument("--out", required=True, type=pathlib.Path)
    args = parser.parse_args()

    closure = json.loads(args.attrs.read_text())["closure"]
    info = next(entry for entry in closure if entry["path"] == args.binding)
    nar_hash = "sha256:" + nix32(sha256_digest(info["narHash"]))
    references = sorted(info["references"])
    fingerprint = f"1;{info['path']};{nar_hash};{info['narSize']};{','.join(references)}".encode()

    key = Ed25519PrivateKey.generate()
    signature = key.sign(fingerprint)
    public = key.public_key()
    public.verify(signature, fingerprint)
    public_key = f"{KEY_NAME}:" + base64.b64encode(public.public_bytes(Encoding.Raw, PublicFormat.Raw)).decode()
    sig = f"{KEY_NAME}:" + base64.b64encode(signature).decode()
    del key

    cache = args.out / "cache"
    cache.mkdir(parents=True)
    (cache / "nix-cache-info").write_text("StoreDir: /nix/store\nWantMassQuery: 0\nPriority: 90\n")
    hash_part = pathlib.Path(info["path"]).name.split("-", 1)[0]
    narinfo = [
        f"StorePath: {info['path']}",
        f"URL: nar/{hash_part}.nar",
        "Compression: none",
        f"NarHash: {nar_hash}",
        f"NarSize: {info['narSize']}",
        "References: " + " ".join(pathlib.Path(ref).name for ref in references),
        f"Sig: {sig}",
    ]
    (cache / f"{hash_part}.narinfo").write_text("\n".join(narinfo) + "\n")

    binding = pathlib.Path(args.binding)
    binding_ref = b3(binding / "binding.json", args.b3sum)
    trust = {
        "schema": "molten-node-source-trust-v1",
        "nix": args.nix,
        "output": args.binding,
        "public_key": public_key,
        "selection": {
            "binding_ref": binding_ref,
            "policy_ref": b3(binding / "policy", args.b3sum),
            "profile_ref": b3(binding / "profile", args.b3sum),
        },
    }
    (args.out / "source-gate-trust.json").write_text(json.dumps(trust, separators=(",", ":")) + "\n")
    (args.out / "public-key").write_text(public_key + "\n")
    (args.out / "binding-ref").write_text(binding_ref)
    digest = hashlib.sha256(fingerprint).hexdigest()
    (args.out / "fingerprint-sha256").write_text(digest + "\n")


if __name__ == "__main__":
    main()
