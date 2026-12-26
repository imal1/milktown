#!/bin/bash
# Capture only our own offscreen GPUI surfaces, never the desktop.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-7}"
export CARGO_TARGET_DIR="$PWD/target"
export MILKTOWN_RESOURCES="$PWD/dist/Milktown 2.app/Contents/Resources"
export MILKTOWN_TEST_CLIPBOARD=isolated
if [[ ! -d "$MILKTOWN_RESOURCES" ]]; then
    bash scripts/build.sh
fi
identity="$(python3 tools/identity.py check)"
cargo build --locked --example capture
capture="$CARGO_TARGET_DIR/aarch64-apple-darwin/debug/examples/capture"
scratch="$(mktemp -d "$PWD/target/capture.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT
export MILKTOWN_HOME="$scratch/home"
out="${BB_THREAD_STORAGE:-$CARGO_TARGET_DIR/checks}/frames"
mkdir -p "$out"
export MILKTOWN_SIZE=1000x780
# Mark frames as current only when every capture succeeded.
rm -f "$out/build-id"
"$capture" "$out/themes" fixtures/writing.md save:GitHub theme:Gothic save:Gothic theme:Newsprint save:Newsprint theme:Night save:Night theme:Pixyll save:Pixyll theme:Whitey save:Whitey
MILKTOWN_SIZE=1064x688 MILKTOWN_SIDEBAR=240 MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/typography" fixtures/type.md set:locale:English outline readonly save:github theme:Gothic save:gothic theme:Pixyll save:pixyll theme:Night save:night theme:Whitey save:whitey theme:Newsprint save:newsprint
for pair in Gothic:749 Night:654 Pixyll:650 Newsprint:556 GitHub:749 Whitey:749; do
  key="${pair%:*}"
  width="${pair#*:}"
  MILKTOWN_SIZE="${width}x700" MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/grids" fixtures/table.md set:locale:English readonly "theme:$key" "save:$key"
