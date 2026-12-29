mod shortcuts;
use crate::{export::profiles, settings::Prefs, storage};
use gpui::{App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType};
pub use shortcuts::shortcut_label;
#[derive(Clone, Debug, Default, PartialEq, gpui::Action)]
#[action(no_json)]
pub struct Command(pub String);
impl From<&str> for Command {
    fn from(id: &str) -> Self {
        Self(id.into())
    }
}
pub struct Entry {
    pub id: &'static str,
    pub en: &'static str,
    pub zh: &'static str,
    pub key: &'static str,
    pub icon: &'static str,
}
impl Entry {
    pub fn title(&self, p: &Prefs) -> &'static str {
        p.tr(self.en, self.zh)
    }
}
macro_rules! group{
  ($name:ident,$(($id:literal,$en:literal,$zh:literal,$key:literal,$icon:literal)),* $(,)?)=>{
    pub const $name:&[Entry]=&[$(Entry{id:$id,en:$en,zh:$zh,key:$key,icon:$icon}),*];
  }
}
group!(
    APP,
    (
        "about",
        "About Milktown",
        "关于 Milktown",
        "",
        "info.circle"
    ),
    (
        "check-update",
        "Check for Updates…",
        "检查更新…",
        "",
        "arrow.down.circle"
    ),
    ("-", "", "", "", ""),
    (
        "preferences",
        "Preferences…",
        "偏好设置…",
        "cmd-,",
        "gearshape"
    ),
    ("-", "", "", "", ""),
    ("services", "Services", "服务", "", ""),
    ("-", "", "", "", ""),
    ("hide", "Hide Milktown", "隐藏 Milktown", "", ""),
    ("hideothers", "Hide Others", "隐藏其他", "cmd-alt-h", ""),
    ("showall", "Show All", "全部显示", "", ""),
    ("-", "", "", "", ""),
    ("quit", "Quit Milktown", "退出 Milktown", "cmd-q", "power"),
);
group!(
    FILE,
    ("new", "New", "新建", "cmd-n", "doc.badge.plus"),
    (
        "new-window",
        "New Window",
        "新建窗口",
        "cmd-shift-n",
        "macwindow.badge.plus"
    ),
    (
        "new-tab",
        "New Tab",
        "新建标签页",
        "cmd-t",
        "plus.rectangle.on.rectangle"
    ),
    ("open", "Open…", "打开…", "cmd-o", "folder"),
    (
        "folder",
        "Open Folder…",
        "打开文件夹…",
        "",
        "folder.badge.plus"
    ),
    (
        "quick",
        "Open Quickly…",
        "快速打开…",
        "cmd-shift-o",
        "magnifyingglass"
    ),
    ("recent", "Open Recent", "最近打开的文件", "", "clock"),
    (
        "reopen",
        "Reopen Closed File",
        "重新打开关闭的文件",
        "cmd-shift-t",
        "arrow.uturn.backward"
    ),
    ("-", "", "", "", ""),
    ("close", "Close", "关闭", "cmd-w", "xmark"),
    ("save", "Save", "保存", "cmd-s", "square.and.arrow.down"),
    ("save-as", "Save As…", "另存为…", "cmd-shift-s", ""),
    (
        "utf8-copy",
        "Save a UTF-8 Copy…",
        "另存 UTF-8 副本…",
        "",
        "doc.on.doc"
    ),
    ("save-all", "Save All", "全部保存", "cmd-alt-s", ""),
    ("duplicate", "Duplicate", "创建副本", "", "doc.on.doc"),
    ("rename", "Rename…", "重新命名…", "", "pencil"),
    ("move", "Move To…", "移动到…", "", "folder"),
    (
        "encoding",
        "Reopen with Encoding",
        "选择编码重新打开",
        "",
        "character.book.closed"
    ),
    (
        "revert",
        "Revert To",
        "恢复到",
        "",
        "clock.arrow.circlepath"
    ),
    (
        "reveal",
        "Reveal in Finder",
        "在 Finder 中显示",
        "",
        "folder"
    ),
    ("properties", "Properties…", "属性…", "", "info.circle"),
    (
        "copy-path",
        "Copy File Path",
        "复制文件路径",
        "cmd-alt-p",
        "link"
    ),
    ("-", "", "", "", ""),
    ("import", "Import…", "导入…", "", "square.and.arrow.down"),
    ("share", "Share…", "共享…", "", "square.and.arrow.up"),
    ("export", "Export", "导出", "", "square.and.arrow.up"),
    ("-", "", "", "", ""),
    (
        "page-setup",
        "Page Setup…",
        "页面设置…",
        "cmd-shift-p",
        "doc"
    ),
    ("print", "Print…", "打印…", "cmd-p", "printer"),
);
group!(
    EDIT,
    ("undo", "Undo", "撤销", "cmd-z", "arrow.uturn.backward"),
    ("redo", "Redo", "重做", "cmd-shift-z", "arrow.uturn.forward"),
    ("-", "", "", "", ""),
    ("cut", "Cut", "剪切", "cmd-x", "scissors"),
    ("copy", "Copy", "拷贝", "cmd-c", "doc.on.doc"),
    ("paste", "Paste", "粘贴", "cmd-v", "doc.on.clipboard"),
    (
        "clipboard",
        "Copy / Paste As",
        "复制 / 粘贴为",
        "",
        "doc.on.doc"
    ),
    ("-", "", "", "", ""),
    (
        "selection-menu",
        "Selection",
        "选择",
        "",
        "selection.pin.in.out"
    ),
    ("delete-menu", "Delete Range", "删除范围", "", "delete.left"),
    ("-", "", "", "", ""),
    ("look-up", "Look Up", "查询", "cmd-ctrl-d", "book"),
    (
        "web-search",
        "Search with Google",
        "使用 Google 搜索",
        "",
        "magnifyingglass"
    ),
    ("find-menu", "Find", "查找", "", "magnifyingglass"),
    ("jump", "Jump To", "跳转到", "", "arrow.turn.down.right"),
    (
        "whitespace",
        "Whitespace and Line Breaks",
        "空格与换行",
        "",
        "return"
    ),
    (
        "spell-menu",
        "Spelling and Grammar",
        "拼写和语法",
        "",
        "textformat.abc"
    ),
    ("substitutions", "Substitutions", "替换", "", ""),
    ("speech", "Speech", "语音", "", "speaker.wave.2"),
    (
        "emoji",
        "Emoji & Symbols",
        "表情与符号",
        "cmd-ctrl-space",
        "face.smiling"
    ),
);
group!(
    PARAGRAPH,
    ("h1", "Heading 1", "一级标题", "cmd-1", ""),
    ("h2", "Heading 2", "二级标题", "cmd-2", ""),
    ("h3", "Heading 3", "三级标题", "cmd-3", ""),
    ("h4", "Heading 4", "四级标题", "cmd-4", ""),
    ("h5", "Heading 5", "五级标题", "cmd-5", ""),
    ("h6", "Heading 6", "六级标题", "cmd-6", ""),
    ("paragraph", "Paragraph", "段落", "cmd-0", "text.alignleft"),
    (
        "h-up",
        "Increase Heading Level",
        "提升标题级别",
        "cmd-=",
        "chevron.up"
    ),
    (
        "h-down",
        "Decrease Heading Level",
        "降低标题级别",
        "cmd--",
        "chevron.down"
    ),
    ("-", "", "", "", ""),
    ("table-menu", "Table", "表格", "", "tablecells"),
    (
        "code-block",
        "Code Fences",
        "代码块",
        "cmd-alt-c",
        "chevron.left.forwardslash.chevron.right"
    ),
    (
        "math-block",
        "Math Block",
        "数学公式块",
        "cmd-alt-b",
        "function"
    ),
    (
        "html-block",
        "HTML Block",
        "HTML 块",
        "",
        "chevron.left.forwardslash.chevron.right"
    ),
    ("quote", "Quote", "引用", "cmd-alt-q", "text.quote"),
    ("alerts", "Callout", "警告框", "", "exclamationmark.bubble"),
    ("-", "", "", "", ""),
    (
        "ordered",
        "Ordered List",
        "有序列表",
        "cmd-alt-o",
        "list.number"
    ),
    (
        "bullet",
        "Unordered List",
        "无序列表",
        "cmd-alt-u",
        "list.bullet"
    ),
    ("task", "Task List", "任务列表", "cmd-alt-x", "checklist"),
    (
        "task-menu",
        "Task Status",
        "任务状态",
        "",
        "checkmark.square"
    ),
    (
        "list-indent",
        "List Indentation",
        "列表缩进",
        "",
        "increase.indent"
    ),
    ("-", "", "", "", ""),
    ("link-ref", "Link Reference", "链接引用", "", "link"),
    (
        "footnote",
        "Footnote",
        "脚注",
        "ctrl-alt-f",
        "text.badge.plus"
    ),
    (
        "rule",
        "Horizontal Line",
        "水平分割线",
        "cmd-alt--",
        "minus"
    ),
    (
        "toc",
        "Table of Contents",
        "内容目录",
        "",
        "list.bullet.indent"
    ),
    (
        "yaml",
        "YAML Front Matter",
        "YAML Front Matter",
        "",
        "doc.plaintext"
    ),
    (
        "above",
        "Insert Paragraph Above",
        "在上方插入段落",
        "cmd-shift-enter",
        ""
    ),
    (
        "below",
        "Insert Paragraph Below",
        "在下方插入段落",
        "cmd-enter",
        ""
    ),
);
group!(
    FORMAT,
    ("bold", "Strong", "加粗", "cmd-b", "bold"),
    ("italic", "Emphasis", "斜体", "cmd-i", "italic"),
    ("underline", "Underline", "下划线", "cmd-u", "underline"),
    (
        "code",
        "Code",
        "代码",
        "cmd-shift-`",
        "chevron.left.forwardslash.chevron.right"
    ),
    ("math", "Inline Math", "内联公式", "ctrl-m", "function"),
    (
        "strike",
        "Strike",
        "删除线",
        "ctrl-shift-`",
        "strikethrough"
    ),
    (
        "highlight",
        "Highlight",
        "高亮",
        "cmd-shift-h",
        "highlighter"
    ),
    ("sup", "Superscript", "上标", "", "textformat.superscript"),
    ("sub", "Subscript", "下标", "", "textformat.subscript"),
    ("comment", "Comment", "注释", "cmd-shift-/", "text.bubble"),
    ("-", "", "", "", ""),
    ("link", "Hyperlink…", "超链接…", "cmd-k", "link"),
    ("link-menu", "Hyperlink Actions", "超链接操作", "", "link"),
    ("image", "Image…", "图像…", "cmd-ctrl-i", "photo"),
    (
        "image-menu",
        "Image Tools",
        "图像工具",
        "",
        "photo.on.rectangle"
    ),
    (
        "code-menu",
        "Code Tools",
        "代码工具",
        "",
        "chevron.left.forwardslash.chevron.right"
    ),
    ("math-menu", "Math Tools", "数学工具", "", "function"),
    ("-", "", "", "", ""),
    ("clear", "Clear Format", "清除样式", "cmd-\\", "eraser"),
);
group!(
    VIEW,
    (
        "sidebar",
        "Toggle Sidebar",
        "切换侧边栏",
        "cmd-shift-l",
        "sidebar.left"
    ),
    (
        "outline",
        "Outline",
        "大纲",
        "cmd-ctrl-1",
        "list.bullet.indent"
    ),
    (
        "articles",
        "Articles",
        "文档列表",
        "cmd-ctrl-2",
        "list.bullet.rectangle"
    ),
    ("files", "File Tree", "文档树", "cmd-ctrl-3", "folder"),
    (
        "search",
        "Search…",
        "搜索…",
        "cmd-shift-f",
        "magnifyingglass"
    ),
    ("-", "", "", "", ""),
    (
        "outline-popover",
        "Toggle Outline Popover",
        "切换大纲弹出菜单",
        "",
        "list.bullet.indent"
    ),
    (
        "reveal-tree",
        "Reveal in File Tree",
        "在文档树中显示",
        "",
        "folder"
    ),
    (
        "reveal-articles",
        "Reveal in Library",
        "在文档列表中显示",
        "",
        "doc.text"
    ),
    ("toolbar", "Toolbar", "工具栏", "", "menubar.rectangle"),
    (
        "statusbar",
        "Show Status Bar",
        "显示状态栏",
        "",
        "rectangle.bottomthird.inset.filled"
    ),
    (
        "firstIndent",
        "Indent First Line of Paragraphs",
        "段落首行缩进",
        "",
        "increase.indent"
    ),
    (
        "magnify",
        "Allow Magnification",
        "允许缩放",
        "",
        "plus.magnifyingglass"
    ),
    ("statistics", "Word Count", "字数统计", "", "textformat.123"),
    ("-", "", "", "", ""),
    (
        "source",
        "Source Code Mode",
        "源代码模式",
        "cmd-/",
        "chevron.left.forwardslash.chevron.right"
    ),
    (
        "plain-compare",
        "Compare with Source",
        "原文对照",
        "cmd-alt-/",
        "rectangle.split.2x1"
    ),
    ("focus", "Focus Mode", "专注模式", "f8", "scope"),
    (
        "writer",
        "Typewriter Mode",
        "打字机模式",
        "f9",
        "text.cursor"
    ),
    ("readonly", "Read Only Mode", "只读模式", "", "lock"),
    ("top", "Always on Top", "保持窗口在最前端", "", "pin"),
    ("-", "", "", "", ""),
    (
        "zoom-in",
        "Zoom In",
        "放大",
        "cmd-shift-=",
        "plus.magnifyingglass"
    ),
    (
        "zoom-out",
        "Zoom Out",
        "缩小",
        "cmd-shift--",
        "minus.magnifyingglass"
    ),
    ("actual", "Actual Size", "实际大小", "cmd-shift-0", ""),
    (
        "devtools",
        "Toggle Developer Tools",
        "切换开发者工具",
        "cmd-alt-i",
        "hammer"
    ),
    (
        "fullscreen",
        "Toggle Full Screen",
        "切换全屏",
        "cmd-alt-f",
        "arrow.up.left.and.arrow.down.right"
    ),
);
group!(
    WINDOW,
    ("minimize", "Minimize", "最小化", "cmd-m", ""),
    ("zoom-window", "Zoom", "缩放", "", ""),
    (
        "switch-doc",
        "Switch Between Open Documents",
        "切换打开的文稿",
        "cmd-`",
        "macwindow.on.rectangle"
    ),
    (
        "tabs",
        "Show/Hide Tab Bar",
        "显示或隐藏标签栏",
        "cmd-shift-tilde",
        ""
    ),
    (
        "prevtab",
        "Show Previous Tab",
        "显示上一个标签页",
        "ctrl-shift-tab",
        ""
    ),
    (
        "nexttab",
        "Show Next Tab",
        "显示下一个标签页",
        "ctrl-tab",
        ""
    ),
    (
        "movetab",
        "Move Tab to New Window",
        "将标签页移到新窗口",
        "",
        ""
    ),
    ("mergetabs", "Merge All Windows", "合并所有窗口", "", ""),
    ("all", "Bring All to Front", "前置全部窗口", "", ""),
);
group!(
    HELP,
    ("guide", "Quick Start", "快速入门", "", "book"),
    (
        "reference",
        "Markdown Reference",
        "Markdown 语法参考",
        "",
        "text.book.closed"
    ),
    ("shortcuts", "Shortcut Keys", "快捷键", "", "keyboard"),
    ("licenses", "Acknowledgements", "鸣谢", "", "info.circle"),
);
group!(
    TABLE,
    (
        "table",
        "Insert Table…",
        "插入表格…",
        "cmd-alt-t",
        "tablecells"
    ),
    (
        "resize-table",
        "Resize Table…",
        "调整表格大小…",
        "",
        "arrow.up.left.and.arrow.down.right"
    ),
    ("-", "", "", "", ""),
    (
        "row-before",
        "Add Row Above",
        "上方插入行",
        "",
        "rectangle.tophalf.inset.filled"
    ),
    (
        "row-after",
        "Add Row Below",
        "下方插入行",
        "",
        "rectangle.bottomhalf.inset.filled"
    ),
    (
        "col-before",
        "Add Column Before",
        "左侧插入列",
        "",
        "rectangle.lefthalf.inset.filled"
    ),
    (
        "col-after",
        "Add Column After",
        "右侧插入列",
        "",
        "rectangle.righthalf.inset.filled"
    ),
    ("row-delete", "Delete Row", "删除行", "", "minus"),
    ("col-delete", "Delete Column", "删除列", "", "minus"),
    ("-", "", "", "", ""),
    ("row-up", "Move Row Up", "上移该行", "", "arrow.up"),
    ("row-down", "Move Row Down", "下移该行", "", "arrow.down"),
    ("col-left", "Move Column Left", "左移该列", "", "arrow.left"),
    (
        "col-right",
        "Move Column Right",
        "右移该列",
        "",
        "arrow.right"
    ),
    ("align-left", "Align Left", "左对齐", "", "text.alignleft"),
    ("align-center", "Center", "居中", "", "text.aligncenter"),
    (
        "align-right",
        "Align Right",
        "右对齐",
        "",
        "text.alignright"
    ),
    ("-", "", "", "", ""),
    ("copy-table", "Copy Table", "复制表格", "", "doc.on.doc"),
    (
        "pretty",
        "Prettify Source Code",
        "格式化表格源码",
        "",
        "text.alignleft"
    ),
    ("table-delete", "Delete Table", "删除表格", "", "trash"),
);
group!(
    FIND,
    ("find", "Find…", "查找…", "cmd-f", "magnifyingglass"),
    ("replace", "Find and Replace…", "查找与替换…", "cmd-h", ""),
    ("next", "Find Next", "查找下一个", "cmd-g", "chevron.down"),
    (
        "prev",
        "Find Previous",
        "查找上一个",
        "cmd-shift-g",
        "chevron.up"
    ),
    (
        "use-selection",
        "Use Selection for Find",
        "使用所选内容查找",
        "cmd-alt-e",
        ""
    ),
    ("replace-one", "Replace Next", "替换下一个", "", ""),
    ("replace-all", "Replace All", "全部替换", "", ""),
);
group!(
    COPY,
    (
        "copy-md",
        "Copy as Markdown",
        "复制为 Markdown",
        "cmd-shift-c",
        ""
    ),
    ("copy-html", "Copy as HTML Code", "复制为 HTML 代码", "", ""),
    ("copy-text", "Copy as Plain Text", "复制为纯文本", "", ""),
    ("copy-word", "Copy to MS Word", "复制到 MS Word", "", ""),
    ("copy-image", "Copy as Image", "复制为图片", "", ""),
    (
        "figure-png",
        "Save Figure as PNG…",
        "图表或公式另存为 PNG…",
        "",
        ""
    ),
    (
        "figure-jpg",
        "Save Figure as JPEG…",
        "图表或公式另存为 JPEG…",
        "",
        ""
    ),
    (
        "figure-svg",
        "Save Figure as SVG…",
        "图表或公式另存为 SVG…",
        "",
        ""
    ),
    (
        "copy-plain-html",
        "Copy without Theme Styling",
        "复制为无主题样式文本",
        "",
        ""
    ),
    (
        "paste-plain",
        "Paste as Plain Text",
        "粘贴为纯文本",
        "cmd-shift-v",
        ""
    ),
);
group!(
    EXPORT,
    ("export-pdf", "PDF", "PDF", "", ""),
    ("export-html", "HTML", "HTML", "", ""),
    (
        "export-plain",
        "HTML (without Styles)",
        "HTML（无样式）",
        "",
        ""
    ),
    ("export-image", "Image", "图片", "", ""),
    ("export-docx", "Word (.docx)", "Word (.docx)", "", ""),
    ("export-odt", "OpenOffice", "OpenOffice", "", ""),
    ("export-rtf", "RTF", "RTF", "", ""),
    ("export-epub", "Epub", "Epub", "", ""),
    ("export-tex", "LaTeX", "LaTeX", "", ""),
    ("export-wiki", "Media Wiki", "Media Wiki", "", ""),
    ("export-rst", "reStructuredText", "reStructuredText", "", ""),
    ("export-textile", "Textile", "Textile", "", ""),
    ("export-opml", "OPML", "OPML", "", ""),
    (
        "export-latexpdf",
        "PDF (LaTeX / Pandoc)",
        "PDF（LaTeX / Pandoc）",
        "",
        ""
    ),
    (
        "export-markdown",
        "Markdown (Other Spec)",
        "Markdown（其他规范）",
        "",
        ""
    ),
    ("export-custom", "Custom Command", "自定义命令", "", ""),
    ("-", "", "", "", ""),
    (
        "export-previous",
        "Export with Previous Settings…",
        "使用上次设置导出…",
        "cmd-shift-e",
        ""
    ),
    (
        "export-again",
        "Export and Overwrite with Previous Settings",
        "导出并覆盖上次导出的文件",
        "",
        ""
    ),
    (
        "settings-export",
        "Export Settings…",
        "导出设置…",
        "",
        "gearshape"
    ),
);
group!(
    LINK_TOOLS,
    ("open-link", "Open Link", "打开链接", "", "arrow.up.right"),
    ("copy-link", "Copy Link Address", "复制链接地址", "", "link"),
    ("edit-link", "Edit Link…", "编辑链接…", "", "pencil"),
    ("unlink", "Remove Link", "移除链接", "", "link.badge.minus"),
);
group!(
    IMAGE_SYNTAX,
    ("image-markdown", "Markdown Style", "Markdown 格式", "", ""),
    ("image-html", "HTML Style", "HTML 格式", "", ""),
);
group!(
    IMAGE_SCALE,
    ("image-zoom:25", "25%", "25%", "", ""),
    ("image-zoom:33", "33%", "33%", "", ""),
    ("image-zoom:50", "50%", "50%", "", ""),
    ("image-zoom:67", "67%", "67%", "", ""),
    ("image-zoom:75", "75%", "75%", "", ""),
    ("image-zoom:100", "100%", "100%", "", ""),
    ("image-zoom:125", "125%", "125%", "", ""),
    ("image-zoom:150", "150%", "150%", "", ""),
    ("image-zoom:200", "200%", "200%", "", ""),
    ("-", "", "", "", ""),
    ("image-size", "Custom Size…", "自定义尺寸…", "", ""),
);
group!(
    INSERT_IMAGES,
    (
        "image-copy-folder",
        "Copy Image to…",
        "复制图片到…",
        "",
        "folder"
    ),
    (
        "image-document-upload",
        "Upload Images in This Document",
        "在当前文稿中上传图片",
        "",
        "icloud.and.arrow.up"
    ),
    (
        "image-global",
        "Use Global Image Settings",
        "遵循全局图像设置",
        "",
        ""
    ),
    ("-", "", "", "", ""),
    (
        "set:images:Keep",
        "Keep Original Location",
        "保留原始位置",
        "",
        ""
    ),
    (
        "set:images:Copy",
        "Copy to Image Folder",
        "复制到图片目录",
        "",
        ""
    ),
    (
        "set:images:Upload",
        "Upload Image (Global)",
        "上传图片（全局）",
        "",
        ""
    ),
);
group!(
    IMAGE,
    (
        "image-local",
        "Insert Local Image…",
        "插入本地图片…",
        "",
        "photo"
    ),
    (
        "image-open-file",
        "Open Image",
        "打开图片",
        "",
        "arrow.up.right"
    ),
    (
        "image-open",
        "Open Image Location",
        "打开图片位置",
        "",
        "folder"
    ),
    (
        "copy-file-image",
        "Copy Image",
        "拷贝图片",
        "",
        "doc.on.doc"
    ),
    (
        "syntax-menu",
        "Convert Image Syntax",
        "转换图片语法",
        "",
        "arrow.left.arrow.right"
    ),
    (
        "image-zoom",
        "Zoom Image",
        "缩放图片",
        "",
        "magnifyingglass"
    ),
    (
        "image-delete",
        "Remove Image",
        "移除图片",
        "",
        "minus.circle"
    ),
    (
        "image-copy",
        "Copy Image File to Folder…",
        "复制图片到文件夹…",
        "",
        "doc.on.doc"
    ),
    (
        "image-all",
        "Copy All Images to…",
        "复制所有图片到…",
        "",
        "folder"
    ),
    (
        "image-rename",
        "Rename or Move Image…",
        "重新命名或移动图片…",
        "",
        "pencil"
    ),
    (
        "move-images-all",
        "Move All Images to…",
        "移动所有图片到…",
        "",
        "folder"
    ),
    (
        "image-trash",
        "Delete Image File…",
        "删除图片文件…",
        "",
        "trash"
    ),
    (
        "image-root",
        "Set Image Root…",
        "设置图片根目录…",
        "",
        "folder.badge.gear"
    ),
    ("-", "", "", "", ""),
    (
        "upload-one",
        "Upload Image",
        "上传图片",
        "",
        "icloud.and.arrow.up"
    ),
    (
        "upload-all",
        "Upload All Local Images",
        "上传所有本地图片",
        "",
        "icloud.and.arrow.up"
    ),
    (
        "image-reload",
        "Reload All Images",
        "重新加载所有图片",
        "",
        "arrow.clockwise"
    ),
    ("-", "", "", "", ""),
    (
        "insert-images-menu",
        "When Inserting Local Images",
        "插入本地图片时",
        "",
        "photo"
    ),
    (
        "settings-images",
        "Global Image Settings…",
        "全局图片设置…",
        "",
        "gearshape"
    ),
);
group!(
    CODE,
    ("language", "Change Language", "更改代码语言", "", ""),
    ("code-copy", "Copy Code Contents", "复制代码块内容", "", ""),
    (
        "indent-code",
        "Auto Indent Code Block",
        "为整个代码块调整缩进",
        "",
        "increase.indent"
    ),
    (
        "indent-selection",
        "Auto Indent Selection",
        "为选中内容调整缩进",
        "",
        "increase.indent"
    ),
    ("number-code", "Show Line Numbers", "显示行号", "", ""),
    ("wrap-code", "Wrap Long Lines", "自动换行", "", ""),
    (
        "delete-code",
        "Delete Code Block",
        "删除代码块",
        "",
        "trash"
    ),
);
group!(
    MATH_TOOLS,
    ("math-copy", "Copy Formula", "复制公式", "", "doc.on.doc"),
    ("copy-tex", "Copy as TeX", "复制为 TeX 代码", "", ""),
    ("copy-mathml", "Copy as MathML", "复制为 MathML", "", ""),
    ("math-image", "Copy as Image", "复制为图片", "", "photo"),
    ("-", "", "", "", ""),
    ("delete-math", "Delete Formula", "删除公式", "", "trash"),
    (
        "math-refresh",
        "Refresh All Math",
        "刷新所有数学公式",
        "",
        "arrow.clockwise"
    ),
);
group!(
    ALERT,
    ("alert-NOTE", "Note", "注意", "", "info.circle"),
    ("alert-TIP", "Tip", "提示", "", "lightbulb"),
    (
        "alert-IMPORTANT",
        "Important",
        "重要",
        "",
        "exclamationmark.bubble"
    ),
    (
        "alert-WARNING",
        "Warning",
        "警告",
        "",
        "exclamationmark.triangle"
    ),
    (
        "alert-CAUTION",
        "Caution",
        "提醒",
        "",
        "exclamationmark.octagon"
    ),
);
group!(
    JUMP,
    ("home", "Start of Line", "行首", "cmd-left", ""),
    ("end", "End of Line", "行尾", "cmd-right", ""),
    ("top-doc", "Top", "文首", "cmd-up", ""),
    ("bottom-doc", "Bottom", "文末", "cmd-down", ""),
    (
        "selection",
        "Jump to Selection",
        "跳转到所选内容",
        "cmd-j",
        ""
    ),
    ("line-jump", "Go to Line…", "跳转到行…", "cmd-alt-g", ""),
);
group!(
    EOL,
    ("lf", "Unix (LF)", "Unix 换行符 (LF)", "", ""),
    ("crlf", "Windows (CRLF)", "Windows 换行符 (CRLF)", "", ""),
);
group!(
    WHITESPACE,
    ("eol", "Line Endings", "换行符", "", "return"),
    (
        "last-line",
        "Add Final Newline on Save",
        "保存时在文末添加空行",
        "",
        ""
    ),
    (
        "preserve",
        "Preserve Single Line Break",
        "保留单个换行符",
        "",
        ""
    ),
    ("showBr", "Visible <br/>", "显示 <br/>", "", ""),
);
group!(
    SPELL,
    (
        "check-spelling",
        "Check Document Now",
        "立即检查文稿",
        "cmd-;",
        ""
    ),
    (
        "spell",
        "Check Spelling While Typing",
        "输入时检查拼写",
        "",
        ""
    ),
    (
        "grammar",
        "Check Grammar With Spelling",
        "随拼写检查语法",
        "",
        ""
    ),
    (
        "autocorrect",
        "Correct Spelling Automatically",
        "自动纠正拼写",
        "",
        ""
    ),
    ("ignore-word", "Ignore Spelling", "忽略拼写", "", ""),
    ("unlearn", "Unlearn Spelling", "从字典中移除", "", ""),
    ("learn", "Learn Spelling", "添加到字典", "", ""),
);
group!(
    SUBS,
    ("textReplacement", "Text Replacement", "文本替换", "", ""),
    ("smartQuotes", "Smart Quotes", "智能引号", "", ""),
    ("smartDash", "Smart Dashes", "智能破折号", "", ""),
    ("smart-mode", "Smart Punctuation", "智能标点", "", ""),
    (
        "relaxed",
        "Remap Unicode Punctuation on Parse",
        "解析时转换全角标点",
        "",
        ""
    ),
);
group!(
    SMART_MODE,
    (
        "set:smartMode:Input",
        "Convert on Input",
        "输入时转换",
        "",
        ""
    ),
    (
        "set:smartMode:Render",
        "Convert on Rendering",
        "渲染时转换",
        "",
        ""
    ),
);
group!(
    SPEECH,
    ("speak", "Start Speaking", "开始朗读", "", ""),
    (
        "pause-speak",
        "Pause or Resume",
        "暂停或继续",
        "",
        "pause.fill"
    ),
    ("stop-speak", "Stop Speaking", "结束朗读", "", ""),
);
group!(
    ENCODING,
    ("encoding:Auto", "Detect Automatically", "自动检测", "", ""),
    ("encoding:UTF-8", "UTF-8", "UTF-8", "", ""),
    ("encoding:UTF-16LE", "UTF-16 LE", "UTF-16 LE", "", ""),
    ("encoding:UTF-16BE", "UTF-16 BE", "UTF-16 BE", "", ""),
    (
        "encoding:GB18030",
        "Simplified Chinese (GB18030)",
        "简体中文（GB18030）",
        "",
        ""
    ),
    (
        "encoding:Big5",
        "Traditional Chinese (Big5)",
        "繁体中文（Big5）",
        "",
        ""
    ),
    (
        "encoding:Shift_JIS",
        "Japanese (Shift JIS)",
        "日文（Shift JIS）",
        "",
        ""
    ),
    (
        "encoding:EUC-KR",
        "Korean (EUC-KR)",
        "韩文（EUC-KR）",
        "",
        ""
    ),
    (
        "encoding:windows-1252",
        "Western (Windows Latin 1)",
        "西欧（Windows Latin 1）",
        "",
        ""
    ),
    (
        "encoding:ISO-8859-1",
        "Western (ISO Latin 1)",
        "西欧（ISO Latin 1）",
        "",
        ""
    ),
);
group!(
    REVERT,
    ("reload", "Reload from Disk", "从磁盘重新加载", "", ""),
    ("history", "Browse All Versions…", "浏览所有版本…", "", ""),
    (
        "history-delete",
        "Delete This Version…",
        "删除此版本…",
        "",
        "trash"
    ),
);
group!(
    SELECTION,
    (
        "select-all",
        "Select All",
        "全选",
        "cmd-a",
        "selection.pin.in.out"
    ),
    (
        "select-line",
        "Select Line or Sentence",
        "选中当前行或句",
        "cmd-l",
        ""
    ),
    ("select-word", "Select Word", "选中当前词", "cmd-d", ""),
    (
        "select-block",
        "Select Paragraph or Block",
        "选择段落或块",
        "cmd-e",
        ""
    ),
    (
        "select-style",
        "Select Styled Scope",
        "选择样式范围",
        "",
        "selection.pin.in.out"
    ),
);
group!(
    DELETE_RANGE,
    (
        "delete-selection",
        "Delete Selection",
        "删除所选内容",
        "",
        ""
    ),
    (
        "delete-word",
        "Delete Word",
        "删除当前词",
        "cmd-shift-d",
        ""
    ),
    (
        "delete-line",
        "Delete Row or Line",
        "删除当前行",
        "cmd-shift-backspace",
        ""
    ),
    (
        "delete-style",
        "Delete Styled Scope",
        "删除样式范围",
        "",
        ""
    ),
    (
        "delete-block",
        "Delete Paragraph or Block",
        "删除段落或块",
        "",
        ""
    ),
);
group!(
    TASK_STATUS,
    (
        "toggle-task",
        "Toggle Task Status",
        "切换任务状态",
        "ctrl-x",
        "checkmark.square"
    ),
    (
        "mark-done",
        "Mark as Complete",
        "标为已完成",
        "",
        "checkmark.square"
    ),
    (
        "mark-todo",
        "Mark as Incomplete",
        "标为未完成",
        "",
        "square"
    ),
);
group!(
    LIST_INDENT,
    ("indent", "Indent", "增加缩进", "cmd-[", "increase.indent"),
    ("outdent", "Outdent", "减少缩进", "cmd-]", "decrease.indent"),
);
group!(
    POPUP_ITEMS,
    ("format-menu", "Format", "格式", "", "textformat"),
    ("paragraph-menu", "Paragraph", "段落", "", "paragraph"),
    (
        "reveal-sidebar",
        "Reveal in Sidebar",
        "在侧边栏中显示",
        "",
        "sidebar.left"
    ),
    (
        "share-selection",
        "Share…",
        "共享…",
        "",
        "square.and.arrow.up"
    ),
    (
        "inspect-element",
        "Inspect Element",
        "检查元素",
        "",
        "scope"
    ),
    ("insert-menu", "Insert", "插入", "", "plus"),
    (
        "remove-block",
        "Remove Block Style",
        "移除块样式",
        "",
        "paragraph"
    ),
);
pub const MAIN: &[(&str, &str, &[Entry])] = &[
    ("Milktown", "Milktown", APP),
    ("File", "文件", FILE),
    ("Edit", "编辑", EDIT),
    ("Paragraph", "段落", PARAGRAPH),
    ("Format", "格式", FORMAT),
    ("View", "显示", VIEW),
    ("Themes", "主题", &[]),
    ("Window", "窗口", WINDOW),
    ("Help", "帮助", HELP),
];
pub fn submenu(id: &str) -> Option<&'static [Entry]> {
    Some(match id {
        "selection-menu" => SELECTION,
        "delete-menu" => DELETE_RANGE,
        "task-menu" => TASK_STATUS,
        "list-indent" => LIST_INDENT,
        "table-menu" => TABLE,
        "find-menu" => FIND,
        "clipboard" => COPY,
        "export" => EXPORT,
        "alerts" => ALERT,
        "jump" => JUMP,
        "eol" => EOL,
        "whitespace" => WHITESPACE,
        "syntax-menu" => IMAGE_SYNTAX,
        "spell-menu" => SPELL,
        "substitutions" => SUBS,
        "speech" => SPEECH,
        "revert" => REVERT,
        "encoding" => ENCODING,
        "link-menu" => LINK_TOOLS,
        "image-zoom" => IMAGE_SCALE,
        "insert-images-menu" => INSERT_IMAGES,
        "smart-mode" => SMART_MODE,
        "image-menu" => IMAGE,
        "code-menu" => CODE,
        "math-menu" => MATH_TOOLS,
        "format-menu" => FORMAT,
        "paragraph-menu" => PARAGRAPH,
        _ => return None,
    })
}
pub fn all() -> impl Iterator<Item = &'static Entry> {
    MAIN.iter().flat_map(|(_, _, items)| items.iter()).chain(
        [
            POPUP_ITEMS,
            SELECTION,
            DELETE_RANGE,
            TASK_STATUS,
            LIST_INDENT,
            TABLE,
            FIND,
            COPY,
            EXPORT,
            IMAGE,
            CODE,
            MATH_TOOLS,
            ALERT,
            JUMP,
            EOL,
            WHITESPACE,
            IMAGE_SYNTAX,
            SPELL,
            SUBS,
            SPEECH,
            REVERT,
            ENCODING,
            LINK_TOOLS,
            IMAGE_SCALE,
            INSERT_IMAGES,
            SMART_MODE,
        ]
        .into_iter()
        .flatten(),
    )
}
pub fn lookup(id: &str) -> Option<&'static Entry> {
    all().find(|e| e.id == id)
}
pub fn keys(cx: &mut App) {
    let hotkeys = all()
        .filter(|e| !e.key.is_empty())
        .map(|e| (e.key, e.id))
        .chain([
            ("backspace", "backspace"),
            ("delete", "delete"),
            ("alt-backspace", "erase-word"),
            ("alt-delete", "erase-forward"),
            ("cmd-backspace", "erase-start"),
            ("cmd-delete", "erase-end"),
            ("enter", "enter"),
            ("shift-enter", "soft"),
            ("escape", "escape"),
            ("tab", "tab"),
            ("shift-tab", "backtab"),
            ("cmd-ctrl-f", "fullscreen"),
            ("left", "left"),
            ("right", "right"),
            ("up", "up"),
            ("down", "down"),
            ("home", "home"),
            ("end", "end"),
            ("pageup", "pageup"),
            ("pagedown", "pagedown"),
            ("shift-pageup", "extend-pageup"),
            ("shift-pagedown", "extend-pagedown"),
            ("alt-left", "word-left"),
            ("alt-right", "word-right"),
            ("shift-left", "extend-left"),
            ("shift-right", "extend-right"),
            ("shift-up", "extend-up"),
            ("shift-down", "extend-down"),
            ("alt-shift-left", "extend-word-left"),
            ("alt-shift-right", "extend-word-right"),
            ("cmd-shift-left", "extend-home"),
            ("cmd-shift-right", "extend-end"),
            ("cmd-shift-up", "extend-top-doc"),
            ("cmd-shift-down", "extend-bottom-doc"),
            ("ctrl-a", "home"),
            ("ctrl-e", "end"),
            ("ctrl-b", "left"),
            ("ctrl-f", "right"),
            ("ctrl-p", "up"),
            ("ctrl-n", "down"),
            ("ctrl-d", "delete"),
            ("ctrl-k", "erase-end"),
            ("ctrl-h", "backspace"),
            ("ctrl-openbracket", "escape"),
            ("cmd-alt-shift-l", "delete-line"),
            ("cmd-shift-[", "prevtab"),
            ("cmd-shift-]", "nexttab"),
        ]);
    let bindings: Vec<_> = hotkeys
        .filter_map(|(key, id)| {
            KeyBinding::load(key, Box::new(Command::from(id)), None, false, None, cx)
                .map_err(|e| eprintln!("Invalid key {key}: {e:?}"))
                .ok()
        })
        .collect();
    cx.bind_keys(bindings);
    shortcuts::listen(cx);
}
// gpui-fast keeps the command backing each NSMenuItem for the application's
// lifetime. Preserve the item identities across editing, activation, and changes
// to Open Recent. Only a new locale, pinned capacity or theme set needs menus.
fn states(p: &Prefs, checked: &[&str], disabled: &[&str]) -> serde_json::Value {
    let mut names = serde_json::Map::new();
    for (id, en, zh) in [
        ("source", "Exit Source Code Mode", "退出源代码模式"),
        ("toolbar", "Hide Toolbar", "隐藏工具栏"),
        ("sidebar", "Hide Sidebar", "隐藏侧边栏"),
    ] {
        let name = if checked.contains(&id) {
            p.tr(en, zh)
        } else {
            lookup(id).unwrap().title(p)
        };
        names.insert(id.into(), name.into());
    }
    serde_json::json!({"zh":p.zh(),"checked":checked,"disabled":disabled,"names":names})
}

