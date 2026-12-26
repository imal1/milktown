// The public theme gallery depicts a preview, not an AppKit window. Measure
// the document column only. Keep both WebP inputs and crops out of releases.
import AppKit
import ImageIO

struct Frame {
    let bitmap: CGImage
    let scale: Double
    let center: Double
    let x0: Int
    let unit: [CGRect]
    let paper: [Int]
    let quoteRule:Double

    init(_ url: URL, preview: Bool, dark: Bool, quote:Int) throws {
        guard let source=CGImageSourceCreateWithURL(url as CFURL,nil),
              let image=CGImageSourceCreateImageAtIndex(source,0,nil) else {
            throw Failure("Unreadable input \(url.lastPathComponent)")
        }
        let width=image.width,height=image.height
        if preview ? (width != 1760 || height != 1100) : (width != 2128 || height != 1376) {
            throw Failure("Unexpected dimensions \(width) × \(height) in \(url.lastPathComponent)")
        }
        // Reference sidebar = 384 px, nominal width 240 points. Capture a
        // 764-point text measure in GPUI with the same 240-point sidebar.
        let ratio:Double=preview ? 1.6:2
        scale=ratio
        let midpoint=(Double(width)/ratio+240)/2
        center=midpoint
        bitmap=image
        let region=Int(((midpoint-400)*ratio).rounded())
        x0=region
        let ctx=CGContext(data:nil,width:width,height:height,bitsPerComponent:8,bytesPerRow:width*4,
            space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
        ctx.draw(image,in:CGRect(x:0,y:0,width:width,height:height))
        let buf=ctx.data!.assumingMemoryBound(to:UInt8.self)
        let sample=(Int(55*ratio)*width+region+2)*4
        paper=(0..<3).map{ Int(buf[sample+$0]) }
        var bands=[CGRect]()
        var left=width,right=0,top=0
        for y in Int(52*ratio)..<height {
            var count=0
            var x1=width,x2=0
            for x in region..<region+Int(800*ratio) {
                let i=(y*width+x)*4
                let ink=dark ? min(buf[i],buf[i+1],buf[i+2])>135 : max(buf[i],buf[i+1],buf[i+2])<163
                if ink {x1=min(x1,x);x2=max(x2,x+1);count+=1}
            }
            if count>0 {
                if right==0 {top=y}
                left=min(left,x1)
                right=max(right,x2)
            } else if right>0 {
                // Ignore decorative horizontal rules, including Whitey's short rule.
                if y-top>=Int(4*ratio) {
                    bands.append(CGRect(x:Double(left)/ratio-midpoint,y:Double(top)/ratio,
                                         width:Double(right-left)/ratio,height:Double(y-top)/ratio))
                }
                left=width;right=0
            }
        }
        guard bands.indices.contains(quote) else {throw Failure("Missing paragraph")}
        // A border can be as dark as the letters or almost the paper color.
        // Locate the continuous stroke first, independently of glyph contrast.
        let mid=Int((bands[quote].midY*ratio).rounded())
        let range=(mid-Int(10*ratio))...min(height-1,mid+Int(10*ratio))
        var first=0,end=0
        let backdrop=paper
        for x in region..<region+Int(150*ratio) {
            let solid=range.allSatisfy{y in
                let i=(y*width+x)*4
                return (0...2).contains{ abs(Int(buf[i+$0])-backdrop[$0])>8 }
            }
            if solid {
                if first==0 {first=x}
                end=x+1
            } else if first>0 {break}
        }
        guard first>0 else {throw Failure("Missing blockquote border in \(url.lastPathComponent)")}
        quoteRule=Double(first)/ratio-midpoint
        var glyphs=CGRect.null
        for y in Int(floor(bands[quote].minY*ratio))..<Int(ceil(bands[quote].maxY*ratio)) {
            for x in end+Int(3*ratio)..<region+Int(800*ratio) {
                let i=(y*width+x)*4
                let ink=dark ? min(buf[i],buf[i+1],buf[i+2])>135 : max(buf[i],buf[i+1],buf[i+2])<163
                if ink {glyphs=glyphs.union(CGRect(x:Double(x)/ratio-midpoint,y:Double(y)/ratio,width:1/ratio,height:1/ratio))}
            }
        }
        guard !glyphs.isNull else {throw Failure("Missing quotation")}
        bands[quote]=glyphs
        unit=bands
    }
    // List markers belong to the live paragraph layout. Use first ink in
    // each band, isolating the marker from the text in the next column.
    func lists(h2:Int, dark:Bool, tasks:Bool) throws -> ([String],[Double]) {
        let count=tasks ? 7:5
        guard unit.indices.contains(h2+count) else {throw Failure("Missing list item")}
        let width=bitmap.width, height=bitmap.height
        let ctx=CGContext(data:nil,width:width,height:height,bitsPerComponent:8,bytesPerRow:width*4,
            space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
        ctx.draw(bitmap,in:CGRect(x:0,y:0,width:width,height:height))
        let buf=ctx.data!.assumingMemoryBound(to:UInt8.self)
        var labels=[String](), values=[Double]()
        let origin=unit[h2+1].minX
        let base=unit[h2].minY
        func metric(_ name:String,_ value:Double){labels.append(name);values.append(rounded(value))}
        for i in 1...count {
            let rect=unit[h2+i]
            let start=Int(((center+origin)*scale).rounded())
            let inset=i==3 ? 40 : (i>=6 ? 21:19)
            var first=width, top=height
            let ymid=Int((rect.midY*scale).rounded())
            let half=Int((14*scale).rounded())
            var marker=CGRect.null
            for y in max(0,ymid-half)..<min(ymid+half,height){
                for x in (start-3)..<(start+Int(112*scale)) {
                    let p=4*(width*y+x)
                    let offset=Double(x-start)/scale
                    if offset>=Double(inset) {
                        let ink=dark ? min(buf[p],buf[p+1],buf[p+2])>135 : max(buf[p],buf[p+1],buf[p+2])<163
                        if ink && Double(y+1)/scale > rect.minY && Double(y)/scale < rect.maxY {
                            first=min(first,x);top=min(top,y)
                        }
                    }else if i>=6 && (0..<3).contains(where:{abs(Int(buf[p+$0])-paper[$0])>(dark ? 18:35)}) {
                        marker=marker.union(CGRect(x:x,y:y,width:1,height:1))
                    }
                }
            }
            guard first<width,top<height else {throw Failure("No text in list row \(i)")}
            metric("item \(i) top",Double(top)/scale-base)
            metric("item \(i) text",Double(first)/scale-center)
            if i<6 {
                metric("item \(i) marker",rect.minX)
            }else{
                guard !marker.isNull else {throw Failure("Missing task marker on row \(i) at \(scale)")}
                metric("checkbox \(i-5) x",marker.minX/scale-center)
                metric("checkbox \(i-5) y",marker.minY/scale-base)
                metric("checkbox \(i-5) width",marker.width/scale)
                metric("checkbox \(i-5) height",marker.height/scale)
            }
        }
        return (labels,values)
    }
    // Same short inline samples in otherwise different paragraphs. These
    // horizontal search windows are pixels in the normalized 1280-pixel
    // gallery crop. Measure the ink in each original bitmap, never a resample.
    func inlineSamples(_ name:String,preview:Bool) throws -> [Double] {
        let windows:[String:[[Int]]]=[
            "github":[[148,317,646,773],[148,324,623,752]],
            "gothic":[[147,317,651,782],[281,457,775,898]],
            "newsprint":[[377,546,859,982],[354,525,819,945]],
            "night":[[59,233,546,672],[65,242,528,647]],
            "pixyll":[[551,764,28,201],[540,756,28,201]],
            "whitey":[[329,536,948,1098],[296,504,858,1013]]
        ]
        let limits=windows[name]![preview ? 0:1]
        let w=bitmap.width,h=bitmap.height
        let ctx=CGContext(data:nil,width:w,height:h,bitsPerComponent:8,bytesPerRow:w*4,
            space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
        ctx.draw(bitmap,in:CGRect(x:0,y:0,width:w,height:h))
        let buf=ctx.data!.assumingMemoryBound(to:UInt8.self)
        var values:[Double]=[]
        for k in 0..<2 {
            let row=unit[k==1 && name=="pixyll" ? 3:2]
            let x1=x0+Int((Double(limits[2*k])*scale/1.6).rounded())
            let x2=x0+Int((Double(limits[2*k+1])*scale/1.6).rounded())
            let y1=Int((row.minY*scale).rounded())-1
            let y2=Int((row.maxY*scale).rounded())+1
            var left=w,right=0,top=h,bottom=0
            var channels=[[Int]](repeating:[],count:3)
            for y in y1..<y2 {
                for x in x1..<x2 {
                    let i=(y*w+x)*4
                    let (r,g,b)=(Int(buf[i]),Int(buf[i+1]),Int(buf[i+2]))
                    let glyph=name=="night" ? min(r,g,b)>135:max(r,g,b)<163
                    if glyph {
                        left=min(left,x);top=min(top,y);right=max(right,x+1);bottom=max(bottom,y+1)
                    } else if k==1 && min(r,g)-b>24 {
                        channels[0].append(r);channels[1].append(g);channels[2].append(b)
                    }
                }
            }
            guard right>left+60,left>x1,right<x2,bottom>top+6 else {
                throw Failure("Inline sample out of bounds \(name) \(preview) \(k): \(left)-\(right) in \(x1)-\(x2)")
            }
            values += [Double(right-left)/scale,Double(bottom-top)/scale,Double(top)/scale-row.minY]
            if k==1 {
                guard channels[0].count>100 else {throw Failure("No highlight \(name)")}
                values += channels.map { Double($0.sorted()[$0.count/2]) }
            }
        }
        return values.map(rounded)
    }
    func crop(_ url:URL) throws {
        // The upper edges of the two page areas are the same distance from
        // their H1. No scaling of either axis beyond the density conversion.
        let y=Int(((unit[0].minY-20)*scale).rounded())
        let r=CGRect(x:x0,y:y,width:Int(800*scale),height:Int(450*scale))
        guard let crop=bitmap.cropping(to:r) else {throw Failure("Empty crop")}
        let content=CGContext(data:nil,width:1280,height:720,bitsPerComponent:8,bytesPerRow:1280*4,
            space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
        content.interpolationQuality = .high
        content.draw(crop,in:CGRect(x:0,y:0,width:1280,height:720))
        let rep=NSBitmapImageRep(cgImage:content.makeImage()!)
        try rep.representation(using:.png,properties:[:])!.write(to:url)
    }
}

struct Failure: Error {
    let message: String
    init(_ message:String){self.message=message}
}
func rounded(_ x:Double)->Double {(x*1000).rounded()/1000}

func measure(_ root:URL,_ frames:URL,_ target:URL) throws {
    var results=[[String:Any]](), lists=[[String:Any]](), inlines=[[String:Any]]()
    for title in ["GitHub","Gothic","Newsprint","Night","Pixyll","Whitey"]{
        let name=title.lowercased()
        let lines=["Newsprint","Whitey","Pixyll"].contains(title) ? 3 : 2
        let quote=lines+1,h2=lines+2
        let ref=try Frame(root.appendingPathComponent(name+"-recent.webp"),preview:true,dark:name=="night",quote:quote)
        let app=try Frame(frames.appendingPathComponent(name+".png"),preview:false,dark:name=="night",quote:quote)
        let refSample=try ref.inlineSamples(name,preview:true)
        let appSample=try app.inlineSamples(name,preview:false)
        let inlineDelta=zip(refSample,appSample).map{rounded(abs($0-$1))}
        inlines.append(["name":title,"labels":["code width","code height","code top","highlight width","highlight height","highlight top","R","G","B"],"reference":refSample,"application":appSample,"delta":inlineDelta])
        let hasTasks = !["Whitey","Pixyll"].contains(title) // the public image ends after the ordered list
        let (labels,refList)=try ref.lists(h2:h2,dark:name=="night",tasks:hasTasks)
        let (_,appList)=try app.lists(h2:h2,dark:name=="night",tasks:hasTasks)
        let listDelta=zip(refList,appList).map{rounded(abs($0-$1))}
        lists.append(["name":title,"labels":labels,"reference":refList,"application":appList,"delta":listDelta])
        var observed=[[String:Any]]()
        for frame in [ref,app] {
            let b=frame.unit
            guard b.count>h2+1, b[0].height>18, b[h2].height>13, b[h2].width>150,
                  b[1].width>400, b[quote].width>300, b[h2].width<320 else{
                throw Failure("Unexpected line breaks in \(title): \(b.prefix(9))")
            }
            let values=[b[0].minX,b[0].width,b[0].height,b[1].minY-b[0].minY,
                      b[2].minY-b[1].minY,b[quote].minX,b[quote].minY-b[0].minY,
                      b[h2].minX,b[h2].width,b[h2].height,b[h2].minY-b[0].minY,CGFloat(frame.quoteRule)]
            observed.append(["measures":values.map{rounded(Double($0))},"paper":frame.paper,"titleTop":b[0].minY,"scale":frame.scale])
        }
        let a=observed[0]["measures"] as! [Double],b=observed[1]["measures"] as! [Double]
        let delta=zip(a,b).map{rounded(abs($0-$1))}
        print(title,delta,"paper",ref.paper,app.paper)
        results.append(["name":title,"reference":observed[0],"application":observed[1],
                        "labels":["H1 x","H1 width","H1 height","body offset","body line","quote x","quote offset","H2 x","H2 width","H2 height","H2 offset","quote rule x"],"delta":delta])
        try ref.crop(target.appendingPathComponent(name+"-reference.png"))
        try app.crop(target.appendingPathComponent(name+"-rendered.png"))
    }
    let data=try JSONSerialization.data(withJSONObject:results,options:[.prettyPrinted,.sortedKeys])
    try data.write(to:target.appendingPathComponent("gallery.json"))
    try JSONSerialization.data(withJSONObject:inlines,options:[.prettyPrinted,.sortedKeys])
        .write(to:target.appendingPathComponent("inline.json"))
    try JSONSerialization.data(withJSONObject:lists,options:[.prettyPrinted,.sortedKeys])
        .write(to:target.appendingPathComponent("lists.json"))
}
let args=CommandLine.arguments
do {
    let paths=args.dropFirst().map{URL(fileURLWithPath:$0)}
    try measure(paths[0],paths[1],paths[2])
} catch {
    FileHandle.standardError.write(Data("Theme measurement failed. \(error)\n".utf8))
    exit(1)
}

