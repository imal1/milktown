# Milktown

面向 Apple Silicon Mac 的原生 Markdown 编辑器。以 Typora 1.14.18（7793）的 macOS 操作为参考，独立编写界面、编辑内核、图标和示例。当前覆盖范围与仍需实机确认的差异见[功能对照](docs/功能对照.md)、[验收报告](docs/验收报告.md)与[人工复核清单](docs/人工复核清单.md)；原 Tauri v1 版本保留在 `v1` 分支，交接记录、词汇表、架构决策与升级指南见[v1 交接与经验](docs/v1-交接与经验.md)、[领域词汇表](docs/领域词汇表.md)、[架构决策记录](docs/架构决策记录.md)及[迁移升级说明](docs/迁移升级说明.md)。

## 打开应用

从 [GitHub Releases](https://github.com/imal1/milktown/releases/latest) 下载 `Milktown-arm64.zip`，解压后将 `Milktown.app` 拖到「应用程序」。从 v1 或 v2.0.0 升级时请先保存需要的草稿。新版从独立的数据目录启动，不导入旧设置、会话或恢复副本。已保存的 Markdown 文稿可直接打开。详见[迁移升级说明](docs/迁移升级说明.md)。

构建产物位于 `dist/Milktown.app`，签名应用压缩包为 `dist/Milktown-arm64.zip`，独立源码包为 `dist/Milktown-source.zip`。在项目根目录可直接打开测试文稿。

```sh
open -a "$PWD/dist/Milktown.app" "$PWD/fixtures/writing.md"
```

在「帮助」菜单中打开使用指南、Markdown 语法或快捷键速查。按 `⌘ /` 切换源码，按 `⌘ ,` 打开七组偏好设置。

按 `⌥ ⌘ /` 或选择「显示 → 原文对照」，可只读查看进入时的文稿快照，包括未保存的修改和无名草稿。宽窗口左侧显示排版，右侧显示带连续行号的 Markdown 原文。两栏按顶层块对齐，滚动和悬停高亮同步。窗口较窄时，每个块上方显示排版，下方显示原文。

- 在原文中跨段拖选，按 `⌘ C` 复制 Markdown，复制内容不含行号和对齐留白。
- 双击任一侧回到写作视图的对应位置。按 `⌘ /` 带着原文选区进入源码模式。
- 按 `Esc` 或再次按 `⌥ ⌘ /` 恢复进入前的写作位置和选区。退出后快照会被丢弃，再次进入时显示最新正文。

对照期间，自动保存、异常恢复与外部变更保护继续生效。已加载的网络图片会直接复用，其余网络图片保持占位。

按 `⇧ ⌘ L` 切换侧边栏，按 `⌃ ⌘ 1` 打开大纲，按 `⌃ ⌘ 2` 打开文档列表，按 `⌃ ⌘ 3` 打开文档树。按左右键折叠、展开或进入子目录，按上下键选择，回车打开，输入文件名筛选。按 Esc 回到正文。`⇧ ⌘ O` 快速打开，`⇧ ⌘ F` 在文件夹中查找。文件名下列出命中行，可展开其余行。点按高亮词会跳转到对应位置。

`fixtures/special.md` 演示公式和四类图表，`fixtures/math.md` 用于检查编号和交叉引用。在 Markdown 偏好设置中启用 Physics 后打开 `fixtures/physics.md`，可检查微分、算符和自定义宏。

构建目标为 macOS 12.0 或更新系统、arm64、Metal。默认使用本机临时签名（ad hoc），未做 Apple 公证。下载到另一台 Mac 的压缩包可能受到 Gatekeeper 限制。发布者可用 `SIGN_IDENTITY` 指定自己的签名证书。

## 从源码构建

需要 Apple Silicon Mac、Xcode Command Line Tools（含 Swift、Clang、macOS SDK）、Python 3.9 或更新版本、rustup。`rust-toolchain.toml` 固定 Rust 1.101.0。项目使用 Cargo.lock 固定 Rust 依赖，以 `assets/resources.lock` 固定内置库与字体的 SHA-256。首次**构建**需要下载这些依赖。

```sh
bash scripts/build.sh --zip
```

默认并行度为 7，可用 `CARGO_BUILD_JOBS` 调整。脚本会编译程序、生成图标、校验并压缩静态资源、组装签名，再解压验证应用包并生成源码包。正式交付以 `dist` 里的应用为准。链接器输出的中间二进制未签名。若未指定 `--zip`，只更新本机应用。`dist/verified.json` 记录整个签名包的文件长度和、架构、最低系统版本、库依赖、主程序散列和语言统计。每次均检查完整签名应用的所有常规文件长度之和小于 10,000,000 字节，同时要求自研产品代码中 Rust 有效行数和字节数各自严格高于 60%。任一项越界都会使构建失败。

`tools/glyphs.rs` 在压缩前对 New Computer Modern 数学字形路径的坐标差值编码，`src/glyphs.rs` 在需要相应字形时解码。每次构建都用同一解码器对所有原始脚本做逐字节回读检查，再交由系统 LZMA 压缩。

下载缓存位于 `target/downloads` 和 Cargo 缓存。依赖齐全后，设置 `CARGO_NET_OFFLINE=true` 可阻止 Cargo 更新网络索引。应用内的编辑、代码高亮、公式、图表、主题和内置导出无需联网。只有用户选择的远程内容、外部服务或链接需要相应的网络环境。

## 验证

```sh
bash scripts/test.sh
# 在装有 Typora 1.14.18 的 Mac 上可单独核对菜单
python3 tools/menu_check.py --reference /Applications/Typora.app
bash scripts/reproduce.sh --existing
bash scripts/capture.sh
bash scripts/compare.sh --download
bash scripts/bench.sh
python3 tools/acceptance.py
```

`test.sh` 默认重建应用。`--existing` 可在调试时复用已有应用，源码更新后应重新构建再验收。脚本要求有图形登录会话和 Metal 设备，使用独立数据目录与测试剪贴板。历史版本测试需要支持 NSFileVersion 的本地卷。它会运行 rustfmt、Clippy、Rust 编辑内核和 GPUI 交互测试，在拒绝向外建立 IP 连接的沙盒内检查启动、AppKit 窗口和离屏导出，再用 PDFKit 读取输出。同版原版已安装时，可设置 `MILKTOWN_REFERENCE=/Applications/Typora.app` 同时校验[菜单核对清单](docs/菜单核对.md)的 301 个文案键和路由标识（仅核对标识与映射，不代表每项菜单功能都有交互测试）。测试时通过 `MILKTOWN_PANDOC` 指定外部 Pandoc 的绝对路径，或让脚本从 PATH 查找。找不到时明确跳过这部分测试。

`reproduce.sh` 在新的目录里解开独立源码包，复用 Cargo 和静态依赖下载缓存，重新编译并逐文件比较签名应用，最后对两个 ZIP 分别进行字节比较。省略 `--existing` 会先重建当前目录。此验证限定本机同一 SDK、工具链和临时签名。`dist/reproduction.json` 保存摘要。

`capture.sh` 使用 gpui-fast 自带的离屏 Metal 目标，输出 PNG 和相应的行布局。无需桌面截屏权限。各脚本默认把报告写入 `target/checks`，可用 `BB_THREAD_STORAGE` 指定其他输出目录。`tests.xml` 为 JUnit 报告。`frames` 包含两种语言、六套主题、各组偏好、表格及窄窗口场景。离屏画面不包含系统菜单栏、红黄绿按钮等 AppKit 装饰。历史版本样张中的文稿缩略窗口由 GPUI 绘制。`menus.json` 记录系统实际创建的双语 NSMenu 静态项和快捷键。

`compare.sh --download` 仅在做视觉对照时下载 Typora 官方帮助截图、六套主题图库样张和四张旧版表格样张，并核对 SHA-256。原图缓存到检查目录下的 `reference`，相同版本复测可断网运行。已有原图时可依次传入偏好设置、浮动工具栏、大纲、代码块、字数弹窗、文件树、最近位置菜单、快速打开、全局搜索、历史版本、1.14 右键段落菜单、目录、查找栏、PDF 导出面板、Markdown、图像、编辑器、公式、通用和外观偏好页、1.13 语法偏好与重新载入提示、1.12 窄窗正文、Markdown 导出面板的 PNG 路径。快速打开图片同时用来检查左侧文档列表。完整核对二十三张帮助图片时还需备好 `reference/themes` 下的 `github-recent.webp`、`gothic-recent.webp`、`newsprint-recent.webp`、`night-recent.webp`、`pixyll-recent.webp`、`whitey-recent.webp`，以及 `reference/tables` 下的 `Gothic.png`、`Newsprint.png`、`Night.png`、`Pixyll.png`。测量结果位于 `comparison`。样本覆写前请先保存需要的历史结果。详见[验收报告](docs/验收报告.md)。

签名前会在应用包中记录产品源码及构建输入的摘要。`scripts/bench.sh` 在独立目录运行固定文稿和八组压力测试。完成测试、离屏绘制、局部对照和性能测试后，`tools/acceptance.py` 会检查主程序散列及各项报告的构建标识，生成 `dist/验收报告.md` 和 `dist/Milktown-checks.zip`。后者包含生成的画面、布局、导出样本及检查明细，不含 Typora 原图。加 `--record` 可同步更新源码文档中的测量结果。

### 全项目行覆盖率

在上述开发环境中另需 Node.js 24 或更新版本、npm 和 Pandoc。先安装项目指定工具链对应的 LLVM 工具，再运行覆盖率检查。已有本次源码构建的签名包时可用 `bash scripts/coverage.sh --existing`。

```sh
rustup component add llvm-tools-preview
bash scripts/coverage.sh
```

检查复用 `scripts/test.sh`、离屏截图和性能测试场景，分别用 Rust LLVM、Apple Clang 采集应用和原生桥接层的执行记录，并用 Istanbul 记录离屏 WKWebView 实际运行的脚本。只有测试用调试构建会插桩。签名包、离线可复现构建、视觉对照和正式性能数据仍按原流程独立验证。

统计范围与自研产品一致，涵盖 `src/**/*.rs`（含应用入口）、`native/` 和 `assets/*.js`。Rust 以应用二进制的可执行行清单为准，原生代码以未启用 WebKit 测试钩子的编译结果为准。合并测试和验收程序执行到的产品行时，逐个二进制导出并按文件行号去重，同一行只计一次。测试本身、构建工具、第三方库和不含可执行行的声明或样式不计入分母。这项门禁统计产品可执行行覆盖率，功能检查范围另以[功能对照](docs/功能对照.md)与 `tests.xml` 为准。全项目和原文对照模块（`src/editor/plain_compare.rs`、`src/layout/compare.rs` 及其同名子目录）各自要求行覆盖率至少为 98%，以未取整的行数判断。缺失源码记录、空报告或任一项未达标都会导致失败。

在 `target/checks/coverage` 查看 `summary.txt`、合并后的 `lcov.info` 和按文件列出的未覆盖行 `missing.json`。设置了 `BB_THREAD_STORAGE` 时使用该目录下的 `coverage`。GitHub Actions 对所有拉取请求和 `main` 的推送执行验收与覆盖率检查，也可手动运行。

## 数据与扩展

- 可设置启动时打开指定文件夹，或恢复上次退出前的窗口和标签。macOS 系统偏好允许重新打开窗口时也会恢复。启用最近记录后，窗口恢复数据保存在 `Session.json`，只记路径、窗口布局、光标、选区和显示模式。清除最近文件会清空已记录的会话。
- 配置和最近文件分别保存在 `~/Library/Application Support/Milktown/Preferences.json` 和 `Recent.json`。异常退出时的恢复副本位于同目录的 `Recovery`。这些副本可能包含未保存的正文。使用独立的 `MILKTOWN_HOME` 环境变量可以隔离测试数据。
- 在「偏好设置 → Markdown」里打开 LaTeX 数学定界符后，可用 [latex.md](fixtures/latex.md) 检查 `\( ... \)` 和 `\[ ... \]`。已打开的文稿会出现「重新载入」提示。点按后重新解析内存里的 Markdown，保留未保存的编辑和原有定界符。
- 在「主题 → 打开主题文件夹」中放置 CSS。可使用 `base.user.css`、主题名对应的 `.user.css` 或自定义主题。将 [Numbering.css](fixtures/Numbering.css) 放入主题文件夹并选用 Numbering，打开[标题示例](fixtures/headings.md) 即可试用正文、目录、大纲的独立编号。编号不会写入 Markdown。支持的原生排版属性见功能对照。
- 在「偏好设置 → 导出」中点按加号，从模板建立新的导出项。可为同一格式保留多套选项。列表里的上下箭头、铅笔和减号会同步调整「文件 → 导出」菜单，前四个固定项只可修改设置。「通用」中可指定默认保存位置和 [Pandoc](https://pandoc.org/) 路径。
- 内嵌视频支持 WebVTT 和 SRT 字幕轨。点按播放后可从字幕菜单切换语言。使用 `scripts/capture.sh` 会在临时目录生成静音测试片，并用 [captions.md](fixtures/captions.md) 检查中英字幕和关闭字幕的实际画面。
- PDF、HTML、PNG、JPEG 和打印使用系统 WebKit 离屏排版及系统图像、PDF 服务。PDF 支持逐边设置毫米页距、横向、分页、页眉页脚、大纲和元数据。图片的宽度和字号以逻辑像素指定，输出分辨率还取决于质量和图像面积。
- Word、OpenDocument、EPUB、LaTeX、RTF、reStructuredText、MediaWiki、Textile、OPML、RevealJS 等转换使用独立安装的 Pandoc。LaTeX PDF 还需指定本机的 PDF 引擎。RevealJS 演示文稿的播放资源由 Pandoc 模板配置。
- 自定义导出程序从标准输入读取 Markdown，请指定可信程序的绝对路径。应用逐个传入参数，可用引号组合含空格的参数，不调用 shell 拼接命令。支持 `${currentPath}`、`${currentFileName}`、`${currentFileFullName}`、`${currentFolder}`、`${outputPath}`、`${outputFileName}`、`${outputFileFullName}`、`${today}`。文件模式默认追加临时输出路径，成功后才替换目标文件。文件夹模式传入选中目录，目录内容由程序管理。无需路径模式可在执行后显示标准输出。文稿不能设置可执行程序或改写命令参数。
- 图片上传可使用自定义命令、iPic、uPic、PicGo-Core、PicGo、PicList 或 Upgit，需要另行安装并配置对应工具。PicGo 和 PicList 通过本机 HTTP 服务上传，默认端口 36677。自定义命令接收图片路径列表，标准输出最后几行按顺序各返回一个网址。支持在参数中使用 `${filename}` 和 `${filepath}`，不经过 shell。文稿指定上传时默认需要确认，除非已启用自动上传。
- 使用 `typora-copy-images-to` 指定图片目录或 `upload`。`typora-root-url` 指定斜线开头的图片路径基准。相对路径默认可在文稿目录内复制，指向其他目录和经过符号链接的目标需要确认。网络图片仅在启用加载网络图片时显示和下载，单张网络图片上限 64 MB。
- 内置库、字体和直接或间接依赖的许可说明可从帮助菜单查看。资源打包器位于 `tools/resources.py`。

## 代码入口

`src/main.rs` 管理应用生命周期，`src/editor.rs` 和 `src/editor/` 处理窗口交互。`src/document.rs` 以 Ropey 保存原始 Markdown 和选择范围，`src/markdown.rs` 生成带源码范围的解析结果。`src/layout.rs`、`src/paint.rs` 与 `src/media.rs` 负责 gpui-fast 排版和绘制。`src/storage.rs` 处理文件、编码、恢复与冲突。`src/export.rs` 负责导出结构。`native/` 接入 AppKit、AVFoundation、Core Text 等系统服务和离屏 WebKit。`assets/offscreen.js` 处理特殊内容、样式度量及导出，编辑区不嵌入浏览器。

