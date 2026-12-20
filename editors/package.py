import argparse
import json
import re
import subprocess
import tempfile
from pathlib import Path
from xml.etree import ElementTree as xml
from zipfile import ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parent.parent
EXTENSION = ROOT / "editors/vscode"
LANGUAGES = {
    "pappaya-english": ("pap", "Pappaya English", {"say", "let", "scores", "divide"}),
    "pappaya": ("papx", "Pappaya Strict", {"main"}),
}
FILES = (
    "package.json",
    "README.md",
    "language-configuration-english.json",
    "language-configuration.json",
    "snippets-english.json",
    "snippets.json",
    "tasks.json",
    "syntaxes/pappaya-english.tmLanguage.json",
    "syntaxes/pappaya.tmLanguage.json",
    "syntaxes/README.md",
)


def defaults(body):
    values = {}

    def expand(match):
        index, value, reference = match.groups()
        if reference:
            return values[reference]
        if index in values:
            raise ValueError(f"Repeated snippet field {index}")
        values[index] = value
        return value

    program = re.sub(
        r"\$\{([1-9]\d*):([^{}$]+)\}|\$([1-9]\d*)", expand, "\n".join(body)
    )
    if "$" in program:
        raise ValueError(f"Unsupported snippet field in {program}")
    return program + "\n"


def check_snippets(suffix, snippets, expected):
    if (
        len(snippets) != len(expected)
        or {s["prefix"] for s in snippets.values()} != expected
    ):
        raise ValueError(f"Expected {sorted(expected)} for .{suffix}")
    for title, snippet in snippets.items():
        with tempfile.TemporaryDirectory() as folder:
            program = Path(folder) / f"example.{suffix}"
            program.write_text(defaults(snippet["body"]), encoding="utf-8")
            result = subprocess.run(
                ["pappaya", "check", program.name],
                cwd=folder,
                capture_output=True,
                check=False,
                timeout=30,
            )
            if result.returncode or result.stdout or result.stderr:
                raise ValueError(f"Snippet {title} failed: {result}")


def check_tasks(example):
    tasks = [
        {
            "label": f"Pappaya {verb}",
            "type": "process",
            "command": "pappaya",
            "args": [verb, "${file}"],
            "options": {"cwd": "${fileDirname}"},
            "problemMatcher": [],
        }
        for verb in ["check", "explain", "run", "build"]
    ]
    if example != {"version": "2.0.0", "tasks": tasks}:
        raise ValueError("Expected four manual Pappaya tasks for the current file")


def check_package(package, files):
    check_tasks(json.loads(files["tasks.json"]))
    if set(package["contributes"]) != {"languages", "grammars", "snippets"}:
        raise ValueError("Expected only language, grammar and snippet contributions")
    if {
        "main",
        "browser",
        "activationEvents",
        "extensionDependencies",
        "extensionPack",
        "scripts",
        "dependencies",
    } & package.keys():
        raise ValueError("The extension must stay declarative")
    for kind, entries in package["contributes"].items():
        key = "id" if kind == "languages" else "language"
        if sorted(item[key] for item in entries) != sorted(LANGUAGES):
            raise ValueError(f"Unexpected languages for {kind}")
        for entry in entries:
            language = entry[key]
            suffix, name, prefixes = LANGUAGES[language]
            path = entry["configuration" if kind == "languages" else "path"]
            content = json.loads(files[path.removeprefix("./")])
            if kind == "languages":
                if (
                    entry["extensions"] != ["." + suffix]
                    or entry["aliases"][0] != name
                    or suffix not in entry["aliases"]
                    or language not in entry["aliases"]
                    or "comments" in content
                ):
                    raise ValueError(f"Unexpected language settings for {name}")
            elif kind == "grammars":
                if (
                    content["name"] != name
                    or content["scopeName"] != entry["scopeName"]
                    or content["fileTypes"] != [suffix]
                ):
                    raise ValueError(f"Unexpected grammar for {name}")
            else:
                check_snippets(suffix, content, prefixes)


def manifest(package):
    root = xml.Element(
        "PackageManifest",
        Version="2.0.0",
        xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011",
    )
    meta = xml.SubElement(root, "Metadata")
    xml.SubElement(
        meta,
        "Identity",
        Id=package["name"],
        Publisher=package["publisher"],
        Version=package["version"],
        Language="en-US",
    )
    xml.SubElement(meta, "DisplayName").text = package["displayName"]
    xml.SubElement(meta, "Description").text = package["description"]
    xml.SubElement(meta, "Categories").text = ",".join(package["categories"])
    xml.SubElement(meta, "Tags").text = ",".join(package["keywords"])
    xml.SubElement(meta, "License").text = "extension/LICENSE.txt"
    props = xml.SubElement(meta, "Properties")
    xml.SubElement(
        props,
        "Property",
        Id="Microsoft.VisualStudio.Code.Engine",
        Value=package["engines"]["vscode"],
    )
    xml.SubElement(
        props, "Property", Id="Microsoft.VisualStudio.Code.ExecutesCode", Value="false"
    )
    xml.SubElement(
        xml.SubElement(root, "Installation"),
        "InstallationTarget",
        Id="Microsoft.VisualStudio.Code",
    )
    xml.SubElement(root, "Dependencies")
    assets = xml.SubElement(root, "Assets")
    for kind, path in [
        ("Code.Manifest", "package.json"),
        ("Services.Content.Details", "README.md"),
        ("Services.Content.License", "LICENSE.txt"),
    ]:
        xml.SubElement(
            assets,
            "Asset",
            Type="Microsoft.VisualStudio." + kind,
            Path="extension/" + path,
            Addressable="true",
        )
    return xml.tostring(root, encoding="utf-8", xml_declaration=True)


def content_types():
    root = xml.Element(
        "Types", xmlns="http://schemas.openxmlformats.org/package/2006/content-types"
    )
    for suffix, mime in [
        ("vsixmanifest", "text/xml"),
        ("json", "application/json"),
        ("md", "text/markdown"),
        ("txt", "text/plain"),
    ]:
        xml.SubElement(root, "Default", Extension=suffix, ContentType=mime)
    return xml.tostring(root, encoding="utf-8", xml_declaration=True)


def main():
    parser = argparse.ArgumentParser(
        description="Check the editor snippets and build a local VSIX."
    )
    parser.add_argument("output", type=Path)
    output = parser.parse_args().output
    files = {}
    for name in FILES:
        source = EXTENSION / name
        if source.resolve() != source:
            raise ValueError(f"Refusing to package a linked file: {name}")
        files[name] = source.read_bytes()
    package = json.loads(files["package.json"])
    check_package(package, files)
    for name in ("LICENSE", "NOTICE"):
        files[name + ".txt"] = (ROOT / name).read_bytes()
    metadata = manifest(package)
    with ZipFile(output, "x") as archive:
        archive.writestr(ZipInfo("extension.vsixmanifest"), metadata)
        archive.writestr(ZipInfo("[Content_Types].xml"), content_types())
        for name, data in files.items():
            archive.writestr(ZipInfo("extension/" + name), data)
    print(output)


if __name__ == "__main__":
    main()
