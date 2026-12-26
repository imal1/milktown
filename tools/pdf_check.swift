import AppKit
import PDFKit

let args = CommandLine.arguments
let pdf = URL(fileURLWithPath: args[1])
guard let document = PDFDocument(url: pdf) else {
    print("Unreadable PDF");exit(1)
}
let folder = pdf.deletingLastPathComponent()
var pages = [[String:Any]]()
for n in 0..<document.pageCount {
    let page = document.page(at:n)!
    let frame = page.bounds(for: .mediaBox)
    let image = page.thumbnail(of:NSSize(width:480,height:680), for:.mediaBox)
    let data = NSBitmapImageRep(data:image.tiffRepresentation!)!.representation(using:.png,properties:[:])!
    try data.write(to:folder.appendingPathComponent("page-\(n+1).png"))
    let text = page.string ?? ""
    pages.append(["page":n+1,"width":frame.width,"height":frame.height,"characters":text.count,
                  "sample":String(text.prefix(60)),"last":String(text.suffix(36)),"imageBytes":data.count])
}
let outline = document.outlineRoot?.numberOfChildren ?? 0
var report:[String:Any] = ["pages":pages,"outline":outline,"length":(document.string ?? "").count]
guard let book = PDFDocument(url: folder.appendingPathComponent("pagination.pdf")) else {
    print("Missing pagination fixture")
    exit(1)
}
let all = (0..<book.pageCount).compactMap {book.page(at:$0)}
let headings = ["FirstChapter","ManualBreak","SecondChapter"]
let body = book.string ?? ""
let attrs = book.documentAttributes ?? [:]
let links = all.flatMap { $0.annotations }
let destinations = links.compactMap { $0.destination?.page }.map {book.index(for:$0)}
let parts = all.map { $0.string ?? "" }
let notes = (document.string ?? "").precomposedStringWithCompatibilityMapping
guard let custom = PDFDocument(url:folder.appendingPathComponent("metadata.pdf")) else {
    print("Missing template PDF");exit(1)
}
let front=(custom.string ?? "").precomposedStringWithCompatibilityMapping
guard let spread=PDFDocument(url:folder.appendingPathComponent("spread.pdf")),spread.pageCount==2 else{
    print("Missing landscape pages");exit(1)
}
let spreadPages=(0..<spread.pageCount).compactMap {spread.page(at:$0)}
let hits=spreadPages.flatMap { $0.annotations }.filter{$0.url?.host=="example.org"}
let labels=spread.findString("Anchor",withOptions:[])
let millimeter=72.0/25.4
report["spreadLinks"]=hits.map{[$0.bounds.minX,$0.bounds.minY,$0.bounds.maxX,$0.bounds.maxY]}
let checks: [String: Bool] = [
    "landscape_page_bounds": spreadPages.allSatisfy{p in
        let r=p.bounds(for:.mediaBox)
        return abs(r.width-842)<1 && abs(r.height-595)<1
    },
    "asymmetric_header_footer":spreadPages.allSatisfy{page in
        guard let head=page.selection(for:CGRect(x:0,y:595-16*millimeter,width:842,height:16*millimeter)),
              let foot=page.selection(for:CGRect(x:0,y:0,width:842,height:30*millimeter))
        else{return false}
        return head.string?.contains("North")==true && foot.string?.contains("South spread 2")==true
            && abs(head.bounds(for:page).midX-(421+12.5*millimeter))<5
    },
    "asymmetric_links_follow_text":hits.count==2 && labels.count==2 && zip(hits,labels).allSatisfy { link,word in
        guard let page=link.page else{return false}
        return abs(link.bounds.minX-40*millimeter)<1 && link.bounds.intersects(word.bounds(for:page))
    },
    "yaml_templates": front.hasPrefix("河岸与渡口 · 第 2 期 & \"秋\"") &&
       front.contains("第 2 期 & \"秋\" · River, May, 叶子") &&
       front.trimmingCharacters(in:.whitespacesAndNewlines).hasSuffix("River, May, 叶子 · 1 / 1") &&
       !front.contains("Default footer") && !front.contains("typora-append-head") &&
       custom.documentAttributes?["Title"] as? String=="河岸与渡口",
    "metadata": attrs["Title"] as? String=="Notebook 42" && attrs["Author"] as? String=="Taylor"
        && attrs["Subject"] as? String=="Winter" && attrs["Keywords"] as? [String]==["diary","testing"],
    "chapter_page_breaks": parts.count>3 && headings.enumerated().allSatisfy {index, title in
        parts[index].contains(title) && body.components(separatedBy:title).count==2
    },
    "searchable_headings_once": notes.components(separatedBy:"消息").count==2 &&
        notes.components(separatedBy:"在海边写作").count==3,
    "long_paragraph_no_duplicates": (0..<160).allSatisfy { index in
        body.components(separatedBy:String(format:"Run%03d",index)).count==2
    },
    "header_and_page_numbers": parts.enumerated().allSatisfy { n, text in
        text.contains("Taylor / Notebook 42") && text.contains("Sheet \(n+1) of \(parts.count)")
    },
    "custom_dimensions": all.allSatisfy {page in
        let r=page.bounds(for:.mediaBox)
        return abs(r.width-420)<1 && abs(r.height-595)<1
    },
    "internal_destinations": Set(destinations)==Set([0,2]),
    "external_links": links.contains {$0.url?.absoluteString=="https://example.org/notes?week=42"}
]
report["paginationPages"] = parts.count
report["checks"] = checks
let data = try JSONSerialization.data(withJSONObject:report,options:[.prettyPrinted,.sortedKeys])
try data.write(to:folder.appendingPathComponent("pdf.json"))
print("Parsed \(pages.count) pages, \(outline) top-level outline items, \(report["length"]!) characters")
for (key,ok) in checks where !ok {print("Failed \(key)")}
if checks.values.contains(false) {exit(3)}
if pages.isEmpty || pages.contains(where:{ ($0["characters"] as! Int) < 25 }) || outline==0 {exit(2)}

