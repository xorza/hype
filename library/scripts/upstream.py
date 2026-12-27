#!/usr/bin/env python3
"""Lists what the newest release upstream changed in each file that a package here is translated of.

A translated file names its sources, a line for each: `//! Go <commit>: <path>`. Whoever has carried a change over, or
has read it and found that it does not matter, puts the newer commit in the line.
"""

import json
import os
import pathlib
import re
import sys
import urllib.request

LIBRARY = pathlib.Path(__file__).resolve().parent.parent
SOURCE = re.compile(r"^//! (\w+) ([0-9a-f]{40}): (\S+)$", re.MULTILINE)
REPOSITORIES = {
    "Go": "golang/go",
    "rustls": "rustls/rustls",
    "webpki": "rustls/webpki",
    "pki_types": "rustls/pki-types",
    "platform_verifier": "rustls/rustls-platform-verifier",
    "native_certs": "rustls/rustls-native-certs",
    "openssl_probe": "rustls/openssl-probe",
}


def asked(address):
    request = urllib.request.Request(address)
    token = os.environ.get("GITHUB_TOKEN")
    if token and address.startswith("https://api.github.com/"):
        request.add_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(request, timeout=60) as answer:
        return answer.read().decode()


def tree(source, commit):
    """Each file of the source at a commit or a tag, with the hash of what it holds."""
    given = json.loads(asked(f"https://api.github.com/repos/{REPOSITORIES[source]}/git/trees/{commit}?recursive=1"))
    assert not given["truncated"], source
    return {file["path"]: file["sha"] for file in given["tree"]}


def newest_release(source):
    if source == "Go":
        return asked("https://go.dev/VERSION?m=text").split("\n")[0]
    return json.loads(asked(f"https://api.github.com/repos/{REPOSITORIES[source]}/releases/latest"))["tag_name"]


def main():
    trees, newest = {}, {}

    def at(source, commit):
        key = (source, commit)
        if key not in trees:
            trees[key] = tree(source, commit)
        return trees[key]

    changed = named = 0
    for file in sorted(LIBRARY.rglob("*.hype")):
        for source, commit, path in SOURCE.findall(file.read_text()):
            named += 1
            assert path in at(source, commit), f"{file}: {source} has no {path} at {commit}"
            if source not in newest:
                newest[source] = newest_release(source)
            if at(source, newest[source]).get(path) != at(source, commit)[path]:
                changed += 1
                history = f"https://github.com/{REPOSITORIES[source]}/commits/{newest[source]}/{path}"
                print(f"{file.relative_to(LIBRARY)}: {path} changed since {commit[:12]}: {history}")
    print(f"{named} sources, {changed} changed")
    assert named
    sys.exit(changed != 0)


if __name__ == "__main__":
    main()
