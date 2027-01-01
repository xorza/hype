"""A tar in xz, which is not packed here, for the tests of extract: python3 -B scripts/extract.py > src/extract/test_data.hype"""

import base64
import io
import lzma
import tarfile

LARGE = bytes(at >> 3 & 0xFF for at in range(200_000))

out = io.BytesIO()
with tarfile.open(fileobj=out, mode="w", format=tarfile.PAX_FORMAT) as tar:
    for name, kind, mode, at, data, link in [
        ("d", tarfile.DIRTYPE, 0o755, 1, b"", ""),
        ("d/a", tarfile.REGTYPE, 0o644, 1_000_000_000, b"text", ""),
        ("d/run", tarfile.REGTYPE, 0o755, 1_000_000_001, b"#!", ""),
        ("e/f/large", tarfile.REGTYPE, 0o644, 1_000_000_002, LARGE, ""),
        ("none", tarfile.REGTYPE, 0o644, 1_000_000_003, b"", ""),
        ("same", tarfile.LNKTYPE, 0o644, 1_000_000_004, b"", "e/f/large"),
    ]:
        info = tarfile.TarInfo(name)
        info.type, info.mode, info.mtime, info.size, info.linkname = kind, mode, at, len(data), link
        tar.addfile(info, io.BytesIO(data))

packed = lzma.compress(out.getvalue(), lzma.FORMAT_XZ)
print("//! Written by `scripts/extract.py`.")
print("@when(test) module\n\nuse core.build.test\n")
print(f'pub comptime TAR_XZ = "{base64.b64encode(packed).decode()}"')
