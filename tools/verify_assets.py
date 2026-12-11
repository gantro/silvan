"""Check the complete bundled asset inventory and the pinned upstream font fixture."""
import argparse
import hashlib
from pathlib import Path
import tarfile

ROOT = Path(__file__).resolve().parents[1]
COSMIC_ARCHIVE = "be17b688510d934ce13f48a2beba700e11583e281e0fda99c22bb256a14eda73"
ASSETS = {
    "fonts/SilvanColorTile.ttf": "65d17920ec965a2b0d66b400d85a37a2f07d9fddeac945c30021a6dc04f18120",
    "fonts/NotoSans-LICENSE": "5ec4347054089def6904da61d04f0360968f9ef36634b1fe007a5b6ec2f7aa96",
    "fonts/NotoSansHebrew.ttf": "3d4fef85b449ade4d165de982969374fa30b2a5fe7bc679f5a3f5bfc047fb703",
    "fonts/InterVariable.ttf": "4989b125924991b90d05b2d16e0e388c48f7d5bb8b30539bbf9c755278d0ccaf",
    "fonts/Inter-LICENSE": "40dfe0003dcd0bbde5a51ef5df205076e0e2921bd3ba190dae4ef783d74f919b",
    "leaf.svg": "4f0f8553630962150cf22bb9ed3959f4a30a6c6bbbf4699c16ce754ae22bfcea",
}


SOURCE_FIXTURES = {
    "examples/vector_gallery/marker.svg": "5a4f85f6622b3e98fbce7c86ca0d8b99f1213f78b20f821c831e64264e8cdde4",
    "tests/downstream_assets/icon.svg": "2543fa1632a7aba8b1b9a038c6b0cabc013dee5aa2553b782a79aec0bc139bcf",
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def canonical(name, data):
    return data if name.endswith(".ttf") else data.replace(b"\r\n", b"\n")


def verify(root=ROOT, upstream=None):
    assets = root / "assets"
    names = {p.relative_to(assets).as_posix() for p in assets.rglob("*") if p.is_file()}
    if names != set(ASSETS) | {"README.md"}:
        raise ValueError(f"unreviewed or missing asset: {names ^ (set(ASSETS) | {'README.md'})}")
    for name, expected in ASSETS.items():
        if digest(canonical(name, (assets / name).read_bytes())) != expected:
            raise ValueError(f"asset checksum mismatch: {name}")
    fixtures = {p.relative_to(root).as_posix() for folder in ("examples", "tests", "crates")
                for p in (root / folder).rglob("*") if p.is_file() and p.suffix in {".ttf", ".svg"}}
    if fixtures != SOURCE_FIXTURES.keys():
        raise ValueError(f"unreviewed or missing source fixture: {fixtures ^ SOURCE_FIXTURES.keys()}")
    for name, expected in SOURCE_FIXTURES.items():
        if digest(canonical(name, (root / name).read_bytes())) != expected:
            raise ValueError(f"source fixture checksum mismatch: {name}")
    if upstream:
        if digest(upstream.read_bytes()) != COSMIC_ARCHIVE:
            raise ValueError("wrong cosmic-text 0.19.0 registry archive")
        with tarfile.open(upstream) as archive:
            for name in ASSETS:
                if name.startswith(("fonts/Inter", "fonts/NotoSans")):
                    if canonical(name, archive.extractfile("cosmic-text-0.19.0/" + name).read()) != canonical(name, (assets / name).read_bytes()):
                        raise ValueError(f"font fixture differs from upstream: {name}")
    license_text = (root / "LICENSE").read_text()
    for manifest in (root / "crates").glob("*/Cargo.toml"):
        if (manifest.parent / "LICENSE").read_text() != license_text:
            raise ValueError(f"license mismatch for {manifest.parent.name}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream", type=Path, help="cosmic-text-0.19.0.crate from the crates.io registry")
    verify(upstream=parser.parse_args().upstream)
    print("Verified all bundled assets, the OFL notice and crate MIT notices.")
