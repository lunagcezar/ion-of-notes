"""Validate the portable project's skill set with Python 3.9+. No writes."""

import argparse
import re
import sys
from pathlib import Path


def check(root: Path) -> list[str]:
    errors = []
    entries = sorted(root.glob("*/SKILL.md"))
    if not entries:
        return [f"{root}: no skills found"]
    for entry in entries:
        name = entry.parent.name
        text = entry.read_text(encoding="utf-8")
        header = re.match(r"---\n(.*?)\n---\n", text, re.S)
        if not header or not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", name):
            errors.append(f"{name}: invalid header or directory name")
            continue
        fields = header.group(1).splitlines()
        if f"name: {name}" not in fields or not any(
            re.match(r"description:\s+\S", line) for line in fields
        ):
            errors.append(f"{name}: expected matching name and inline description")
        for doc in entry.parent.rglob("*.md"):
            for link in re.findall(r"\]\(([^()\s]+)\)", doc.read_text(encoding="utf-8")):
                if re.match(r"[a-z]+:", link, re.I):
                    continue
                path, _, anchor = link.partition("#")
                target = (doc.parent / path).resolve() if path else doc.resolve()
                if not target.is_relative_to(root) or not target.is_file():
                    errors.append(f"{doc.name} ({name}): missing or nonportable {link}")
                elif anchor and target.suffix == ".md":
                    headings = re.findall(r"^#+ (.+)$", target.read_text(encoding="utf-8"), re.M)
                    slugs = {re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-") for h in headings}
                    if anchor not in slugs:
                        errors.append(f"{name}: unresolved heading {link}")
    return errors


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, nargs="?", default=Path(__file__).resolve().parents[2])
    problems = check(parser.parse_args().root.resolve())
    if problems:
        sys.exit("\n".join(problems))
    print("Skill names, descriptions and local references passed.")
