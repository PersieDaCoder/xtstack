import json
import subprocess

meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"]))
rows = sorted(
    (p["name"], p["version"], p["license"] or "see repository", p["repository"] or "")
    for p in meta["packages"]
    if p["source"]
)
print("# Third-party software")
print()
print("Fonts: Host Grotesk, Martian Mono and Saira, SIL Open Font License 1.1 (see the OFL files).")
print()
print("Rune (https://github.com/anomalyco/rune), MIT License, Copyright (c) 2026 Anomaly.")
print()
print("| Crate | Version | License | Source |")
print("|---|---|---|---|")
for row in rows:
    print("| " + " | ".join(row) + " |")
