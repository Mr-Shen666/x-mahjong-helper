"""Prepare the pinned Prism ONNX asset and reuse the upstream Java feature encoder."""
from collections import defaultdict
import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
from urllib.request import urlopen
from zipfile import ZIP_DEFLATED, ZipFile

SOURCE = ("https://raw.githubusercontent.com/KoutaChan/Epsilon/"
          "6a3698f779072b7ee945fc19b1e21531db5517df/epsilon-prism/src/main/java/com/epsilon/prism/")
RELEASE = "https://github.com/KoutaChan/Epsilon/releases/download/epsilon-prism-v760/"
ASSETS = {
    "epsilon-prism-v760.zip": "d1c269fbbd4153ec4840fe3950cbd62fd14874bbdd263ebd377c7ae38cc48239",
    "epsilon-prism-1.0-SNAPSHOT-all.jar": "d2e67af6946631890db3b088feb48cc5bf85f0ca8d29c1f680cdb6986893a34b",
}
RUNTIME = Path("android/app/libs/epsilon-prism-v760-inputs.jar")
AI = Path("android/app/src/main/java/com/xmahjong/helper/ai")
ADAPTERS = [AI / name for name in ("PrismDecision.java", "PrismEncoder.java")]


def download(path, expected, address):
    # Optional local mirrors go through exactly the same verification as downloads.
    cache = os.environ.get("PRISM_ASSET_DIR")
    local = Path(cache) / path.name if cache else None
    stream = local.open("rb") if local and local.is_file() else urlopen(address, timeout=60)
    digest = hashlib.sha256()
    with stream, TemporaryDirectory(dir=path.parent) as staging:
        pending = Path(staging) / path.name
        with pending.open("wb") as output:
            while chunk := stream.read(1024 * 1024):
                digest.update(chunk)
                output.write(chunk)
        if digest.hexdigest() != expected:
            raise ValueError(f"SHA-256 mismatch for {path.name}")
        pending.replace(path)


def dependencies(*args):
    output = subprocess.check_output(
        ["jdeps", "--multi-release", "21", "-verbose:class", "-filter:none", *map(str, args)],
        text=True,
    )
    for line in output.splitlines():
        fields = line.split()
        if len(fields) >= 4 and fields[1] == "->":
            yield fields[0], fields[2], fields[3]


def android_compatibility_sources(directory):
    """Keep encoder results identical while using APIs available on Android 8."""
    writer = directory / "InputWriter.java"
    download(writer, "e082400b70643b87f2e26bd1211b1aa054e0cb0bfac8185bd83ca66d67751a2c",
             SOURCE + "input/InputWriter.java")
    source = writer.read_text(encoding="utf-8")
    # The writer owns private duplicate views. Move their positions before bulk writes.
    pattern = r"\b(bytes|floats|ints|target)\.put\(\s*([^,]+),\s*([^,]+),\s*([^,]+),\s*([^,;)]+)\);"
    source, count = re.subn(pattern, r"\1.position(\2).put(\3, \4, \5);", source)
    if count != 7:
        raise ValueError(f"Unexpected number of InputWriter bulk writes: {count}")
    writer.write_text(source, encoding="utf-8")

    unsigned = directory / "UnsignedBytes.java"
    download(unsigned, "163a8e21f2eb52bebbbf91b59b659df479c62b3c6ef123f09bc507427411514c",
             SOURCE + "codec/UnsignedBytes.java")
    source = unsigned.read_text(encoding="utf-8")
    for import_line in ("java.lang.invoke.MethodHandles", "java.lang.invoke.VarHandle", "java.nio.ByteOrder"):
        source = source.replace(f"import {import_line};\n", "")
    first = source.index("  private static final VarHandle")
    last = source.index("  private UnsignedBytes()")
    source = source[:first] + source[last:]
    first = source.index("    long above")
    last = source.index("      if ((values[index]")
    source = source[:first] + "    for (int index = 0; index < length; index++) {\n" + source[last:]
    unsigned.write_text(source.replace("return above == 0L;", "return true;"), encoding="utf-8")
    return writer, unsigned


def inputs_jar(source, temp_dir):
    classes = temp_dir / "classes"
    classes.mkdir()
    subprocess.run(
        ["javac", "--release", "17", "-cp", str(source), "-d", str(classes), *map(str, ADAPTERS)], check=True
    )
    pending = [target for _, target, origin in dependencies("-cp", source, classes) if origin == source.name]
    graph = defaultdict(set)
    for owner, target, origin in dependencies(source):
        if origin == source.name:
            graph[owner].add(target)
    selected = encoder_classes(graph, pending)

    compatibility = temp_dir / "compatibility"
    compatibility.mkdir()
    sources = android_compatibility_sources(temp_dir)
    subprocess.run(["javac", "--release", "17", "-cp", str(source), "-d", str(compatibility),
                    *map(str, sources)], check=True)

    resources = ("calculate/hand-shape-v4.bin",)
    RUNTIME.parent.mkdir(parents=True, exist_ok=True)
    with ZipFile(source) as upstream, ZipFile(RUNTIME, "w", compression=ZIP_DEFLATED) as runtime:
        for name in sorted(selected):
            entry = name.replace(".", "/") + ".class"
            replacement = compatibility / entry
            runtime.writestr(entry, replacement.read_bytes() if replacement.is_file() else upstream.read(entry))
        for entry in resources:
            runtime.writestr(entry, upstream.read(entry))


def encoder_classes(graph, roots):
    pending = list(roots)
    selected = set()
    while pending:
        name = pending.pop()
        if name in selected:
            continue
        if not name.startswith(("com.epsilon.", "com.google.gson.")):
            raise ValueError(f"Unexpected Android encoder dependency: {name}")
        selected.add(name)
        pending.extend(graph.get(name, ()))

    return selected


def main():
    with TemporaryDirectory(prefix="epsilon-prism-v760-") as directory:
        temp = Path(directory)
        archive, jar = (temp / name for name in ASSETS)
        for path in (archive, jar):
            download(path, ASSETS[path.name], RELEASE + path.name)
        # CI compares every action and score before and after Android compatibility changes.
        if reference := os.environ.get("PRISM_REFERENCE_JAR"):
            Path(reference).write_bytes(jar.read_bytes())
        schema = temp / "schema.json"
        with schema.open("w", encoding="utf-8") as output:
            subprocess.run(["java", "-cp", str(jar), "scripts/PrismSchema.java"], stdout=output, check=True)
        subprocess.run(
            [sys.executable, "scripts/prepare_prism_onnx.py", str(archive), str(schema)], check=True
        )
        inputs_jar(jar, temp)
        notices = Path("android/app/src/main/assets/licenses")
        notices.mkdir(parents=True, exist_ok=True)
        with ZipFile(archive) as weights, ZipFile(jar) as library:
            (notices / "epsilon-prism-v760-MIT.txt").write_bytes(weights.read("epsilon-prism-v760/LICENSE"))
            (notices / "epsilon-GPL-3.0.txt").write_bytes(library.read("META-INF/LICENSE"))
            (notices / "gson-Apache-2.0.txt").write_bytes(library.read("META-INF/LICENSES/gson/LICENSE"))
            (notices / "epsilon-shanten-LGPL-3.0.txt").write_bytes(
                library.read("META-INF/LICENSES/shanten-number/COPYING.LESSER"))


if __name__ == "__main__":
    main()