done
"$capture" "$out/editor" fixtures/writing.md outline save:outline source save:source source focus save:focus focus replace save:replace
"$capture" "$out/blocks" fixtures/blocks.md save:lists bottom-doc save:notes
MILKTOWN_SIZE=825x837 MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/blocks" fixtures/continuation.md readonly save:loose set:strict:true save:strict
MILKTOWN_SIZE=691x513 MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/chrome" blank set:locale:English set:wordCount:true set:unit:Characters mouse:593,13 save:blank context:101,83 mouse:156,205 wait:250 mouse:329,205 save:context mouse:156,291 wait:320 mouse:325,290 save:autofill
{
    printf '#### Actions\n\n'
    for action in Read Mark Copy Edit Type Move Join; do
        for noun in word line item text note link name date; do
            printf -- '- %s this %s\n' "$action" "$noun"
        done
    done
} >"$scratch/Quick Start.md"
MILKTOWN_SIZE=884x569 MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/chrome" "$scratch/Quick Start.md" set:locale:English set:wordCount:true find words regex 'type:\w{4}' scroll:36.5 save:find mode-replace save:replace find-mode save:modes
MILKTOWN_SIZE=589x690 MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/chrome" fixtures/contents.md set:locale:English readonly scroll:38 save:toc
MILKTOWN_SIZE=1218x776 "$capture" "$out/chrome" history-sample set:locale:English history save:history history-source save:history-source history-delete save:history-delete
MILKTOWN_SIZE=380x350 "$capture" "$out/narrow" history-sample history save:versions history-toggle save:version-current
"$capture" "$out/editor" fixtures/writing.md goto:5 devtools wait:850 save:layout inspect-styles save:styles inspect-rule 'type:#write h1 {font-size:44px;color:#3377ae}' accept wait:950 save:preview
"$capture" "$out/editor" fixtures/writing.md select:19..52 context:205,159 save:selection mouse:278,390 wait:300 save:context-format escape escape mouse:504,20 title-options save:title
MILKTOWN_SIZE=380x350 "$capture" "$out/narrow" fixtures/missing-folder/file.md save:missing
"$capture" "$out/editor" fixtures/writing.md mouse:711,120 more-menu save:more-menu mouse:752,138 wait:300 save:insert-menu
MILKTOWN_SIZE=380x350 "$capture" "$out/narrow" fixtures/writing.md mouse:333,144 more-menu save:more-menu mouse:266,52 wait:300 save:insert-menu
"$capture" "$out/special" fixtures/latex.md set:latexDelimiters:true wait:2200 save:latex source save:latex-source source set:mathPreview:false goto:25 escape wait:1350 save:manual-math escape bottom-doc set:emojiComplete:false type::smil escape save:suggest
"$capture" "$out/special" fixtures/special.md wait:2500 save:diagrams bottom-doc wait:1200 save:more
"$capture" "$out/numbering" fixtures/math.md set:mathNumber:All wait:2000 save:label
mkdir -p "$MILKTOWN_HOME/Themes"
cp fixtures/Numbering.css "$MILKTOWN_HOME/Themes/"
MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/numbering" fixtures/headings.md theme:Numbering outline wait:800 goto:9 scroll:-1000 save:headings
rm "$MILKTOWN_HOME/Themes/Numbering.css"
# Use a silent locally generated clip. Dispatch mouse events through GPUI,
# keeping the video paused while the subtitle selection changes.
mkdir -p "$scratch/movie"
cp -R fixtures/captions.md fixtures/subtitles "$scratch/movie"
xcrun swiftc tools/test_clip.swift -o "$scratch/test_clip"
xcrun swiftc tools/caption_check.swift -o "$scratch/captions"
"$scratch/test_clip" "$scratch/movie/sample.mp4"
MILKTOWN_SIZE=840x745 "$capture" "$out/player" "$scratch/movie/captions.md" bottom-doc scroll:-1000 save:initial click:420,256 wait:700 click:120,453 save:captions click:660,454 save:tracks click:726,532 save:english click:660,454 click:725,470 save:off
"$scratch/captions" "$out/player" >"$out/player/ink.json"
"$capture" "$out/physics" fixtures/physics.md set:physics:true set:mathNumber:All wait:2000 save:physics
offset="$(python3 -c 'print(open("fixtures/writing.md","rb").read().index(b"06:30")+2)')"
"$capture" "$out/table" fixtures/writing.md goto:"$offset" save:edit resize-table save:grid cell-grid:4,4 save:resized theme:Newsprint save:print
MILKTOWN_SIZE=1141x710 "$capture" "$out/chrome" fixtures/toolbar.md set:locale:English goto:10 scroll:39 wait:950 save:tools
MILKTOWN_SIZE=1029x628 MILKTOWN_SIDEBAR=326 MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/chrome" fixtures/structure.md set:locale:English outline goto:21 readonly scroll:33 wait:950 save:outline
MILKTOWN_SIZE=718x331 MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/chrome" fixtures/code.md set:locale:English goto:18 scroll:-70 language end wait:950 save:code
python3 - "$scratch/stats.md" <<'PY'
from pathlib import Path
import sys
lead = "summer leaves drift gently past the quiet river"
tokens = ["violet", "stones", "maples", "garden"] * 60 + ["river", "quiet", "grass", "shade", "birds"] * 91
rows = [" ".join(tokens[i*len(tokens)//103:(i+1)*len(tokens)//103]) for i in range(103)]
text = "\n".join([lead, *rows])
assert len(lead) == 47 and len(text) == 4457 and len(text.split()) == 703
Path(sys.argv[1]).write_text(text)
PY
"$capture" "$out/chrome" "$scratch/stats.md" set:locale:English set:speed:400 select:0..47 statistics save:stats
python3 - "$scratch" "$MILKTOWN_HOME" <<'PY'
import sys,json
from pathlib import Path
scratch,home=(Path(p).resolve() for p in sys.argv[1:])
tree=scratch/"typewiki"
for name in ("_drafts","_layouts","_posts","_site","assets","media","zh-Hans"):
    folder=tree/name
    folder.mkdir(parents=True,exist_ok=True)
    if name!="_layouts":
        (folder/"intro.md").write_text("# Leaves\n\nA day by the river.\n")
(tree/"CNAME").touch()
(tree/"README.md").write_text("# typewiki\n\nHome\n")
home.mkdir(exist_ok=True,parents=True)
recent=[tree/"_posts",scratch/"lunr.js-2.3.5",tree]
recent[1].mkdir(exist_ok=True)
(home/"Recent.json").write_text(json.dumps(list(map(str,recent))))
PY
MILKTOWN_SIZE=960x443 MILKTOWN_SIDEBAR=262 MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/chrome" "$scratch/typewiki" set:treeFiles:All set:locale:English mouse:195,58 save:tree locations save:locations
python3 - "$scratch" "$MILKTOWN_HOME" <<'PY'
import sys,json
from pathlib import Path
scratch,home=(Path(p).resolve() for p in sys.argv[1:])
docs=scratch/"Docs"
docs.mkdir(exist_ok=True)
(home/"Recent.json").write_text(json.dumps([str(docs),str(scratch/"typewiki")]))
PY
MILKTOWN_SIZE=960x443 MILKTOWN_SIDEBAR=304 MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/chrome" "$scratch/typewiki" set:treeFiles:All set:locale:English set:sort:Created set:reverse:true mouse:195,58 locations mouse:128,404 mouse:267,404 save:recent
python3 - "$scratch" "$MILKTOWN_HOME" <<'PY'
import sys,json
from pathlib import Path
base,home=(Path(p).resolve() for p in sys.argv[1:])
recent=["Sites/papers/_posts/2016-09-26-Typora on Linux.md",
        "Workspace/Notes/Use Images in Typora.md",
        "Library/Notes/Use Typora from the Terminal.md",
        "Library/Notes/Use Images in Typora.md"]
for name in [*recent,"Sites/papers/_posts/2016-06-26-Use Typora from the Terminal.md"]:
    path=base/name
    path.parent.mkdir(parents=True,exist_ok=True)
    path.write_text("# A local file\n")
for name,head,body in [
    ("2016-01-01-Markdown Reference","Markdown Reference","Overview of Markdown syntax"),
    ("2016-05-02-Install and Use Pandoc","Install and Use Pandoc","TL;DR:"),
    ("2016-06-06-Auto Numbering","Auto Numbering for Headings","About heading counters"),
    ("2016-06-22-Code Block Styles","Code Block Styles/Themes","About adding styles"),
]:
    path=base/"Sites/papers/_posts"/(name+".md")
    path.write_text("---\nsection: guide\n---\n# "+head+"\n\n"+body+"\n")
home.mkdir(parents=True,exist_ok=True)
(home/"Recent.json").write_text(json.dumps([str(base/p) for p in recent]))
PY
HOME="$(cd "$scratch" && pwd -P)" MILKTOWN_SIZE=788x403 MILKTOWN_SIDEBAR=225 MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/chrome" "$scratch/Sites/papers" set:locale:English articles save:articles quick type:typora wait:150 save:quick
python3 - "$scratch/grouped" <<'PY'
import sys
from pathlib import Path
base=Path(sys.argv[1])
(base/"_posts").mkdir(parents=True,exist_ok=True)
(base/"README.md").write_text("# Typora Wiki Website\n\n<https://support.typora.io>\n\nThis Typora example uses [Typora](https://typora.io).\n\n## Explore Typora\n\nSample Typora document.\n\nTypora on the [web](https://typora.io).\n")
for i,(name,n) in enumerate([("2016-06-24-Background",7),("2016-06-25-Add Custom CSS",11),("2017-02-28-Table Editing",9),("2018-08-15-Add Search Services",5)]):
    (base/"_posts"/(name+".md")).write_text("---\nauthor: typora.io\ntypora-root-url: ../\n---\n"+("Study Typora samples\n"*(n-2)))
PY
MILKTOWN_SIZE=913x543 MILKTOWN_SIDEBAR=258 MILKTOWN_CAPTURE_TOOLBAR=0 "$capture" "$out/chrome" "$scratch/grouped/README.md" set:locale:English search type:typora save:global
MILKTOWN_SIZE=720x480 "$capture" "$out/settings" settings save:files category:1 save:editor category:2 save:image category:3 save:markdown category:4 save:export preset:select:pdf save:export-pdf preset:select:html save:export-html preset:select:image save:export-image preset:select:docx save:export-word preset:add save:export-add escape category:5 save:appearance category:6 save:general set:locale:English category:0 save:english set:hidden:true set:articleFiles:Custom save:settings-match pref:articleFilter save:configure
MILKTOWN_SIZE=720x480 "$capture" "$out/chrome" settings set:locale:English category:6 set:launch:Restore set:saveOnSwitch:false save:general-prefs set:launch:Custom save:general-custom category:5 set:wordCount:false set:speed:382 set:collapsible:false set:follow:true save:appearance-prefs general:custom-size save:font general:speeds save:speed-menu escape scroll:337 wait:920 save:appearance-more
MILKTOWN_SIZE=720x480 "$capture" "$out/chrome" settings set:locale:English category:1 set:indent:2 set:pairMarkdown:false save:editor-prefs pref:prettyIndent set:indent:4 save:editor-change scroll:380 save:editor-lower
MILKTOWN_SIZE=720x480 "$capture" "$out/chrome" settings set:locale:English category:2 set:images:Copy set:applyRemote:true 'set:imageFolder:./${filename}' set:imageService:uPic save:image-prefs pref:images save:image-folders escape set:imageService:Custom scroll:190 save:image-command
MILKTOWN_SIZE=635x611 "$capture" "$out/chrome" fixtures/Welcome.md set:locale:English goto:58 scroll:-1000 save:welcome
MILKTOWN_SIZE=920x595 "$capture" "$out/chrome" fixtures/Welcome.md set:locale:English goto:58 scroll:-1000 shared:autoLinks:false save:reload syntax:apply save:reloaded
MILKTOWN_SIZE=720x480 "$capture" "$out/chrome" settings set:locale:English category:3 set:strict:true set:sub:false set:sup:false set:smartQuotes:true set:smartDash:true set:codeWrap:false set:codeIndent:2 set:mathLines:true set:physics:true set:mathNumber:All save:syntax diagram:show save:diagram cancel scroll:453 wait:980 save:markdown-prefs set:codeWrap:true set:codeLang:Last\ Used set:latexDelimiters:true scroll:142 wait:980 save:latex-prefs scroll:255 wait:950 save:whitespace
MILKTOWN_SIZE=720x480 "$capture" "$out/chrome" settings set:locale:English category:4 preset:select:markdown preset:choose:markdownSpec:markdown preset:choose:markdownWrap:none save:md-export scroll:390 save:md-refs scroll:-1300 preset:select:custom save:custom
MILKTOWN_SIZE=720x480 "$capture" "$out/chrome" settings set:locale:English category:4 preset:select:pdf preset:choose:marginType:Custom preset:choose:marginTop:16 preset:choose:marginBottom:16 preset:choose:marginLeft:40 preset:choose:marginRight:15 mouse:271,64 save:export-pdf
MILKTOWN_SIZE=380x350 "$capture" "$out/narrow" fixtures/writing.md statusbar firstIndent outline save:side replace save:find
[[ "$identity" == "$(python3 tools/identity.py check)" ]]
printf '%s\n' "$identity" >"$out/build-id"
printf 'Frames and layout coordinates saved under %s\n' "$out"

