#!/usr/bin/env python3
"""Summarize a tested build and package only independently generated examples."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from identity import current_build
from source import ROOT, write_archive

out = Path(os.getenv("BB_THREAD_STORAGE", ROOT / "target/checks")).resolve()
dist = ROOT / "dist"


def read(name):
    return json.loads((out / name).read_text())


def system(*args):
    return subprocess.check_output(args, text=True).strip()


def format_results(build, tests, bench):
    total = tests["totals"]
    pdf = read("offline/pdf.json")
    system_version = system("sw_vers", "-productVersion")
    cpu = system("sysctl", "-n", "machdep.cpu.brand_string")
    compiler = build["toolchain"].split(" (")[0]
    result = [
        f'测试环境为 {cpu}，macOS {system_version}，{compiler} 和 gpui-fast 0.1.24。',
        f'本次测试的构建标识为 `{build["buildId"]}`。',
        "",
        "| 交付检查 | 实测结果 |",
        "| --- | --- |",
        f'| 签名应用 | {build["bytes"]:,} 字节，共 {build["files"]} 个文件，距上限 {build["limit"]-build["bytes"]:,} 字节 |',
        f'| 主程序 | {build["executableBytes"]:,} 字节，{build["arch"]}，目标 macOS {build["minos"]} |',
        f'| 磁盘块分配 | {build["allocatedBytes"]:,} 字节，受文件系统影响 |',
    ]
    for group, label in (("product", "产品代码"), ("withTools", "含构建工具")):
        for metric, unit in (("sloc", "有效行"), ("bytes", "源码字节")):
            r = build[group][metric]
            result.append(f'| {label}的 Rust {unit} | {r["rust"]:,} / {r["total"]:,}，占 {r["percent"]:.3f}% |')
    result.extend([
        f'| 自动验收 | {total["passed"]} 项通过，{total["failed"]} 项失败，{total["skipped"]} 项跳过 |',
        f'| PDF 文件 | 导出样本 {len(pdf["pages"])} 页，分页测试 {pdf["paginationPages"]} 页 |',
    ])
    captions=read("frames/player/ink.json")
    result.append(f'| 同一画面中的字幕 | GPUI 鼠标点按切换。中文字形宽 {captions["Chinese"]["width"]} 像素，英文宽 {captions["English"]["width"]} 像素，关闭后字幕像素 {captions["Disabled"]["glyphPixels"]} |')
    menus = read("menu-inventory.json")
    reference = "本机菜单文本键" if menus["localReference"] else "已记录菜单键"
    routing = "、".join(f'{label} {count}' for label,count in menus["routes"].items())
    result.append(f'| {reference} | {menus["keys"]} 个，{routing}。仅核对标识和入口 |')
    actual = read("menus.json")
    for locale in ("简体中文", "English"):
        rows = actual[locale]
        if not rows or not all(row.get("matches") for row in rows):
            raise SystemExit(f"{locale} AppKit menu inspection failed")
        result.append(f'| AppKit 菜单树 · {locale} | {len(rows)} 个静态项，{sum(bool(row["binding"]) for row in rows)} 组快捷键，已核对组合键及修饰键 |')
    fallback = "appkit_perform_menu_action_registered_test_window" in read("lifecycle.json")
    target = "已显式绑定的测试窗口" if fallback else "系统所选的主窗口"
    result.append(f'| AppKit 菜单分发 | 二级标题动作发往{target}后撤销。每种语言切换 100 次状态，动作编号保持稳定 |')
    if "appkit_user_key_equivalents_replace_defaults_and_bind_unassigned_commands" in read("lifecycle.json"):
        result.append('| 系统快捷键 | 以独立进程覆盖两项英文菜单键，验证替换、新增、撤销及切换成中文后恢复默认值，未写入用户系统设置 |')
    if "appkit_nstextinputclient_marked_range_selection_candidate_rect_and_undo" in read("lifecycle.json"):
        result.append('| macOS 文本输入 | 对真实 GPUI 窗口调用 NSTextInputClient，验证中文组合、UTF-16 选区和 Emoji、候选框坐标、只读保护与合并撤销 |')
    if "appkit_paginated_pdf_print_panel_open_and_cancel" in read("lifecycle.json"):
        result.append('| 打印 | 验证系统页面设置和 PDF 打印面板能在文稿窗口打开并取消，检查回调和面板释放 |')
    pandoc = out / "pandoc-version.txt"
    if pandoc.exists() and not tests["suites"]["interaction"]["skipped"]:
        result.append(f'| 扩展转换 | {pandoc.read_text().splitlines()[0]} |')
    result.extend(["", f'签名主程序 SHA-256 为 `{build["sha256"]}`。', "",
                   "| 官方图片局部对照 | 样本数 | 指定边界完全吻合 | 最大偏差 |", "| --- | ---: | ---: | ---: |"])
    geometry = []
    for name, title in [("preferences", "文件偏好"), ("toolbar", "浮动工具栏"), ("outline", "大纲与正文"), ("code", "代码与语言框"), ("stats", "字数弹窗"),
                        ("tree", "文件树"), ("recent", "目录操作"), ("quick", "快速打开"), ("articles", "文档列表"), ("global", "全局搜索"), ("history", "系统历史版本"), ("context", "空文档与右键段落菜单"), ("toc", "正文目录"), ("find", "文稿查找栏"),("export","PDF 导出面板"),("markdown","Markdown 偏好"),("image","图像偏好"),("editing","编辑器偏好"),("latex","数学公式偏好"),("general","通用偏好"),("appearance","外观偏好"),("syntax","语法偏好"),("reload","重新载入提示"),("welcome","窄窗一级标题"),("md-export","Markdown 导出面板")]:
        data = read(f"comparison/{name}.json")
        errors = [max(r["delta"]) for r in data]
        exact = errors.count(0)
        worst = max(errors)
        result.append(f"| {title} | {len(data)} | {exact} | {worst:g} 点 |")
        geometry.append([title, len(data), exact, f"{worst:g} pt"])
    (out / "geometry.json").write_text(json.dumps(geometry, ensure_ascii=False))
    result.extend(["", "下表参照[官方主题图库](https://themes.typora.io/)，仅对照正文区域。单位为归一后的点。",
                   "", "| 主题 | 一级标题宽度差 | 二级标题宽度差 | 标题间距差 | 12 个指标中的最大差异 |", "| --- | ---: | ---: | ---: | ---: |"])
    typography = []
    for row in read("comparison/gallery.json"):
        differences = row["delta"]
        values = [differences[1], differences[8], differences[10], max(differences)]
        result.append(f'| {row["name"]} | ' + ' | '.join(f"{v:g}" for v in values) + ' |')
        typography.append([row["name"], *values])
    (out / "typography.json").write_text(json.dumps(typography, ensure_ascii=False))
    result.append("\nGitHub 主题的一级标题采用 [1.12](https://support.typora.io/What%27s-New-1.12/) 和 [1.13](https://support.typora.io/What%27s-New-1.13/) 两张 macOS 帮助截图中的分隔线间距。主题图库中的一级标题下边距更大，首段、引用与下个标题会一起偏移。上表保留了这项差异。")
    inline = []
    result.extend(["", "行内样本以相同短语的实际字形为准，分别检查行内代码和高亮文字的宽、高、距本行文字上边的距离。背景色采样取高亮区各 sRGB 通道中位数。WebP 压缩会影响颜色。", "",
                   "| 主题 | 行内代码最大偏差 | 高亮文字最大偏差 | 背景 RGB 最大通道差 |", "| --- | ---: | ---: | ---: |"])
    inline_samples = read("comparison/inline.json")
    if len(inline_samples)!=6:
        raise SystemExit("Expected six sets of inline samples")
    for row in inline_samples:
        d = row["delta"]
        if len(d)!=9:
            raise SystemExit("Missing inline samples")
        c, m, rgb = max(d[:3]), max(d[3:6]), max(d[6:])
        inline.append([row["name"], c, m, rgb])
        result.append(f'| {row["name"]} | {c:g} 点 | {m:g} 点 | {rgb:g} / 255 |')
    (out / "inline.json").write_text(json.dumps(inline, ensure_ascii=False))
    result.extend(["", "列表取相同的字号、列宽和二级标题起点，用不同的示例文案检查列表文字顶部、起点、编号和项目符号。官方图中 Pixyll 和 Whitey 的任务框在画面外，未计入对照。下表列出各部分的最大坐标偏差，单位为点。",
                   "", "| 主题 | 指标数 | 普通与嵌套列表 | 有序列表 | 任务列表 |", "| --- | ---: | ---: | ---: | ---: |"])
    lists = []
    for row in read("comparison/lists.json"):
        d = row["delta"]
        if len(d) != (15 if row["name"] in ("Whitey", "Pixyll") else 27):
            raise SystemExit("Missing list geometry")
        values = [max(d[:9]), max(d[9:15]), max(d[15:]) if len(d)>15 else None]
        values = [f"{v:g}" if v is not None else "不可见" for v in values]
        lists.append([row["name"],len(d), *values])
        result.append(f'| {row["name"]} | {len(d)} | ' + ' | '.join(values) + ' |')
    (out / "lists.json").write_text(json.dumps(lists, ensure_ascii=False))
    result.extend(["", "下表使用[历史主题样张](https://theme.typora.io/)，比较表格内三条分隔线或色带的起点、表头三列文字的边界。均为双倍分辨率，单位为点。不同版本的截图只作为局部参照。",
                   "", "| 主题 | 分隔线最大位置差 | 文字最大边界差 | 15 个指标中的完全吻合数 |", "| --- | ---: | ---: | ---: |"])
    tables = []
    for row in read("comparison/tables.json"):
        d = row["delta"]
        values = [max(d[:3]), max(d[3:]),d.count(0)]
        result.append(f'| {row["name"]} | ' + ' | '.join(f"{v:g}" for v in values) + ' |')
        tables.append([row["name"], *values])
    (out / "tables.json").write_text(json.dumps(tables, ensure_ascii=False))
    result.extend([
        "", f'性能测试使用 {bench["lines"]:,} 行、{bench["bytes"]:,} 字节的文稿，单位为毫秒。'
        f'首次解析 {bench["parse"]:.3f}，首次窗口与画面构建 {bench["first_frame"]:.3f}。', "",
        "| 操作 | 次数 | P50 | P95 |", "| --- | ---: | ---: | ---: |",
    ])
    times = []
    for name, title in (("edit", "编辑事务"), ("input", "正文输入"), ("move", "光标移动"),
                        ("source_input", "源码输入"), ("outline_input", "大纲展开时输入")):
        row = bench[name]
        result.append(f'| {title} | {row["samples"]} | {row["p50"]:.3f} | {row["p95"]:.3f} |')
        times.append({"name": title, "metrics": {"P50": row["p50"], "P95": row["p95"]}, "unit": bench["unit"]})
    (out / "performance.json").write_text(json.dumps(times, ensure_ascii=False))
    scale = read("scaling.json")
    result.extend(["", "不同结构文稿的压力测试。每组连续输入、移动各 9 次，表内为毫秒。", "",
                   "| 文稿 | 字节数 | 首次布局 | 输入 P50 | 输入最慢 | 移动 P50 | 移动最慢 |",
                   "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"])
    timings = []
    for key, title in (("table", "千行表格"), ("sparse", "百列稀疏表"), ("blank", "十万格空表"),
                       ("tables", "百张表格"), ("code", "1,400 行代码"), ("fences", "300 个代码块"),
                       ("long", "长段落"), ("rich", "密集行内标记")):
        row = scale[key]
        typing, motion = row["input"], row["move"]
        result.append(f'| {title} | {row["bytes"]:,} | {row["initial"]:.3f} | {typing["p50"]:.3f} | '
                      f'{typing["max"]:.3f} | {motion["p50"]:.3f} | {motion["max"]:.3f} |')
        timings.append({"name": title, "unit": "ms", "metrics": {"输入中位数": typing["p50"],
                       "输入最慢": typing["max"], "移动中位数": motion["p50"], "移动最慢": motion["max"]}})
    code = scale["code"]
    result.extend(["", f'长代码块采用异步着色。自打开至首次完成着色 {code["first_color"]:.3f} 毫秒，'
                   f'连续输入和移动操作结束后等待着色更新 {code["settle"]:.3f} 毫秒。'])
    (out / "scale-performance.json").write_text(json.dumps(timings, ensure_ascii=False))
    return "\n".join(result)


# Do not package reference images, system logs, file paths, user data or local
# experiments that happen to be in the output directory.
scenes = {
    "themes": "GitHub Gothic Newsprint Night Pixyll Whitey",
    "typography": "github gothic newsprint night pixyll whitey",
    "grids": "GitHub Gothic Newsprint Night Pixyll Whitey",
    "editor": "outline source focus replace more-menu insert-menu selection context-format title layout styles preview",
    "blocks": "lists notes loose strict", "special": "diagrams more latex latex-source manual-math suggest", "numbering": "label headings",
    "physics": "physics", "table": "edit grid resized print", "chrome": "general-prefs general-custom appearance-prefs font speed-menu appearance-more editor-prefs editor-change editor-lower image-prefs image-command image-folders syntax welcome reload reloaded md-export md-refs custom diagram markdown-prefs latex-prefs whitespace export-pdf blank context autofill toc find replace modes outline tools code stats tree locations recent quick articles global history history-source history-delete",
    "settings": "files editor image markdown export appearance general english settings-match configure export-add export-pdf export-html export-image export-word",
    "player": "initial captions tracks english off",
    "narrow": "side find more-menu insert-menu versions version-current missing",
}


def package(report, build):
    paths = ["tests.xml", "tests.json", "menu-inventory.json", "menus.json", "lifecycle.json", "ipic.json", "contacts.json", "bench.json", "geometry.json", "performance.json",
             "comparison/gallery.json", "typography.json", "comparison/inline.json", "inline.json", "comparison/lists.json", "lists.json", "comparison/tables.json", "tables.json", "comparison/preferences.json", "comparison/history.json", "comparison/context.json", "comparison/toc.json", "comparison/find.json", "comparison/export.json", "comparison/markdown.json", "comparison/image.json", "comparison/editing.json", "comparison/latex.json", "comparison/general.json", "comparison/appearance.json", "comparison/syntax.json", "comparison/reload.json", "comparison/welcome.json", "comparison/md-export.json", "comparison/toolbar.json", "comparison/outline.json", "comparison/code.json",
             "comparison/stats.json", "comparison/tree.json", "comparison/recent.json", "comparison/quick.json", "comparison/articles.json", "comparison/global.json", "scaling.json", "scale-performance.json",
             "offline/pdf.json", "offline/offline.json", "offline/test-pdf.pdf","offline/spread.pdf","offline/poster.png",
             "offline/pagination.pdf", "offline/metadata.pdf", "offline/metadata.html", "offline/test-image.png", "offline/test-image.jpg",
             "frames/player/ink.json", "offline/movie.html", "offline/test-html.html", "offline/test-plain.html"]
    for category, labels in scenes.items():
        for name in labels.split():
            paths.extend(f"frames/{category}/{name}.{ext}" for ext in ["png", "json"])
    with tempfile.TemporaryDirectory(dir=dist) as stage:
        folder = Path(stage).resolve()
        for path in paths:
            target = folder / path
            target.parent.mkdir(parents=True, exist_ok=True)
            if path == "offline/offline.json":
                target.write_text((out / path).read_text().replace(str(out) + "/", ""))
            else:
                target.write_bytes((out / path).read_bytes())
        cleaned = dict(build, bundle="Milktown 2.app")
        (folder / "verified.json").write_text(json.dumps(cleaned, indent=2, ensure_ascii=False))
        (folder / "验收报告.md").write_text(report)
        for name in ["功能对照", "菜单与快捷键","菜单核对"]:
            filename = f"{name}.md"
            (folder / filename).write_bytes((ROOT / "docs" / filename).read_bytes())
        write_archive(dist / "Milktown-2-checks.zip", [p for p in folder.rglob("*") if p.is_file()],
                      folder, Path("Milktown-2-checks"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--record", action="store_true", help="also write measurements to docs/验收报告.md")
    opts = parser.parse_args()
    build, tests, bench = read("verified.json"), read("tests.json"), read("bench.json")
    ids = [tests["buildId"], (out / "benchmark-id").read_text().strip(), (out / "frames/build-id").read_text().strip(),
           (out / "comparison/build-id").read_text().strip()]
    if any(tag != build["buildId"] for tag in ids):
        raise SystemExit("Mixed builds. Run test.sh, capture.sh, compare.sh and bench.sh for the current application.")
    if not current_build(build):
        raise SystemExit("The application does not match the verified executable.")
    if tests["totals"]["failed"] or bench["build"] != "release":
        raise SystemExit("Expected successful checks and a release benchmark.")
    doc = ROOT / "docs/验收报告.md"
    head, tail = doc.read_text().split("<!-- measured -->")
    suffix = tail.split("<!-- /measured -->")[1]
    report = head + "<!-- measured -->\n" + format_results(build, tests, bench) + "\n<!-- /measured -->" + suffix
    package(report, build)
    if opts.record:
        doc.write_text(report)
    (dist / doc.name).write_text(report.replace("(功能对照.md)", "(../docs/功能对照.md)"))


if __name__ == "__main__":
    main()

