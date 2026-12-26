// Compare the common UTF-8 GFM column labels against public Retina samples.
// The examples use different body text. Ignore all body glyphs.
import AppKit
import ImageIO

struct Sample {
    let name:String
    let reference:CGRect
    let appX:Int
    let viewWidth:Int
}

let samples = [
    Sample(name:"Gothic",reference:CGRect(x:86,y:52,width:689,height:148),appX:30,viewWidth:749),
    Sample(name:"Night",reference:CGRect(x:86,y:285,width:594,height:149),appX:30,viewWidth:654),
    Sample(name:"Pixyll",reference:CGRect(x:86,y:57,width:590,height:177),appX:30,viewWidth:650),
    Sample(name:"Newsprint",reference:CGRect(x:278,y:328.5,width:516,height:128),appX:20,viewWidth:556),
]
struct Problem:Error, CustomStringConvertible {
    let description:String
    init(_ message:String){description=message}
}

func measure(_ sample:Sample,_ url:URL,_ target:URL,original:Bool) throws -> [Double] {
    let key=sample.name
    let file=url.appendingPathComponent(key+".png")
    guard let source=CGImageSourceCreateWithURL(file as CFURL,nil),
          let image=CGImageSourceCreateImageAtIndex(source,0,nil) else {
        throw Problem("Missing \(key) table")
    }
    var crop=sample.reference
    if !original {
        let bytes=try Data(contentsOf:url.appendingPathComponent(key+".json"))
        guard let json=try JSONSerialization.jsonObject(with:bytes) as? [String:Any],
              let y=(json["positions"] as? [Double])?.first, image.width==sample.viewWidth*2 else {
            throw Problem("Invalid GPUI layout for \(key)")
        }
        crop.origin=CGPoint(x:Double(sample.appX),y:y+30)
    }
    let frame=crop.applying(CGAffineTransform(scaleX:2,y:2))
    let w=Int(frame.width),h=Int(frame.height)
    guard let shot=image.cropping(to:frame),shot.width==w,shot.height==h,
          let context=CGContext(data:nil,width:w,height:h,bitsPerComponent:8,bytesPerRow:4*w,
                        space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)
    else {throw Problem("Out-of-bounds crop \(frame)")}
    let kind=original ? "reference" : "rendered"
    let png=target.appendingPathComponent("table-"+key+"-"+kind+".png")
    let rep=NSBitmapImageRep(cgImage:shot)
    try rep.representation(using:.png,properties:[:])?.write(to:png)
    context.draw(shot,in:CGRect(x:0,y:0,width:w,height:h))
    let pixels=context.data!.assumingMemoryBound(to:UInt8.self)
    func channel(_ x:Int,_ y:Int)->Int {Int(pixels[(y*w+x)*4+1])}
    // This vertical strip between the first and middle label contains no text.
    let strip=Int(0.28*Double(w))
    var boundaries=[Int]()
    for y in 1..<h where abs(channel(strip,y)-channel(strip,y-1))>8 {
        if y>6 && y<h-6 && boundaries.last.map({y-$0>9}) != false {boundaries.append(y)}
    }
    guard boundaries.count==3 else {throw Problem("Unexpected row separators in \(key) \(kind) \(boundaries)")}
    var values=boundaries.map{Double($0)*0.5}
    let dark=key=="Night"
    for (from,to) in [(0,35),(35,65),(65,100)]{
        var x0=w,y0=h,x1=0,y1=0
        for y in 5..<(boundaries[0]-4){
            for x in (w*from/100)..<(w*to/100){
                let v=channel(x,y)
                if dark ? v>145 : v<177 {x0=min(x0,x);x1=max(x1,x);y0=min(y0,y);y1=max(y1,y)}
            }
        }
        guard x1>x0, y1>y0 else {throw Problem("Missing table labels for \(key)")}
        values += [x0,y0,x1-x0+1,y1-y0+1].map{Double($0)*0.5}
    }
    return values
}

do {
    let urls=CommandLine.arguments.dropFirst().map{URL(fileURLWithPath:$0)}
    var results=[[String:Any]]()
    for sample in samples {
        let a=try measure(sample,urls[0],urls[2],original:true)
        let b=try measure(sample,urls[1],urls[2],original:false)
        let delta=zip(a,b).map{abs($0-$1)}
        print(sample.name,delta)
        results.append(["name":sample.name,"reference":a,"application":b,"delta":delta,
            "labels":["divider 1","divider 2","divider 3"]+["left","center","right"].flatMap{side in
                ["x","y","width","height"].map{side+" "+$0}
            }])
    }
    try JSONSerialization.data(withJSONObject:results,options:[.prettyPrinted,.sortedKeys])
        .write(to:urls[2].appendingPathComponent("tables.json"))
} catch {
    FileHandle.standardError.write(Data("Table comparison failed. \(error)\n".utf8))
    exit(1)
}

