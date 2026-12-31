#!/usr/bin/env python3
"""把 export-st 的 Editor 專案併成單一 .st（含 AT 位址），供 STruC++ 編譯驗證。

用法：assemble-editor-project.py <專案資料夾> <輸出 .st>
模擬 Editor 編譯時的組合方式；不是 Editor 本身的轉譯器。
"""
import json
import pathlib
import sys

project = pathlib.Path(sys.argv[1])
parts = []
for pattern in ("datatypes/*.dt", "pous/function-blocks/*.st", "pous/programs/*.st"):
    parts += [p.read_text(encoding="utf-8") for p in sorted(project.glob(pattern))]

resource = json.loads((project / "project.json").read_text(encoding="utf-8"))[
    "data"]["configuration"]["resource"]
lines = ["CONFIGURATION config0"]
for flag, keyword in ((None, "VAR_GLOBAL"), ("retain", "VAR_GLOBAL RETAIN")):
    group = [g for g in resource["globalVariables"] if g.get("flag") == flag]
    if not group:
        continue
    lines.append(f"  {keyword}")
    for g in group:
        initial = f" := {g['initialValue']}" if "initialValue" in g else ""
        lines.append(f"    {g['name']} AT {g['location']} : {g['type']['value']}{initial};")
    lines.append("  END_VAR")
lines.append("  RESOURCE res0 ON PLC")
for t in resource["tasks"]:
    lines.append(f"    TASK {t['name']}(INTERVAL := {t['interval']}, PRIORITY := {t['priority']});")
for i in resource["instances"]:
    lines.append(f"    PROGRAM {i['name']} WITH {i['task']} : {i['program']};")
lines += ["  END_RESOURCE", "END_CONFIGURATION"]
parts.append("\n".join(lines) + "\n")
pathlib.Path(sys.argv[2]).write_text("\n".join(parts), encoding="utf-8")
