#!/usr/bin/env python3
"""Combine actual Rust, app, and exported-file checks into JUnit results."""
import json
import os
import re
from pathlib import Path
import xml.etree.ElementTree as ET

out = Path(os.environ["BB_THREAD_STORAGE"])

def load(name):
    return json.loads((out / name).read_text())

suites = {}

def record(suite, name, result=True):
    cases = suites.setdefault(suite, {})
    if name in cases:
        raise ValueError(f"Duplicate test name {suite}/{name}")
    cases[name] = result

group = "rust"
for line in (out / "tests.log").read_text().splitlines():
    section = re.search(r"Running (?:unittests )?(?:src|tests)/(\w+)\.rs ", line)
    if section:
        group = section.group(1)
    match = re.match(r"test (\S+) \.\.\. (ok|FAILED|ignored)", line)
    if match:
        name = match[1].removeprefix(group + "::")
        record(group, name, {"ok": True, "FAILED": False, "ignored": None}[match[2]])
for group in ("lib","editor","files","interaction"):
    if group not in suites:
        raise ValueError("No checks recorded for " + group)

for name in ["pandoc_export_" + kind for kind in ("docx","epub","odt","tex","rtf","rst","markdown","wiki","textile","opml")] + ["pandoc_docx_reimport","pandoc_profile_pandoc","pandoc_profile_reveal","pandoc_profile_markdown","pandoc_toc_tex_wiki_html_gfm_native_duplicate_headings_and_code","pandoc_reference_link_and_footnote_placement_all_three_modes_webtex"]:
    if name not in suites["interaction"]:
        record("interaction", name, False if os.environ.get("MILKTOWN_PANDOC") else None)

for name, status in load("verified.json")["checks"].items():
    record("bundle", name, status)
for name, status in load("startup.json").items():
    record("startup", name, status)
inventory=load("menu-inventory.json")
record("menu", "menu_inventory_and_registered_targets", inventory["keys"] == sum(inventory["routes"].values()) == 301)
if os.environ.get("MILKTOWN_REFERENCE"):
    record("menu","local_version_and_menu_key_set", inventory["localReference"])
for item in load("ipic.json"):
    record("ipic_protocol", item)
for name, status in load("contacts.json").items():
    record("contact_picker", name, status)
for item in load("lifecycle.json"):
    record("lifecycle", item)
for item in load("offline/offline.json"):
    record("offline", item["name"], item["status"]=="passed")
pdf = load("offline/pdf.json")
record("pdf", "multiple_pages", len(pdf["pages"]) > 1)
record("pdf", "extractable_text", all(page["characters"] >= 25 for page in pdf["pages"]))
record("pdf", "bookmarks", pdf["outline"] > 0)
for name, passed in pdf["checks"].items():
    record("pdf", name, passed)
record("pdf", "page_thumbnails", all(page["imageBytes"] > 100 for page in pdf["pages"]))

root = ET.Element("testsuites", name="Milktown 2")
summary = {}
for group, cases in suites.items():
    failed = sum(result is False for result in cases.values())
    skipped = sum(result is None for result in cases.values())
    summary[group] = {"passed": len(cases)-failed-skipped,"failed": failed,"skipped": skipped}
    suite = ET.SubElement(root, "testsuite", name=group, tests=str(len(cases)), failures=str(failed), skipped=str(skipped), errors="0")
    for name,result in cases.items():
        case = ET.SubElement(suite, "testcase", name=name, classname=group)
        if result is False:
            ET.SubElement(case, "failure", message="Check failed")
        elif result is None:
            ET.SubElement(case, "skipped", message="Skipped or prerequisite unavailable")

totals = {metric: sum(value[metric] for value in summary.values()) for metric in ("passed", "failed", "skipped")}
root.attrib.update(tests=str(sum(totals.values())), failures=str(totals["failed"]), skipped=str(totals["skipped"]), errors="0")
ET.indent(root)
ET.ElementTree(root).write(out / "tests.xml", encoding="UTF-8", xml_declaration=True)
(out / "tests.json").write_text(json.dumps({"buildId":load("verified.json")["buildId"],"totals":totals,"suites":summary}, indent=2)+"\n")
print(f"{totals['passed']} passed, {totals['failed']} failed, {totals['skipped']} skipped. JUnit at {out / 'tests.xml'}")
if totals["failed"]:
    raise SystemExit(1)

