// Compare a public 2x preferences screenshot with the matching GPUI content
// view. Keep all reference pixels in the test output, outside the app.
import AppKit
import ImageIO

struct Picture {
    let frame: CGImage
    let raw: [UInt8]
    init(_ name:String, window:Bool, pixels:(Int,Int)=(1440,960),panel:(Int,Int)?=nil) {
        let url = URL(fileURLWithPath:name)
        guard let src=CGImageSourceCreateWithURL(url as CFURL,nil),
              let image=CGImageSourceCreateImageAtIndex(src,0,nil) else { fatalError("Unreadable \(name)") }
        if let (x,y)=panel {
            frame=image.cropping(to:CGRect(x:x,y:y,width:pixels.0,height:pixels.1))!
        } else if window {
            precondition(image.width==pixels.0+224 && image.height==pixels.1+224)
            frame=image.cropping(to:CGRect(x:112,y:76,width:pixels.0,height:pixels.1))!
        } else {
            frame=image
        }
        let w=frame.width, h=frame.height
        precondition(w==pixels.0 && h==pixels.1,"The capture should be 2x with the same content region")
        let ctx=CGContext(data:nil,width:w,height:h,bitsPerComponent:8,bytesPerRow:w*4,
            space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
        ctx.draw(frame,in:CGRect(x:0,y:0,width:w,height:h))
        raw=Array(UnsafeBufferPointer(start:ctx.data!.assumingMemoryBound(to:UInt8.self),count:w*h*4))
    }
    func bounds(_ r:[Int],_ criterion: (Int,Int,Int)->Bool) -> [Double] {
        var left=frame.width, right=0, top=frame.height, bottom=0
        for y in (r[1]*2)..<(r[3]*2) {
            for x in (r[0]*2)..<(r[2]*2) {
                let i = (y*frame.width+x)*4
                if criterion(Int(raw[i]),Int(raw[i+1]),Int(raw[i+2])) {
                    left=min(left,x);top=min(top,y);right=max(right,x+1);bottom=max(bottom,y+1)
                }
            }
        }
        if right<=left || bottom<=top {
            FileHandle.standardError.write(Data("Could not detect the requested feature in \(r).\n".utf8))
            exit(1)
        }
        return [left,top,right-left,bottom-top].map {Double($0)/2}
    }
}
let args=CommandLine.arguments
var source=Picture(args[1],window:true)
var editor=Picture(args[2],window:false)
let output=URL(fileURLWithPath:args[3])
try FileManager.default.createDirectory(at:output,withIntermediateDirectories:true)
let reference=NSBitmapImageRep(cgImage:source.frame)
try reference.representation(using:.png,properties:[:])!.write(to:output.appendingPathComponent("reference.png"))
let dark:(Int,Int,Int)->Bool = {r,g,b in max(max(r,g),b)<189}
let blue:(Int,Int,Int)->Bool = {r,g,b in b>192 && b-r>125 && g<180}
let gray:(Int,Int,Int)->Bool = {r,g,b in max(max(r,g),b)<232}
let control:(Int,Int,Int)->Bool = {r,g,b in max(max(r,g),b)<241}
var checks = [[String:Any]]()
func measure(_ label:String,_ rect:[Int],_ criterion:(Int,Int,Int)->Bool, axes:[Int]=[0,1,2,3]){
    let one=source.bounds(rect,criterion)
    let two=editor.bounds(rect,criterion)
    let distances=axes.map{abs(one[$0]-two[$0])}
    print(label,one,two)
    checks.append(["label":label,"reference":one,"rendered":two,"delta":distances,"axes":axes])
}
measure("搜索框",[10,31,175,70],dark)
measure("选中的类别",[5,79,180,121],gray)
measure("分隔线",[181,20,203,465],gray)
measure("默认扩展名",[225,38,697,69],control)
measure("自动保存框",[228,112,248,134],dark)
measure("记录最近位置",[225,169,250,208],blue)
measure("清除最近项目",[227,202,441,238],gray)
measure("文件夹下拉框",[487,262,704,296],control)
measure("显示隐藏文件",[225,390,250,417],blue)
measure("文件树下拉框",[296,414,569,441],control)
measure("配置按钮",[571,438,685,463],gray)
let data=try JSONSerialization.data(withJSONObject: checks,options:[.prettyPrinted,.sortedKeys])
try data.write(to:output.appendingPathComponent("preferences.json"))


// Geometry-only comparisons use original fixtures with matching line counts.
// Compare text positions, never pixel similarity across different prose.
if args.count>=7 {
    func crop(_ pic:Picture,_ r:CGRect,_ name:String) throws {
        let content=pic.frame.cropping(to:r)!
        let rep=NSBitmapImageRep(cgImage:content)
        try rep.representation(using:.png,properties:[:])!.write(to:output.appendingPathComponent(name+".png"))
    }
    func report(_ name:String) throws {
        let json=try JSONSerialization.data(withJSONObject:checks,options:[.prettyPrinted,.sortedKeys])
        try json.write(to:output.appendingPathComponent(name+".json"))
    }
    checks.removeAll()
    let frames=URL(fileURLWithPath:args[6])
    source=Picture(args[4],window:true,pixels:(2282,1420))
    editor=Picture(frames.appendingPathComponent("tools.png").path,window:false,pixels:(2282,1420))
    let toolbarRect=CGRect(x:798,y:1308,width:804,height:108)
    try crop(source,toolbarRect,"toolbar-reference")
    try crop(editor,toolbarRect,"toolbar-rendered")
    let border:(Int,Int,Int)->Bool = {r,g,b in max(max(r,g),b)<231}
    let ink:(Int,Int,Int)->Bool = {r,g,b in max(max(r,g),b)<222}
    measure("浮动条",[390,657,810,707],border)
    measure("段落选择",[420,667,487,688],ink)
    measure("左分隔线",[503,666,511,690],ink)
    measure("粗体",[517,666,538,690],ink)
    measure("斜体",[546,666,566,690],ink)
    measure("代码",[574,666,596,690],ink)
    measure("链接",[604,666,627,690],ink)
    measure("中分隔线",[632,666,641,690],ink)
    measure("图片",[643,666,667,690],ink)
    measure("引用",[673,666,699,690],ink)
    measure("列表",[703,666,736,690],ink)
    measure("右分隔线",[740,666,750,690],ink)
    measure("更多",[753,666,772,690],ink)
    try report("toolbar")
    checks.removeAll()
    source=Picture(args[5],window:true,pixels:(2058,1256))
    editor=Picture(frames.appendingPathComponent("outline.png").path,window:false,pixels:(2058,1256))
    let outlineRect=CGRect(x:68,y:105,width:495,height:671)
    try crop(source,outlineRect,"outline-reference")
    try crop(editor,outlineRect,"outline-rendered")
    measure("大纲标题",[100,25,220,56],ink)
    let separator:(Int,Int,Int)->Bool = {r,g,b in max(max(r,g),b)<240}
    measure("栏分割线",[319,64,335,570],separator)
    for i in 0...14{
        let y=Int(round(77.0+Double(i)*28.8))
        measure("大纲第\(i+1)行",[30,y-11,282,y+13],ink)
    }
    measure("二级标题",[350,65,622,101],ink)
    measure("标题分隔线",[350,101,1006,107],separator)
    measure("三级标题",[350,116,771,159],ink)
    for i in 0...5{
        let y=Int(175+25*i+(i>=3 ? 13:0))
        measure("正文第\(i+1)行",[351,y-3,1004,y+20],ink,axes:[1,3])
    }
    measure("下一个标题",[350,349,605,390],ink)
    measure("代码框",[996,450,1005,605],separator)
    try report("outline")
    if args.count>=8 {
        checks.removeAll()
        source=Picture(args[7],window:true,pixels:(1436,662))
        editor=Picture(frames.appendingPathComponent("code.png").path,window:false,pixels:(1436,662))
        let codeRect=CGRect(x:46,y:133,width:1344,height:478)
        try crop(source,codeRect,"code-reference")
        try crop(editor,codeRect,"code-rendered")
        measure("代码框",[23,61,695,267],separator)
        measure("行号分隔线",[54,76,60,263],border)
        let codeInk:(Int,Int,Int)->Bool = {r,g,b in min(min(r,g),b)<200}
        for i in 0...7{
            let y=84+22*i
            measure("行号 \(i+1)",[35,y,51,y+19],ink)
            if i != 2 && i != 6 {
                measure("代码第 \(i+1) 行",[62,y,683,y+19],codeInk)
            }
        }
        let blueStroke:(Int,Int,Int)->Bool = {r,g,b in b>200 && b-r>100 && g<185}
        measure("语言输入框",[518,267,680,295],blueStroke)
        measure("语言名",[536,274,657,288],dark)
        try report("code")
    }
    if args.count>=9 {
        checks.removeAll()
        // The public word count reference is already cropped and predates
        // the 1.14 toolbar. Compare inside the panel in its own coordinates.
        source=Picture(args[8],window:false,pixels:(282,280),panel:(535,29))
        editor=Picture(frames.appendingPathComponent("stats.png").path,window:false,pixels:(282,280),panel:(1704,60))
        let statsRect=CGRect(x:0,y:0,width:282,height:280)
        try crop(source,statsRect,"stats-reference")
        try crop(editor,statsRect,"stats-rendered")
        let wordInk:(Int,Int,Int)->Bool = {r,g,b in max(r,g,b)<145}
        let lightInk:(Int,Int,Int)->Bool = {r,g,b in max(r,g,b)<200}
        for (name,y) in [("分钟",9),("行",26),("词",43),("字符",60),("选区词",106),("选区字符",123)] {
            measure(name+"数值",[16,y-3,55,y+11],wordInk)
            measure(name+"单位",[56,y-3,135,y+11],wordInk)
        }
        measure("默认单位标记",[2,40,16,54],wordInk)
        measure("选区标题",[12,84,128,101],lightInk)
        try report("stats")
    }
    if args.count>=11 {
        checks.removeAll()
        source=Picture(args[9],window:false,pixels:(522,886),panel:(24,20))
        editor=Picture(frames.appendingPathComponent("tree.png").path,window:false,pixels:(522,886),panel:(0,0))
        // Compare below the system-provided window controls.
        let treeRect=CGRect(x:0,y:52,width:522,height:834)
        try crop(source,treeRect,"tree-reference")
        try crop(editor,treeRect,"tree-rendered")
        measure("列表按钮",[6,27,34,55],dark)
        measure("文件标题",[50,27,202,55],dark)
        measure("搜索按钮",[224,27,257,55],dark)
        measure("根目录图标",[10,63,31,87],dark)
        measure("根目录名",[32,63,179,87],dark)
        for i in 0...8 {
            let y=105+30*i
            if i != 1 && i<7 {
                measure("展开指示 \(i+1)",[21,y-11,31,y+11],dark)
            }
            measure("文件图标 \(i+1)",[31,y-11,46,y+11],dark)
            measure("文件名称 \(i+1)",[47,y-11,223,y+11],dark)
        }
        measure("新建按钮",[4,413,24,438],dark)
        measure("当前目录",[36,413,205,438],dark)
        measure("操作按钮",[210,413,232,438],dark)
        measure("切换列表",[235,413,256,438],dark)
        try report("tree")
        checks.removeAll()
        source=Picture(args[10],window:false,pixels:(592,510),panel:(8,5))
        editor=Picture(frames.appendingPathComponent("recent.png").path,window:false,pixels:(592,510),panel:(8,372))
        let panelRect=CGRect(x:0,y:0,width:592,height:510)
        try crop(source,panelRect,"recent-reference")
        try crop(editor,panelRect,"recent-rendered")
        measure("操作标题",[4,3,160,24],dark)
        measure("关闭按钮",[270,3,292,24],dark)
        for i in 0...4 {
            let y=41+24*i
            measure("操作 \(i+1)",[11,y-10,220,y+10],dark)
        }
        measure("排序标题",[4,152,101,178],dark)
        measure("最近位置标题",[4,182,198,205],dark)
        measure("目录名一",[32,207,149,227],dark)
        measure("目录名二",[32,231,149,252],dark)
        let pin:(Int,Int,Int)->Bool = {r,g,b in b>160 && b-r>60 && r<155}
        measure("固定按钮",[252,211,272,228],pin)
        measure("当前目录标记",[272,230,292,252],pin)
        try report("recent")
    }
    if args.count>=12 {
        checks.removeAll()
        source=Picture(args[11],window:true,pixels:(1576,806))
        editor=Picture(frames.appendingPathComponent("quick.png").path,window:false,pixels:(1576,806))
        let quickRect=CGRect(x:388,y:52,width:840,height:552)
        try crop(source,quickRect,"quick-reference")
        try crop(editor,quickRect,"quick-rendered")
        measure("输入框",[197,29,611,61],border)
        measure("查询文字",[202,34,245,55],dark,axes:[0,1,3])
        measure("最近文件标题",[212,61,495,79],dark)
        measure("文件结果标题",[212,241,495,258],dark)
        for (i,y) in [84,124,164,204,265].enumerated(){
            // The five test paths are synthetic. Compare their origins and
            // baseline spacing without assuming the same home directory.
            measure("结果标题 \(i+1)",[212,y-3,603,y+15],dark,axes:[0,1,3])
            measure("结果路径 \(i+1)",[212,y+15,603,y+29],dark,axes:[0,1,3])
        }
        try report("quick")
        // The article list is also visible to the left of the quick-open dialog.
        // Crop before the shadow and compare the first four article rows.
        let listURL=frames.appendingPathComponent("articles.png")
        if FileManager.default.fileExists(atPath:listURL.path) {
            checks.removeAll()
            editor=Picture(listURL.path,window:false,pixels:(1576,806))
            let listRect=CGRect(x:0,y:50,width:356,height:756)
            try crop(source,listRect,"articles-reference")
            try crop(editor,listRect,"articles-rendered")
            measure("列表标题",[45,28,155,52],dark)
            for i in 0...3 {
                let y=60+i*88
                measure("文件标题 \(i+1)",[15,y+10,178,y+33],dark,axes:[0,1,3])
                for line in 0...1 {
                    let top=y+36+line*18
                    measure("摘要 \(i+1).\(line+1)",[15,top,178,top+18],dark,axes:[0,1])
                }
                if i<3 {measure("分隔线 \(i+1)",[1,y+84,167,y+91],{r,g,b in max(max(r,g),b)<245})}
            }
            try report("articles")
        }
    }
    if args.count>=13 {
        checks.removeAll()
        source=Picture(args[12],window:true,pixels:(1826,1086))
        editor=Picture(frames.appendingPathComponent("global.png").path,window:false,pixels:(1826,1086))
        let globalRect=CGRect(x:0,y:50,width:516,height:1036)
        try crop(source,globalRect,"global-reference")
        try crop(editor,globalRect,"global-rendered")
        measure("返回",[7,29,33,48],dark)
        measure("搜索下划线",[35,48,246,53],blue)
        for (i,y) in [60,157,274,391,508].enumerated(){
            measure("展开按钮 \(i+1)",[8,y+8,22,y+22],dark)
            measure("文件名 \(i+1)",[23,y+5,226,y+25],dark,axes:[0,1,3])
            measure("命中数 \(i+1)",[230,y+5,255,y+25],dark,axes:[1,3])
            if i==4 {break}
            let offset=i>0 ? 20 : 0
            if i>0 {measure("相对路径 \(i)",[22,y+28,200,y+49],dark,axes:[0,1,3])}
            for row in 0...2 {
                let start=y+offset+31+row*20
                measure("结果行 \(i+1).\(row+1)",[22,start,222,start+20],dark,axes:[0,1,3])
            }
        }
        try report("global")
    }
    if args.count>=14 {
        // 2017 macOS screenshot. Measure the two sheets and controls, never
        // grade the desktop wallpaper or the writing sample against our own.
        checks.removeAll()
        source=Picture(args[13],window:false,pixels:(2436,1552))
        editor=Picture(frames.appendingPathComponent("history.png").path,window:false,pixels:(2436,1552))
        let whole=CGRect(x:0,y:0,width:2436,height:1552)
        try crop(source,whole,"history-reference")
        try crop(editor,whole,"history-rendered")
        let paper:(Int,Int,Int)->Bool={min($0,$1,$2)>229}
        let buttons:(Int,Int,Int)->Bool={min($0,$1,$2)>101}
        let arrows:(Int,Int,Int)->Bool={min($0,$1,$2)>132}
        measure("当前文稿",[95,74,623,712],paper)
        measure("历史文稿",[639,74,1156,712],paper)
        measure("关闭按钮",[113,82,137,103],{r,g,b in r>221 && g<144 && b<143})
        for x in [112,648] {
            measure("\(x==112 ? "当前" : "历史")文稿缩小",[x+24,83,x+44,103],{r,g,b in max(r,g,b)<222})
            measure("\(x==112 ? "当前" : "历史")文稿缩放",[x+44,83,x+64,103],{r,g,b in max(r,g,b)<222})
        }
        measure("完成按钮",[512,715,625,765],buttons)
        measure("恢复按钮",[633,715,746,765],buttons)
        measure("完成文字",[542,729,598,753],paper)
        measure("恢复文字",[663,729,720,753],paper)
        measure("较新版本",[1163,601,1206,651],arrows)
        measure("较早版本",[1163,665,1206,714],arrows)
        try report("history")
    }
    if args.count>=15 {
        // 1.14 public context menu sample. Continuity entries depend
        // on the current user's paired devices.
        checks.removeAll()
        source=Picture(args[14],window:false,pixels:(1382,1026),panel:(106,74))
        editor=Picture(frames.appendingPathComponent("context.png").path,window:false,pixels:(1382,1026))
        let whole=CGRect(x:0,y:0,width:1382,height:1026)
        try crop(source,whole,"context-reference")
        try crop(editor,whole,"context-rendered")
        let dim:(Int,Int,Int)->Bool={max($0,$1,$2)<205}
        let active:(Int,Int,Int)->Bool={r,g,b in b>230 && b-r>120 && g<194}
        let white:(Int,Int,Int)->Bool={min($0,$1,$2)>213}
        measure("未命名标题",[290,4,402,27],dark)
        measure("字符统计",[531,4,623,27],dark)
        measure("字数菜单箭头",[623,4,640,27],dark)
        measure("大纲按钮",[644,4,666,27],dark)
        measure("侧栏按钮",[668,6,685,27],dark)
        measure("插入点",[23,60,39,99],blue)
        for (name,y) in [("剪切",100),("拷贝",124),("粘贴",148),("拷贝/粘贴为",172),("段落",207),("格式",231),("插入",255),("自动填充",290)] {
            measure(name,[139,y-10,261,y+10],dim)
            if y>=172 { measure(name+"箭头",[265,y-10,281,y+10],dark) }
        }
        measure("高亮背景",[290,192,477,221],active)
        for (name,y) in [("一级标题",207),("二级标题",231),("三级标题",255),("四级标题",279),("五级标题",303),("六级标题",327),
                         ("引用",362),("有序列表",386),("无序列表",410),("任务列表",434),("正文",469)] {
            measure(name,[309,y-10,410,y+10],y==207 ? white : dark)
            measure(name+"快捷键",[416,y-10,470,y+10],y==207 ? white : dim)
        }
        measure("当前段落勾选",[295,459,310,479],dark)
        try report("context")
    }
    if args.count>=16 {
        // The public sample has been scrolled. Align its heading with the
        // heading in the test article, then measure the next 25 link rows.
        checks.removeAll()
        source=Picture(args[15],window:true,pixels:(1178,1380))
        editor=Picture(frames.appendingPathComponent("toc.png").path,window:false,pixels:(1178,1380))
        let block=CGRect(x:36,y:62,width:742,height:1220)
        try crop(source,block,"toc-reference")
        try crop(editor,block,"toc-rendered")
        measure("目录标题",[19,32,360,63],dark)
        let link:(Int,Int,Int)->Bool={r,g,b in b>163 && b-r>60 && g<212}
        for row in 0..<25 {
            let top=78+22*row
            let matching=[0,1,3,5,9,15,19,21,22,23,24].contains(row)
            measure("目录项 \(row+1)",[40,top,430,top+21],link,axes:matching ? [0,1,2,3] : [0,1])
        }
        try report("toc")
    }
    if args.count>=17 {
        checks.removeAll()
        source=Picture(args[16],window:true,pixels:(1768,1138))
        editor=Picture(frames.appendingPathComponent("find.png").path,window:false,pixels:(1768,1138))
        let strip=CGRect(x:0,y:52,width:1768,height:147)
        try crop(source,strip,"find-reference")
        try crop(editor,strip,"find-rendered")
        let outline:(Int,Int,Int)->Bool={r,g,b in b>201 && g<203 && b-r>88}
        let switches:(Int,Int,Int)->Bool={r,g,b in max(r,g,b)<234}
        measure("查找模式",[18,34,73,52],ink)
        measure("模式下拉箭头",[73,36,89,52],ink)
        measure("输入框焦点",[90,27,719,59],outline)
        measure("正则表达式",[105,34,153,53],ink)
        for (x,name) in [(631,"区分大小写"),(658,"全字匹配"),(685,"正则模式")] {
            measure(name+"按钮",[x-1,32,x+25,55],switches)
            measure(name+"图标",[x,36,x+24,51],dark)
        }
        measure("上一项",[720,34,742,52],ink)
        measure("下一项",[748,34,771,52],ink)
        measure("计数",[790,34,845,52],ink)
        measure("关闭查找",[856,34,880,52],ink)
        measure("查找栏下方标题",[33,68,139,99],ink)
        try report("find")
    }
    if args.count>=18 {
        checks.removeAll()
        source=Picture(args[17],window:true)
        editor=Picture(frames.appendingPathComponent("export-pdf.png").path,window:false)
        let box=CGRect(x:0,y:0,width:1440,height:960)
        try crop(source,box,"export-reference")
        try crop(editor,box,"export-rendered")
        measure("导出分类",[5,223,182,264],gray)
        measure("格式列表选区",[201,62,342,89],control,axes:[0,1,3])
        let labels=["通用","PDF","HTML","HTML 无样式","图片","Word","OpenOffice","RTF","Epub","LaTeX","Media Wiki","reStructuredText","Textile","OPML","Pandoc PDF"]
        for (i,y) in [44,76,99,122,145,177,200,223,246,269,292,315,338,361,384].enumerated(){
            measure("格式列表 \(labels[i])",[210,y-9,343,y+10],dark)
        }
        measure("纸张大小",[377,53,481,75],dark)
        measure("纸张选项",[399,83,451,98],dark)
        measure("纸张下拉按钮",[631,79,658,106],blue)
        measure("页距下拉按钮",[630,109,658,134],blue)
        measure("自定义页距",[500,114,619,129],dark)
        for (i,name) in ["上","下","左","右"].enumerated(){
            let y=154+32*i
            measure(name+"边距文字",[393,y-9,493,y+11],dark)
            measure(name+"边距数字框",[492,y-15,555,y+15],dark)
        }
        measure("纸张尺寸",[395,272,489,293],dark)
        measure("纸张宽度",[492,268,555,296],dark)
        measure("纸张高度",[588,268,649,296],dark)
        measure("导出主题",[377,311,450,335],dark)
        measure("当前主题",[401,341,529,355],dark)
        measure("分页标题",[377,379,499,402],dark)
        measure("一级标题之前分页",[415,406,667,426],dark)
        measure("页眉",[377,440,433,465],dark)
        measure("添加按钮",[214,449,231,469],dark)
        try report("export")
    }
    if args.count>=19{
        checks.removeAll()
        source=Picture(args[18],window:true)
        editor=Picture(frames.appendingPathComponent("markdown-prefs.png").path,window:false)
        let box=CGRect(x:0,y:0,width:1440,height:960)
        try crop(source,box,"markdown-reference")
        try crop(editor,box,"markdown-rendered")
        measure("Markdown 分类",[5,186,182,230],gray)
        measure("智能标点标题",[211,4,341,30],dark)
        measure("标点帮助链接",[344,4,428,30],dark)
        measure("转换时机",[232,37,500,51],dark)
        measure("转换下拉框",[660,33,679,54],blue)
        for (label,y) in [("智能引号",70),("智能破折号",96),("代码块行号",188)]{
            measure(label+"复选框",[225,y-10,249,y+10],blue)
        }
        for (label,y) in [("智能引号",70),("智能破折号",96),("全角标点",122),("代码块行号",188),("代码自动折行",214),("自动缩进",240)]{
            measure(label,[249,y-10,620,y+11],dark)
        }
        measure("代码区标题",[210,153,340,174],dark)
        measure("数学区标题",[210,352,254,370],dark)
        measure("数学帮助链接",[256,352,367,370],dark)
        for (label,y) in [("代码缩进",267),("默认语言",294),("应用时机",321)] {
            measure(label,[225,y-10,450,y+11],dark)
        }
        for (label,y) in [("代码缩进",267),("应用时机",321)] {
            measure(label+"下拉按钮",[665,y-10,690,y+10],blue)
            measure(label+"选项",[461,y-7,610,y+8],dark)
        }
        measure("默认语言框",[452,279,695,308],dark)
        for (label,y) in [("转换时机",44),("智能引号",70),("全角标点",122),("代码自动缩进",240)]{
            measure(label+"帮助图标",[687,y-10,707,y+10],dark)
        }
        try report("markdown")
    }
    if args.count>=20{
        checks.removeAll()
        source=Picture(args[19],window:true)
        editor=Picture(frames.appendingPathComponent("image-prefs.png").path,window:false)
        let box=CGRect(x:386,y:0,width:1054,height:916)
        try crop(source,box,"image-reference")
        try crop(editor,box,"image-rendered")
        for (heading,x,y) in [("插入图片",312,41),("图片语法",374,254),("上传选项",361,372)] {
            measure(heading,[210,y-11,x,y+11],dark)
            measure(heading+"说明链接",[x,y-11,501,y+11],dark)
        }
        measure("图片处理方式",[235,61,510,76],{r,g,b in max(max(r,g),b)<163})
        measure("操作下拉框",[651,55,683,81],blue)
        measure("自定义目录输入框",[227,80,610,112],dark)
        measure("文件夹按钮",[611,83,634,108],dark)
        measure("还原目录按钮",[631,83,654,108],dark)
        for (label,y) in [("本地图片",163),("网络图片",189),("YAML 上传",215),("相对路径",281),("相对路径前缀",307),("地址转义",332)]{
            measure(label,[250,y-11,657,y+11],dark)
            if ![215,307].contains(y){measure(label+"复选框",[225,y-11,249,y+11],blue)}
        }
        for (label,y) in [("相对路径前缀",307),("地址转义",332)]{
            measure(label+"帮助图标",[685,y-11,709,y+11],dark)
        }
        measure("服务选择文字",[225,393,377,414],dark)
        measure("服务选择框",[411,397,498,411],dark)
        measure("服务下拉按钮",[660,391,692,417],blue)
        measure("测试按钮文字",[235,427,323,442],dark)
        measure("下载按钮文字",[409,427,504,442],dark)
        measure("使用说明入口",[510,422,612,448],dark)
        try report("image")
    }
    if args.count>=21{
        checks.removeAll()
        source=Picture(args[20],window:true)
        editor=Picture(frames.appendingPathComponent("editor-prefs.png").path,window:false)
        let box=CGRect(x:0,y:0,width:1440,height:960)
        try crop(source,box,"editing-reference")
        try crop(editor,box,"editing-rendered")
        measure("编辑器分类",[6,113,185,156],gray)
        measure("缩进标题",[205,63,342,84],dark)
        measure("缩进说明上行",[343,64,693,86],dark)
        measure("缩进说明下行",[205,84,302,99],dark)
        measure("缩进下拉框",[270,100,301,128],blue)
        measure("缩进选项",[235,107,263,120],dark)
        measure("示例边框",[433,96,709,180],dark)
        for (name,y) in [("引用",110),("无序列表",128),("嵌套列表",146),("续行",164)]{
            measure(name+"样例",[452,y-8,686,y+9],dark)
        }
        for (label,y) in [("自动配对",199),("自动补全",291),("实时渲染",357),("默认复制",423)]{
            measure(label+"标题",[210,y-10,365,y+12],dark)
        }
        measure("复制快捷键",[366,412,442,435],dark)
        for (label,y) in [("整齐缩进",146),("括号引号",225),("Markdown 标记",251),("Emoji",317),("显示源码",383),("纯文本复制",449),("整行剪切",475)]{
            measure(label,[249,y-10,y==146 ? 440 : 698,min(480,y+11)],dark)
            if [146,225,317,475].contains(y){measure(label+"复选框",[224,y-11,249,min(480,y+11)],blue)}
        }
        try report("editing")
    }
    if args.count>=22{
        checks.removeAll()
        source=Picture(args[21],window:true)
        editor=Picture(frames.appendingPathComponent("latex-prefs.png").path,window:false)
        let box=CGRect(x:0,y:0,width:1440,height:960)
        try crop(source,box,"latex-reference")
        try crop(editor,box,"latex-rendered")
        measure("代码区标题",[210,8,340,30],dark)
        measure("数学区标题",[210,210,254,228],dark)
        measure("数学帮助链接",[256,210,367,228],dark)
        for (label,y) in [("代码块行号",46),("代码自动折行",72),("行内公式",245),("定界符",271),("代码块公式",297),("公式换行",323),("物理扩展",349)] {
            measure(label+"复选框",[225,y-10,249,y+10],blue)
            measure(label,[249,y-10,630,y+10],dark)
        }
        for (label,y) in [("公式编号",395),("HTML 公式",422)]{
            measure(label,[225,y-10,479,y+11],dark)
            measure(label+"下拉按钮",[657,y-10,680,y+10],blue)
        }
        for (label,y) in [("公式换行",323),("物理扩展",349),("公式编号",395),("HTML 公式",422)]{
            measure(label+"帮助图标",[687,y-10,707,y+10],dark)
        }
        measure("HTML 公式格式",[485,415,630,430],dark)
        try report("latex")
    }
    if args.count>=23{
        checks.removeAll()
        source=Picture(args[22],window:true)
        editor=Picture(frames.appendingPathComponent("general-prefs.png").path,window:false)
        let box=CGRect(x:400,y:0,width:1040,height:960)
        try crop(source,box,"general-reference")
        try crop(editor,box,"general-rendered")
        // Compare controls shared between the historical six-category layout and current preferences.
        for (title,y) in [("启动时",41),("退出",107),("保存与恢复",173),("语言",239),("快捷键",423)] {
            measure(title,[210,y-10,y==239 ? 284 : 425,y+11],dark)
        }
        for (name,y) in [("启动选项",67),("语言选项",265)]{
            measure(name+"下拉按钮",[586,y-10,620,y+10],blue)
        }
        measure("恢复文稿和文件夹",[236,60,550,74],dark)
        measure("切换时保存",[249,188,652,214],dark)
        measure("启动帮助",[682,54,713,82],dark)
        measure("自定义快捷键",[236,442,370,458],dark)
        try report("general")
    }
    if args.count>=24{
        checks.removeAll()
        source=Picture(args[23],window:true,pixels:(1400,960))
        editor=Picture(frames.appendingPathComponent("appearance-prefs.png").path,window:false)
        let box=CGRect(x:400,y:0,width:1000,height:800)
        try crop(source,box,"appearance-reference")
        try crop(editor,box,"appearance-rendered")
        for (title,y) in [("字体大小",41),("字数统计",107),("侧边栏",199),("主题",265)]{
            measure(title,[209,y-10,y==265 ? 272 : 380,y+11],dark)
        }
        measure("自动字号单选框",[225,56,248,79],blue)
        measure("自动字号",[250,56,408,79],dark)
        measure("自定义字号",[430,56,551,79],dark)
        measure("始终显示字数",[250,123,540,145],dark)
        measure("阅读速度",[226,149,331,172],dark)
        measure("阅读速度值",[340,151,375,169],dark)
        measure("阅读速度单位",[399,147,478,172],dark)
        measure("恢复默认值",[490,153,587,168],dark)
        measure("折叠大纲",[249,214,566,237],dark)
        measure("主题帮助",[275,251,439,274],dark)
        measure("浅色主题",[229,282,360,305],dark)
        measure("深色主题",[229,309,360,332],dark)
        measure("深色外观复选框",[224,335,249,356],blue)
        measure("深色外观",[249,334,646,357],dark)
        measure("打开主题目录",[236,369,353,384],dark)
        measure("获取主题",[424,369,501,384],dark)
        try report("appearance")
    }
    if args.count>=25{
        checks.removeAll()
        source=Picture(args[24],window:false,panel:(1056,504))
        editor=Picture(frames.appendingPathComponent("syntax.png").path,window:false)
        var box=CGRect(x:0,y:0,width:1440,height:960)
        try crop(source,box,"syntax-reference")
        try crop(editor,box,"syntax-rendered")
        measure("语法偏好",[209,62,340,83],dark)
        measure("严格模式",[250,106,348,128],dark)
        measure("严格模式复选框",[225,106,249,128],blue)
        measure("了解更多",[371,106,482,128],dark)
        for (label,y) in [("标题样式",145),("无序列表",176),("有序列表",207)]{
            measure(label,[226,y-10,370,y+11],dark)
            measure(label+"下拉箭头",[643,y-10,661,y+11],dark)
            measure(label+"值",[384,y-10,555,y+11],dark)
        }
        measure("语法支持",[209,234,388,260],dark)
        for (label,y) in [("自动链接",275),("行内公式",301),("下标",327),("上标",353),("高亮",379),("警告框",405),("图表",432)]{
            measure(label,[250,y-10,y==432 ? 312 : 630,y+11],dark)
            if y<320 || y>360{measure(label+"复选框",[224,y-11,249,y+11],blue)}
        }
        measure("图表说明",[312,421,524,444],dark)
        measure("图表选项",[540,425,640,441],dark)
        measure("标点分组",[208,460,346,478],dark)
        try report("syntax")

        checks.removeAll()
        source=Picture(args[24],window:false,pixels:(1840,282),panel:(102,84))
        editor=Picture(frames.appendingPathComponent("reload.png").path,window:false,pixels:(1840,282),panel:(0,0))
        box=CGRect(x:50,y:60,width:1740,height:218)
        try crop(source,box,"reload-reference")
        try crop(editor,box,"reload-rendered")
        measure("提醒铃铛",[32,34,70,65],dark)
        measure("重新载入提示",[74,34,576,65],dark)
        measure("重新载入",[789,37,844,59],dark)
        measure("关闭",[854,37,899,59],dark)
        measure("一级标题",[57,74,335,112],dark)
        measure("标题分隔线",[49,113,884,135],control)
        try report("reload")
    }
    if args.count>=26 {
        checks.removeAll()
        // Exclude the 11-point non-overlay vertical scroll bar.
        source=Picture(args[25],window:false,pixels:(1270,340),panel:(194,330))
        editor=Picture(frames.appendingPathComponent("welcome.png").path,window:false,pixels:(1270,340),panel:(0,0))
        let box=CGRect(x:0,y:90,width:1270,height:240)
        try crop(source,box,"welcome-reference")
        try crop(editor,box,"welcome-rendered")
        measure("一级标题",[26,65,262,112],dark)
        measure("标题分隔线",[19,113,612,128],control)
        measure("首段位置",[26,129,614,162],dark,axes:[0,1])
        try report("welcome")
    }
    if args.count>=27{
        checks.removeAll()
        source=Picture(args[26],window:true)
        editor=Picture(frames.appendingPathComponent("md-export.png").path,window:false)
        let box=CGRect(x:760,y:64,width:640,height:896)
        try crop(source,box,"md-export-reference")
        try crop(editor,box,"md-export-rendered")
        for (i,title) in ["参数","Markdown 类型","自动折行","换行符","缩进","Unicode 字符","引用式链接"].enumerated(){
            let y=66+66*i
            measure(title+"标题",[389,y-11,588,y+11],dark)
        }
        measure("参数框",[409,76,667,109],dark)
        for (title,y) in [("Markdown 类型",158),("换行符",290),("缩进",356)]{
            measure(title+"值",[419,y-7,618,y+6],dark)
            measure(title+"箭头",[630,y-10,664,y+10],blue)
        }
        for (title,y) in [("硬换行",224),("仅 ASCII",422)]{
            measure(title+"选框",[409,y-9,431,y+9],{r,g,b in min(r,g,b)>249})
            measure(title+"标签",[431,y-11,668,y+11],dark)
        }
        try report("md-export")
    }
}

