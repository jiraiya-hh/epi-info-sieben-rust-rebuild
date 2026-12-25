"""Puts the parts into one APK. Android wants resources.arsc stored unpacked, on a 4-byte boundary."""
import pathlib
import sys
import zipfile

base, dex, tree, out = sys.argv[1:]
with zipfile.ZipFile(base) as old, zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as new:
    for name in old.namelist():
        info = zipfile.ZipInfo(name)
        info.compress_type = zipfile.ZIP_DEFLATED
        if name == "resources.arsc":
            info.compress_type = zipfile.ZIP_STORED
            start = new.fp.tell() + 30 + len(name)
            pad = -(start + 4) % 4
            # An unknown extra field: two bytes of id, two of size, then the padding.
            info.extra = b"\x35\xd9" + pad.to_bytes(2, "little") + bytes(pad)
        new.writestr(info, old.read(name))
    new.write(dex, "classes.dex")
    for file in sorted(p for p in pathlib.Path(tree).rglob("*") if p.is_file()):
        new.write(file, file.relative_to(tree).as_posix())