pub fn idle(cx: &App, p: &Prefs) {
    let mut disabled: Vec<_> = all()
        .filter(|entry| {
            !APP.iter().chain(HELP).any(|other| other.id == entry.id)
                && !matches!(
                    entry.id,
                    "new"
                        | "new-window"
                        | "new-tab"
                        | "open"
                        | "recent"
                        | "reopen"
                        | "folder"
                        | "import"
                        | "quick"
                )
        })
        .map(|entry| entry.id)
        .collect();
    disabled.push("theme-selection");
    install(cx, p, &[], &disabled);
}

pub fn update(cx: &App, p: &Prefs, checked: &[&str], disabled: &[&str]) {
    if crate::mac::call("services-menu-update", states(p, checked, disabled)) != true {
        install(cx, p, checked, disabled);
    }
}

impl Command {
    pub fn target(&self) -> std::borrow::Cow<'_, str> {
        if let Some(key) = self.0.strip_prefix("recent-slot:") {
            let value = crate::mac::call("services-recent", serde_json::json!({"index":key}));
            return match value.as_str() {
                Some(path) if !path.is_empty() => format!("open:{path}").into(),
                _ => "noop".into(),
            };
        }
        self.0.as_str().into()
    }
}

pub fn install(cx: &App, p: &Prefs, checked: &[&str], disabled: &[&str]) {
    let pins = storage::pinned();
    let slots = 15 + pins.len();
    let recent: Vec<_> = storage::recent_and_pinned()
        .into_iter()
        .take(slots)
        .map(|path| {
            let name = storage::name(&path);
            let label = if pins.contains(&path) {
                format!("◈  {name}")
            } else {
                name
            };
            serde_json::json!([label, path.to_string_lossy()])
        })
        .collect();
    let themes = Prefs::themes();
    let mut state = states(p, checked, disabled);
    state["catalog"] = serde_json::json!([slots, themes, p.get("exportList")]);
    state["recent"] = recent.into();
    state["emptyTitle"] = p.tr("No Recent Files", "暂无最近文件").into();
    if crate::mac::call("services-menu-update", state.clone()) == true {
        shortcuts::refresh();
        return;
    }

    fn export_tail() -> &'static [Entry] {
        &EXPORT[EXPORT.iter().position(|e| e.id == "-").unwrap()..]
    }
    fn build(entries: &[Entry], p: &Prefs, slots: usize) -> Vec<MenuItem> {
        entries
            .iter()
            .map(|item| {
                let id = item.id;
                let name = item.title(p);
                match id {
                    "-" => return MenuItem::separator(),
                    "services" => return MenuItem::os_submenu(name, SystemMenuType::Services),
                    "export" => {
                        let mut items: Vec<_> = profiles::list(p)
                            .into_iter()
                            .map(|e| {
                                MenuItem::action(
                                    e.title(p).to_owned(),
                                    Command(format!("export-{}", e.id)),
                                )
                            })
                            .collect();
                        items.extend(build(export_tail(), p, slots));
                        return MenuItem::submenu(Menu::new(name).items(items));
                    }
                    "recent" => {
                        let mut v: Vec<_> = (0..slots)
                            .map(|i| {
                                MenuItem::action(i.to_string(), Command(format!("recent-slot:{i}")))
                            })
                            .collect();
                        v.push(MenuItem::separator());
                        v.push(MenuItem::action(
                            p.tr("Clear Menu", "清除菜单"),
                            Command::from("clear_recent"),
                        ));
                        return MenuItem::submenu(Menu::new(name).items(v));
                    }
                    _ => (),
                }
                if let Some(sub) = submenu(id) {
                    return MenuItem::submenu(Menu::new(name).items(build(sub, p, slots)));
                }
                let os = match id {
                    "undo" => Some(OsAction::Undo),
                    "redo" => Some(OsAction::Redo),
                    "copy" => Some(OsAction::Copy),
                    "paste" => Some(OsAction::Paste),
                    "cut" => Some(OsAction::Cut),
                    "select-all" => Some(OsAction::SelectAll),
                    _ => None,
                };
                if let Some(op) = os {
                    MenuItem::os_action(name, Command::from(id), op)
                } else {
                    MenuItem::action(name, Command::from(id))
                }
            })
            .collect()
    }
    cx.set_menus(MAIN.iter().map(|(en, zh, items)| {
        let name = p.tr(en, zh);
        if *en == "Themes" {
            let mut v: Vec<_> = themes
                .iter()
                .map(|theme| MenuItem::action(theme.clone(), Command(format!("theme:{theme}"))))
                .collect();
            v.push(MenuItem::separator());
            v.push(MenuItem::action(
                p.tr("Open Themes Folder", "打开主题文件夹"),
                Command::from("themes"),
            ));
            Menu::new(name).items(v)
        } else {
            Menu::new(name).items(build(items, p, slots))
        }
    }));
    fn labels(entries: &[Entry], p: &Prefs) -> Vec<serde_json::Value> {
        entries
            .iter()
            .filter(|e| e.id != "-")
            .map(|e| {
                let subs = if e.id == "export" {
                    let mut rows: Vec<_> = profiles::list(p)
                        .into_iter()
                        .map(|profile| {
                            serde_json::json!([
                                format!("export-{}", profile.id),
                                profile.title(p),
                                []
                            ])
                        })
                        .collect();
                    rows.extend(labels(export_tail(), p));
                    rows
                } else {
                    submenu(e.id).map(|sub| labels(sub, p)).unwrap_or_default()
                };
                serde_json::json!([e.id, e.title(p), subs])
            })
            .collect()
    }
    state["groups"] = MAIN
        .iter()
        .map(|(en, zh, items)| serde_json::json!([en, p.tr(en, zh), labels(items, p)]))
        .collect();
    state["before"] = p.tr("Share…", "共享…").into();
    state["title"] = p
        .tr("Import from iPhone or iPad", "从 iPhone 或 iPad 导入")
        .into();
    crate::mac::call("services-menu", state);
    shortcuts::refresh();
}

pub fn key_label(binding: &str) -> String {
    let mut key = binding;
    let mut modifiers = String::new();
    for (prefix, glyph) in [
        ("ctrl-", "⌃"),
        ("alt-", "⌥"),
        ("shift-", "⇧"),
        ("cmd-", "⌘"),
    ] {
        if key.contains(prefix) {
            modifiers.push_str(glyph)
        }
    }
    while let Some((head, rest)) = key.split_once('-') {
        if !matches!(head, "ctrl" | "alt" | "cmd" | "shift") {
            break;
        }
        key = rest
    }
    let label = match key {
        "enter" => "↩",
        "backspace" => "⌫",
        "delete" => "⌦",
        "tab" => "⇥",
        "space" => "Space",
        "escape" => "⎋",
        "left" => "←",
        "right" => "→",
        "up" => "↑",
        "down" => "↓",
        "tilde" => "~",
        _ => key,
    };
    modifiers
        + &if label == "Space" {
            label.to_string()
        } else {
            label.to_uppercase()
        }
}
