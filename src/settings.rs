use crate::{
    markdown::Features,
    storage::{read_json, root, write_json},
};
use std::{collections::BTreeMap, fs, io};

pub const CATEGORIES: [(&str, &str, &str); 7] = [
    ("Files", "文件", "doc.text.fill"),
    ("Editor", "编辑器", "pencil"),
    ("Image", "图像", "photo.fill"),
    ("Markdown", "Markdown", "m.square.fill"),
    ("Export", "导出", "printer.fill"),
    ("Appearance", "外观", "paintbrush.fill"),
    ("General", "通用", "circle.grid.2x2.fill"),
];
pub const THEMES: [&str; 6] = ["GitHub", "Gothic", "Newsprint", "Night", "Pixyll", "Whitey"];
#[derive(Clone, Copy)]
pub struct Setting {
    pub group: usize,
    pub key: &'static str,
    pub en: &'static str,
    pub zh: &'static str,
    pub default: &'static str,
    pub choices: &'static str,
}
macro_rules! fields {
    ($(($group:literal,$key:literal,$en:literal,$zh:literal,$default:literal,$values:literal)),*$(,)?)=>{
        pub const SETTINGS:&[Setting]=&[$(Setting{group:$group,key:$key,en:$en,zh:$zh,default:$default,choices:$values}),*];
    };
}
fields![
    (
        0,
        "extension",
        "Default file extension",
        "默认文件扩展名",
        "md",
        "md|markdown|mdown|txt"
    ),
    (
        0,
        "saveOnSwitch",
        "Save without asking when switching files in the side panel",
        "切换文件时自动保存",
        "false",
        "bool"
    ),
    (
        0,
        "recent",
        "Record recent files and folders",
        "记录最近的文件和文件夹",
        "true",
        "bool"
    ),
    (
        0,
        "clear_recent",
        "Clear Recent Folders and Files",
        "清除最近的文件和文件夹",
        "",
        "action"
    ),
    (
        0,
        "dropFolder",
        "When drop folder",
        "拖入文件夹时",
        "Link",
        "Link/插入文件夹链接|Open/打开文件夹"
    ),
    (
        0,
        "dropFile",
        "When drop markdown file",
        "拖入 Markdown 文件时",
        "Link",
        "Link/插入文件链接|Open/打开文档|Import/导入"
    ),
    (
        0,
        "dropImport",
        "When drop files that can be imported",
        "拖入支持导入的文件时",
        "Import",
        "Link/插入文件链接|Import/导入文件"
    ),
    (
        0,
        "hidden",
        "Show hidden folders / files",
        "显示隐藏文件和文件夹",
        "false",
        "bool"
    ),
    (
        0,
        "treeFiles",
        "File Tree",
        "文件树",
        "Supported",
        "Supported/支持的文件（Markdown 和纯文本）|All/所有文件|Custom/自定义"
    ),
    (
        0,
        "articleFiles",
        "File Library",
        "文件列表",
        "Supported",
        "Supported/支持的文件（Markdown 和纯文本）|All/所有文件|Custom/自定义"
    ),
    (
        0,
        "filter",
        "File Tree Filter",
        "文件树过滤规则",
        "",
        "text"
    ),
    (
        0,
        "articleFilter",
        "File Library Filter",
        "文章列表过滤规则",
        "",
        "text"
    ),
    (
        0,
        "sort",
        "Sort files by",
        "排序方式",
        "Name",
        "Name/名称|Natural/自然顺序|Modified/修改时间|Created/创建时间"
    ),
    (
        0,
        "groupFolders",
        "Group by folder",
        "按文件夹分组",
        "true",
        "bool"
    ),
    (
        0,
        "reverse",
        "Reverse sort order",
        "倒序显示",
        "false",
        "bool"
    ),
    (
        0,
        "autoSave",
        "Automatically save edited documents",
        "自动保存已编辑的文档",
        "true",
        "bool"
    ),
    (
        0,
        "recovery",
        "Recover unsaved drafts",
        "恢复未保存的草稿",
        "true",
        "bool"
    ),
    (
        0,
        "eol",
        "Line endings for new files",
        "新建文档换行符",
        "LF",
        "LF|CRLF"
    ),
    (
        0,
        "finalNewline",
        "End saved files with a newline",
        "保存时在文末添加空行",
        "false",
        "bool"
    ),
    (
        1,
        "pair",
        "Auto pair brackets and quotes",
        "自动配对括号与引号",
        "true",
        "bool"
    ),
    (
        1,
        "pairMarkdown",
        "Auto pair common Markdown syntax",
        "自动配对常用 Markdown 标记",
        "false",
        "bool"
    ),
    (
        1,
        "emojiComplete",
        "Enable autocomplete for Emojis",
        "启用表情符号自动补全",
        "true",
        "bool"
    ),
    (
        1,
        "sourceOnFocus",
        "Show block source on focus",
        "聚焦时显示标题和列表等块的源码",
        "false",
        "bool"
    ),
    (
        1,
        "copyLine",
        "Copy or cut whole lines when there is no selection",
        "没有选区时复制或剪切光标所在行",
        "true",
        "bool"
    ),
    (
        1,
        "indent",
        "Indent Size on Save",
        "存储时的缩进宽度",
        "4",
        "2|3|4|8|0/Tab"
    ),
    (
        1,
        "prettyIndent",
        "Pretty indentation",
        "整齐缩进",
        "true",
        "bool"
    ),
    (
        1,
        "autoIndent",
        "Auto indent on Return",
        "换行时自动缩进",
        "true",
        "bool"
    ),
    (
        1,
        "spell",
        "Check spelling while typing",
        "输入时检查拼写",
        "false",
        "bool"
    ),
    (
        1,
        "grammar",
        "Check grammar with spelling",
        "随拼写检查语法",
        "false",
        "bool"
    ),
    (
        1,
        "autocorrect",
        "Correct spelling automatically",
        "自动纠正拼写",
        "false",
        "bool"
    ),
    (
        1,
        "textReplacement",
        "Use system text replacements",
        "使用系统文本替换",
        "false",
        "bool"
    ),
    (
        1,
        "copySource",
        "Copy Markdown source as plain text",
        "将 Markdown 源码复制为纯文本",
        "false",
        "bool"
    ),
    (
        1,
        "ctrlLink",
        "Require ⌘ to open links",
        "按住 ⌘ 点击链接",
        "true",
        "bool"
    ),
    (
        1,
        "typewriter",
        "Typewriter mode",
        "打字机模式",
        "false",
        "bool"
    ),
    (
        1,
        "centerCaret",
        "Always keep caret in the middle in Typewriter Mode",
        "打字机模式下始终将光标保持在屏幕中央",
        "true",
        "bool"
    ),
    (1, "focus", "Focus mode", "专注模式", "false", "bool"),
    (
        2,
        "images",
        "When inserting images",
        "插入图片时",
        "Keep",
        "Keep/无特殊操作|Current/当前目录|Assets/共享图片目录|Document/按文稿命名的图片目录|Copy/复制到指定目录|Upload/上传图片"
    ),
    (
        2,
        "imageFolder",
        "Image folder (use ${filename} for document name)",
        "图片目录（${filename} 为文档名）",
        "./${filename}.assets",
        "text"
    ),
    (
        2,
        "applyLocal",
        "Apply above rules to local images",
        "对本地图片应用以上规则",
        "true",
        "bool"
    ),
    (
        2,
        "applyRemote",
        "Apply above rules to online images",
        "对网络图片应用以上规则",
        "false",
        "bool"
    ),
    (
        2,
        "yamlCopy",
        "Allow automatic copies into document subfolders",
        "允许按 YAML 设置自动复制到文稿子目录",
        "true",
        "bool"
    ),
    (
        2,
        "yamlUpload",
        "Allow automatic uploads based on YAML settings",
        "允许按 YAML 设置自动上传图片",
        "false",
        "bool"
    ),
    (
        2,
        "relative",
        "Prefer relative paths",
        "优先使用相对路径",
        "true",
        "bool"
    ),
    (
        2,
        "dotSlash",
        "Add ./ to relative paths",
        "相对路径前加 ./",
        "false",
        "bool"
    ),
    (
        2,
        "encodeImage",
        "Escape spaces in URLs",
        "对路径中的空格转义",
        "true",
        "bool"
    ),
    (
        2,
        "online",
        "Load remote images",
        "加载网络图片",
        "true",
        "bool"
    ),
    (
        2,
        "imageService",
        "Image uploader",
        "上传服务",
        "Custom",
        "Custom/自定义命令|iPic|uPic|Picsee|PicGo|PicList|PicGo-Core|Upgit"
    ),
    (
        2,
        "imagePort",
        "Local server port",
        "本地服务端口",
        "36677",
        "number"
    ),
    (
        2,
        "uploader",
        "Upload command (absolute path)",
        "上传命令（绝对路径）",
        "",
        "text"
    ),
    (
        2,
        "uploaderArgs",
        "Upload arguments (separate with \\n)",
        "上传参数（以 \\n 分隔）",
        "",
        "text"
    ),
    (
        2,
        "test_uploader",
        "Test Uploader",
        "验证图片上传选项",
        "",
        "action"
    ),
    (
        2,
        "open_images",
        "Open image folder",
        "打开图像目录",
        "",
        "action"
    ),
    (
        3,
        "strict",
        "Strict Markdown mode",
        "严格 Markdown 模式",
        "false",
        "bool"
    ),
    (
        3,
        "remap",
        "Remap Unicode Punctuation on Parse",
        "解析时映射全角标点",
        "true",
        "bool"
    ),
    (3, "autoLinks", "Auto Links", "自动链接", "true", "bool"),
    (
        3,
        "alerts",
        "GitHub Style Alert",
        "GitHub 风格警告框",
        "true",
        "bool"
    ),
    (
        3,
        "latexDelimiters",
        "LaTeX math delimiters",
        "LaTeX 数学定界符",
        "false",
        "bool"
    ),
    (
        3,
        "codeMath",
        "Code Block Math",
        "代码块数学公式",
        "true",
        "bool"
    ),
    (3, "math", "Inline math", "内联公式", "true", "bool"),
    (
        3,
        "mathPreview",
        "Preview inline math while typing",
        "编辑时预览行内公式",
        "true",
        "bool"
    ),
    (
        3,
        "legacyMath",
        "Use legacy inline math parsing",
        "使用兼容的行内公式解析规则",
        "false",
        "bool"
    ),
    (
        3,
        "mathNumber",
        "Auto numbering math equations",
        "公式自动编号",
        "None",
        "None/不自动编号|AMS/按 AMS 规则|All/所有公式"
    ),
    (
        3,
        "mathLines",
        "Apply line break at \\\\",
        "在 \\\\ 处自动换行",
        "false",
        "bool"
    ),
    (
        3,
        "physics",
        "Enable physics package",
        "启用 Physics 物理公式扩展包",
        "false",
        "bool"
    ),
    (
        3,
        "mathHTML",
        "When copy / export as HTML (without style)",
        "复制或导出为 HTML（无样式）时",
        "SVG",
        "SVG/使用渲染后的 SVG|TeX/使用 TeX 源码|MathML/使用 MathML"
    ),
    (3, "diagrams", "Render diagrams", "绘制图表", "true", "bool"),
    (
        3,
        "diagramAlign",
        "Diagram Alignment",
        "图表对齐",
        "center",
        "left/左对齐|center/居中|right/右对齐"
    ),
    (
        3,
        "sequenceStyle",
        "Sequence Theme",
        "时序图主题",
        "simple",
        "simple/简洁|hand/手绘"
    ),
    (
        3,
        "mermaidTheme",
        "Mermaid Theme",
        "Mermaid 主题",
        "Auto",
        "Auto/自动|default|base|dark|forest|neutral|night"
    ),
    (
        3,
        "mermaidNumbers",
        "Number Sequence Messages",
        "时序消息自动编号",
        "false",
        "bool"
    ),
    (
        3,
        "mermaidCurve",
        "Flowchart Curve",
        "流程图曲线",
        "linear",
        "linear/直线|basis/曲线|natural/自然曲线|step/阶梯线"
    ),
    (
        3,
        "ganttPad",
        "Gantt Left Padding",
        "甘特图左边距",
        "75",
        "number"
    ),
    (
        3,
        "highlight",
        "Highlight with ==text==",
        "高亮 ==文字==",
        "true",
        "bool"
    ),
    (3, "sub", "Subscript", "下标", "true", "bool"),
    (3, "sup", "Superscript", "上标", "true", "bool"),
    (
        3,
        "emoji",
        "Emoji shortcodes and completion",
        "Emoji 简写和自动补全",
        "true",
        "bool"
    ),
    (
        3,
        "smartMode",
        "Smart punctuation",
        "智能标点",
        "Input",
        "Input/输入时转换|Render/渲染时转换"
    ),
    (
        3,
        "smartQuotes",
        "Smart quotes",
        "智能引号",
        "false",
        "bool"
    ),
    (
        3,
        "smartDash",
        "Smart dashes and ellipses",
        "智能破折号与省略号",
        "false",
        "bool"
    ),
    (
        3,
        "codeNumbers",
        "Code block line numbers",
        "代码块显示行号",
        "true",
        "bool"
    ),
    (
        3,
        "codeWrap",
        "Wrap long lines in code blocks",
        "代码块自动换行",
        "true",
        "bool"
    ),
    (
        3,
        "codeAutoTab",
        "Use Shift+Tab to auto indent selected code",
        "用 Shift+Tab 自动缩进选中的代码",
        "false",
        "bool"
    ),
    (
        3,
        "codeIndent",
        "Indent Size for Code",
        "代码缩进宽度",
        "4",
        "2|3|4|8|0/Tab"
    ),
    (
        3,
        "codeLang",
        "Default code language",
        "默认代码块语言",
        "",
        "text"
    ),
    (
        3,
        "codeApply",
        "Apply Default Code Language When",
        "应用默认代码语言的时机",
        "Both",
        "Both/两者|Menu/通过菜单或快捷键|Markdown/输入 Markdown 围栏|Never/从不"
    ),
    (
        3,
        "firstIndent",
        "Indent the first line of paragraphs",
        "段落首行缩进",
        "false",
        "bool"
    ),
    (
        3,
        "preserve",
        "Preserve single line breaks",
        "保留单个换行符",
        "true",
        "bool"
    ),
    (
        3,
        "exportBreak",
        "Preserve line breaks when exporting",
        "导出时保留单个换行符",
        "false",
        "bool"
    ),
    (
        3,
        "headingStyle",
        "Heading Style",
        "标题样式",
        "atx",
        "atx/atx (#)|setext/setext (=, -)"
    ),
    (
        3,
        "orderedStyle",
        "Ordered List",
        "有序列表",
        "Increment",
        "Increment/1. 2. 3. …|One/1. 1. 1. …"
    ),
    (3, "showBr", "Show <br/>", "显示 <br/>", "false", "bool"),
    (
        3,
        "bullet",
        "Unordered list marker",
        "无序列表符号",
        "-",
        "-|*|+"
    ),
    (
        4,
        "exportTheme",
        "Export theme",
        "导出主题",
        "Current",
        "Current/当前主题|GitHub|Gothic|Newsprint|Night|Pixyll|Whitey"
    ),
    (
        4,
        "pandoc",
        "Pandoc executable",
        "Pandoc 可执行文件路径",
        "",
        "text"
    ),
    (
        4,
        "page",
        "PDF page size",
        "PDF 页面大小",
        "A4",
        "A4|Letter/美国信纸|A5|A3|B5|Legal/美国法律纸|Custom/自定义"
    ),
    (
        4,
        "paperSize",
        "Custom width × height (mm)",
        "自定义宽 × 高（毫米）",
        "210 x 297",
        "text"
    ),
    (4, "landscape", "Landscape", "横向打印", "false", "bool"),
    (
        4,
        "margin",
        "Print margins (mm)",
        "页边距（毫米）",
        "20",
        "number"
    ),
    (
        4,
        "pageNumber",
        "Show PDF page numbers",
        "显示 PDF 页码",
        "true",
        "bool"
    ),
    (
        4,
        "pdfOutline",
        "Generate PDF outline",
        "生成 PDF 大纲",
        "true",
        "bool"
    ),
    (
        4,
        "pdfBreak",
        "Page break between top headings",
        "一级标题之间分页",
        "false",
        "bool"
    ),
    (
        4,
        "exportYaml",
        "Read export settings from YAML",
        "从 YAML 读取导出设置",
        "false",
        "bool"
    ),
    (4, "header", "PDF header", "PDF 页眉", "", "text"),
    (4, "footer", "PDF footer", "PDF 页脚", "", "text"),
    (
        4,
        "htmlImage",
        "Embed local images in HTML",
        "HTML 内嵌本地图片",
        "true",
        "bool"
    ),
    (
        4,
        "htmlSidebar",
        "Include an outline in styled HTML",
        "带样式的 HTML 包含侧边大纲",
        "false",
        "bool"
    ),
    (
        4,
        "appendHead",
        "Additional head markup",
        "追加到 head 的内容",
        "",
        "text"
    ),
    (
        4,
        "appendBody",
        "Additional body markup",
        "追加到 body 的内容",
        "",
        "text"
    ),
    (
        4,
        "openExport",
        "Open after export",
        "导出后打开",
        "false",
        "bool"
    ),
    (
        4,
        "imageFormat",
        "Export image format",
        "导出图片格式",
        "PNG",
        "PNG|JPEG"
    ),
    (
        4,
        "command",
        "Custom export program",
        "自定义导出程序",
        "",
        "text"
    ),
    (
        4,
        "exportLocation",
        "Default Folder for Exported File",
        "导出文件的默认文件夹",
        "Auto",
        "Auto/自动|Current Folder/当前文件夹|Custom/自定义"
    ),
    (
        4,
        "exportDirectory",
        "Custom location",
        "自定义目录",
        "",
        "text"
    ),
    (
        4,
        "revealExport",
        "Open exported file location",
        "打开导出文件所在的文件夹",
        "false",
        "bool"
    ),
    (
        4,
        "marginType",
        "Page margins",
        "页边距类型",
        "Uniform",
        "Uniform/统一|Normal/常规|Narrow/窄|Wide/宽|Custom/自定义"
    ),
    (4, "marginTop", "Margin Top", "上边距", "20", "number"),
    (4, "marginBottom", "Margin Bottom", "下边距", "20", "number"),
    (4, "marginLeft", "Margin Left", "左边距", "20", "number"),
    (4, "marginRight", "Margin Right", "右边距", "20", "number"),
    (
        4,
        "imageWidth",
        "Image width (px)",
        "图片宽度（像素）",
        "640",
        "number"
    ),
    (
        4,
        "imageFont",
        "Font size (px)",
        "文字大小（像素）",
        "24",
        "number"
    ),
    (
        4,
        "imageQuality",
        "Image quality",
        "图片质量",
        "Auto",
        "Auto/自动|Medium/中|High/高|Best/最佳"
    ),
    (
        4,
        "referenceDoc",
        "Style reference file",
        "参考样式文件",
        "",
        "text"
    ),
    (4, "epubCSS", "EPUB stylesheet", "EPUB 样式表", "", "text"),
    (4, "cover", "Cover image", "封面图像", "", "text"),
    (
        4,
        "chapterLevel",
        "Chapter level",
        "章节标题级别",
        "1",
        "1|2|3|4|5|6"
    ),
    (4, "pdfEngine", "PDF engine", "PDF 引擎", "xelatex", "text"),
    (
        4,
        "pandocTemplate",
        "Pandoc template",
        "Pandoc 模板",
        "",
        "text"
    ),
    (
        4,
        "pandocTarget",
        "Target format",
        "目标格式",
        "html5",
        "text"
    ),
    (4, "pandocExtra", "Extra arguments", "附加参数", "", "text"),
    (
        4,
        "standalone",
        "Standalone document",
        "独立文档",
        "false",
        "bool"
    ),
    (
        4,
        "markdownSpec",
        "Markdown format",
        "Markdown 格式",
        "commonmark",
        "commonmark|commonmark_x|gfm|markdown|markdown_strict|markdown_mmd|markdown_phpextra|markdown_github"
    ),
    (
        4,
        "markdownWrap",
        "Line wrap",
        "自动折行",
        "none",
        "auto/自动|none/从不|preserve/保留"
    ),
    (
        4,
        "markdownColumns",
        "Column width",
        "最大列宽",
        "72",
        "number"
    ),
    (
        4,
        "markdownEol",
        "End of line",
        "换行符",
        "native",
        "native/系统|lf|crlf"
    ),
    (
        4,
        "markdownIndent",
        "Indent",
        "缩进",
        "4",
        "2/每个制表符 2 个空格|3/每个制表符 3 个空格|4/每个制表符 4 个空格|8/每个制表符 8 个空格|preserve/保留制表符|custom/自定义"
    ),
    (
        4,
        "markdownAscii",
        "Only use ASCII",
        "只使用 ASCII 字符",
        "false",
        "bool"
    ),
    (
        4,
        "markdownRefs",
        "Use reference-style links",
        "使用引用式链接",
        "false",
        "bool"
    ),
    (
        4,
        "markdownLocation",
        "Footnotes and references location",
        "脚注和引用位置",
        "document",
        "document/文档末尾|section/当前章节末尾|block/当前顶级块末尾"
    ),
    (
        4,
        "markdownWebTex",
        "Convert TeX formulas to web images",
        "将 TeX 公式转换为网络图片",
        "false",
        "bool"
    ),
    (
        4,
        "pandocRaw",
        "Raw type",
        "原始内容类型",
        "Auto",
        "Auto/自动|html/HTML|latex/LaTeX|mediawiki/MediaWiki|markdown/Markdown|none/无"
    ),
    (
        4,
        "outputExtension",
        "File extension",
        "文件扩展名",
        "out",
        "text"
    ),
    (
        4,
        "commandArgs",
        "Command arguments",
        "命令参数",
        "",
        "text"
    ),
    (
        4,
        "customDestination",
        "Show Save File Dialog",
        "导出时选择路径",
        "File",
        "File/选择文件|Folder/选择文件夹|None/无需路径"
    ),
    (
        4,
        "showOutput",
        "Show command output",
        "显示命令输出",
        "false",
        "bool"
    ),
    (4, "author", "Default author", "默认作者", "", "text"),
    (4, "subject", "Default subject", "默认主题信息", "", "text"),
    (5, "theme", "Light theme", "浅色主题", "GitHub", "themes"),
    (5, "darkTheme", "Dark theme", "深色主题", "Night", "themes"),
    (
        5,
        "follow",
        "Follow system appearance",
        "跟随系统外观",
        "true",
        "bool"
    ),
    (
        5,
        "font",
        "Body font (empty uses theme)",
        "正文体（留空跟随主题）",
        "",
        "text"
    ),
    (
        5,
        "fontSize",
        "Font size (0 uses theme)",
        "字号（0 为主题默认值）",
        "0",
        "number"
    ),
    (
        5,
        "width",
        "Writing width in points (0 uses theme)",
        "写作区宽度（0 为主题默认值）",
        "0",
        "number"
    ),
    (
        5,
        "toolbar",
        "Show floating toolbar",
        "显示浮动工具栏",
        "false",
        "bool"
    ),
    (
        5,
        "wordCount",
        "Always show word count",
        "总是显示字数统计",
        "false",
        "bool"
    ),
    (
        5,
        "unit",
        "Word count unit",
        "字数统计单位",
        "Words",
        "Words/词|Characters/字符|Lines/行|Minutes/分钟"
    ),
    (
        5,
        "statusbar",
        "Show status bar",
        "显示状态栏",
        "false",
        "bool"
    ),
    (
        5,
        "magnify",
        "Allow magnification",
        "允许触控板缩放",
        "true",
        "bool"
    ),
    (
        5,
        "speed",
        "Reading speed (words per minute)",
        "阅读速度（每分钟字数）",
        "300",
        "number"
    ),
    (
        5,
        "collapsible",
        "Collapsible outline",
        "可折叠大纲",
        "true",
        "bool"
    ),
    (
        5,
        "outlineLevel",
        "Outline depth",
        "大纲显示层数",
        "6",
        "1|2|3|4|5|6"
    ),
    (
        5,
        "currentHeading",
        "Highlight current heading",
        "高亮当前标题",
        "true",
        "bool"
    ),
    (
        5,
        "sidebar",
        "Show Outline Panel by Default",
        "默认显示大纲面板",
        "false",
        "bool"
    ),
    (
        5,
        "themes",
        "Open themes folder",
        "打开主题文件夹",
        "",
        "action"
    ),
    (
        6,
        "locale",
        "Language",
        "语言",
        "System",
        "System/跟随系统|简体中文|English"
    ),
    (
        6,
        "launch",
        "On launch",
        "启动时",
        "Blank",
        "Blank/新建文档|Recent/上次打开的文件|Folder/上次打开的目录|Custom/指定文件夹|Restore/恢复上次的窗口"
    ),
    (
        6,
        "launchFolder",
        "Custom launch folder",
        "自定义启动文件夹",
        "",
        "text"
    ),
    (
        6,
        "quitLast",
        "Quit Milktown when last window is closed",
        "关闭最后一个窗口时退出 Milktown",
        "false",
        "bool"
    ),
    (
        6,
        "shortcuts-setup",
        "Custom shortcut keys",
        "自定义快捷键",
        "",
        "action"
    ),
    (5, "themes-gallery", "Get themes", "获取主题", "", "action"),
    (
        6,
        "zoom",
        "Default zoom",
        "默认缩放",
        "100",
        "80|90|100|110|125|150|175|200"
    ),
    (
        6,
        "top",
        "Always on top",
        "保持窗口在最前端",
        "false",
        "bool"
    ),
    (
        6,
        "inspectMenu",
        "Show Inspect Element in the context menu",
        "右键菜单显示“检查元素”",
        "false",
        "bool"
    ),
    (
        6,
        "open_support",
        "Open application data folder",
        "打开应用数据文件夹",
        "",
        "action"
    ),
    (
        6,
        "reset",
        "Reset preferences",
        "恢复默认设置",
        "",
        "action"
    ),
    (
        6,
        "autoUpdate",
        "Check for updates automatically",
        "自动检查更新",
        "true",
        "bool"
    ),
    (
        6,
        "check-update",
        "Check for Updates",
        "检查更新",
        "",
        "action"
    ),
];
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Prefs {
    values: BTreeMap<String, String>,
    pub system_zh: bool,
}
impl Prefs {
    pub fn load(zh: bool) -> Self {
        Self {
            values: read_json(&root().join("Preferences.json")).unwrap_or_default(),
            system_zh: zh,
        }
    }
    pub fn zh(&self) -> bool {
        match self.get("locale") {
            "English" => false,
            "简体中文" => true,
            _ => self.system_zh,
        }
    }
    pub fn tr<'s>(&self, en: &'s str, zh: &'s str) -> &'s str {
        if self.zh() { zh } else { en }
    }
    pub fn get(&self, k: &str) -> &str {
        self.values.get(k).map(String::as_str).unwrap_or_else(|| {
            SETTINGS
                .iter()
                .find(|s| s.key == k)
                .map_or("", |s| s.default)
        })
    }
    pub fn on(&self, k: &str) -> bool {
        self.get(k) == "true"
    }
    pub fn number(&self, k: &str) -> usize {
        self.get(k).parse::<usize>().unwrap_or(0).min(10000)
    }
    pub fn set(&mut self, k: &str, v: impl ToString) {
        self.values.insert(k.into(), v.to_string());
    }
    pub fn save(&self) -> io::Result<()> {
        write_json(&root().join("Preferences.json"), &self.values)
    }
    pub fn scoped(&self, id: &str) -> Self {
        let mut effective = self.clone();
        let prefix = format!("export.{id}.");
        for (key, value) in &self.values {
            if let Some(field) = key.strip_prefix(&prefix)
                && SETTINGS.iter().any(|s| s.group == 4 && s.key == field)
            {
                effective.set(field, value);
            }
        }
        effective
    }
    pub(crate) fn clear_export(&mut self, id: &str) {
        let prefix = format!("export.{id}.");
        self.values.retain(|key, _| !key.starts_with(&prefix));
    }
    pub fn reset(&mut self) {
        self.values.clear()
    }
    pub fn auto_pair(&self, token: &str) -> bool {
        match token {
            "$" => self.on("pairMarkdown") && self.on("math"),
            "=" => self.on("pairMarkdown") && self.on("highlight"),
            "^" => self.on("pairMarkdown") && self.on("sup"),
            "*" | "_" | "`" | "~" => self.on("pairMarkdown"),
            _ => self.on("pair"),
        }
    }
    pub fn code_language(&self, typed: bool) -> &str {
        if !matches!(self.get("codeApply"), "Both")
            && self.get("codeApply") != if typed { "Markdown" } else { "Menu" }
        {
            return "";
        }
        let code = self.get("codeLang").trim();
        let language = if code == "Last Used" {
            self.get("lastCodeLang")
        } else {
            code
        };
        if language.len() > 96 || language.contains(['`', '~', '\n', '\r']) {
            ""
        } else {
            language
        }
    }
    pub fn code_indent(&self) -> usize {
        self.number("codeIndent").min(16)
    }
    pub fn code_tab_stop(&self) -> usize {
        match self.code_indent() {
            0 => 4,
            n => n,
        }
    }
    pub fn image_copy_target(&self) -> Option<&str> {
        match self.get("images") {
            "Current" => Some("./"),
            "Assets" => Some("./assets"),
            "Document" => Some("./${filename}.assets"),
            "Copy" => Some(self.get("imageFolder")),
            _ => None,
        }
    }
    pub fn image_template(&self) -> &str {
        self.image_copy_target()
            .unwrap_or_else(|| self.get("imageFolder"))
    }
    pub fn indent_size(&self, code: bool) -> usize {
        if code {
            self.code_indent()
        } else {
            self.number("indent").min(16)
        }
    }
    pub fn extensions(&self) -> crate::markdown::Extensions {
        crate::markdown::Extensions {
            latex: self.on("latexDelimiters"),
            code_math: self.on("codeMath"),
            alerts: self.on("alerts"),
            auto_links: self.on("autoLinks"),
        }
    }
    pub fn features(&self) -> Features {
        Features {
            math: self.on("math"),
            legacy_math: self.on("legacyMath"),
            highlight: self.on("highlight"),
            sub: self.on("sub"),
            sup: self.on("sup"),
            emoji: self.on("emoji"),
            br: self.on("showBr"),
            quotes: self.get("smartMode") == "Render" && self.on("smartQuotes"),
            dashes: self.get("smartMode") == "Render" && self.on("smartDash"),
        }
    }
    pub fn theme(&self, dark: bool) -> &str {
        self.get(if self.on("follow") && dark {
            "darkTheme"
        } else {
            "theme"
        })
    }
    pub fn themes() -> Vec<String> {
        let mut names = THEMES.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut files = Vec::new();
        for entry in fs::read_dir(root().join("Themes"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let p = entry.path();
            if p.extension().is_some_and(|e| e == "css")
                && let Some(s) = p.file_stem().and_then(|s| s.to_str())
                && !s.ends_with(".user")
                && s != "base.user"
                && !s.starts_with('.')
                && !names.iter().any(|n| n.eq_ignore_ascii_case(s))
            {
                files.push(s.to_owned())
            }
        }
        files.sort();
        names.extend(files);
        names
    }
    pub fn display(&self, setting: &Setting) -> String {
        let v = self.get(setting.key);
        if let Some(p) = setting
            .choices
            .split('|')
            .find(|p| p.split('/').next() == Some(v))
            && let Some((en, zh)) = p.split_once('/')
        {
            return self.tr(en, zh).into();
        }
        v.to_owned()
    }
    pub fn cycle(&mut self, s: &Setting) {
        let old = self.get(s.key);
        let values = match s.choices {
            "themes" => Self::themes(),
            "bool" => vec!["true".into(), "false".into()],
            other => other
                .split('|')
                .map(|v| v.split('/').next().unwrap_or("").to_owned())
                .collect(),
        };
        let next = values
            .iter()
            .position(|v| v == old)
            .map_or(0, |i| (i + 1) % values.len());
        self.set(s.key, &values[next])
    }
}
