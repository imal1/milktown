// Compare the same paused, silently generated frame. The clip's green channel
// is below 210 even at its brightest. Only subtitle glyphs draw neutral white.
import AppKit
import ImageIO
let dir=URL(fileURLWithPath:CommandLine.arguments[1],isDirectory:true)
func measure(_ name:String) -> [String:Int] {
    let url=dir.appendingPathComponent(name+".png")
    guard let source=CGImageSourceCreateWithURL(url as CFURL,nil),
          let image=CGImageSourceCreateImageAtIndex(source,0,nil),
          image.width==1680, image.height==1490 else { fatalError("Unexpected caption frame") }
    let w=image.width,h=image.height
    let ctx=CGContext(data:nil,width:w,height:h,bitsPerComponent:8,bytesPerRow:w*4,
        space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
    ctx.draw(image,in:CGRect(x:0,y:0,width:w,height:h))
    let pixels=ctx.data!.assumingMemoryBound(to:UInt8.self)
    var x1=w,x2=0,n=0,video=0
    for y in 780..<858 {
        for x in 320..<1360 {
            let i=(y*w+x)*4
            if min(pixels[i],pixels[i+1],pixels[i+2])>220 {
                n+=1; x1=min(x1,x); x2=max(x2,x)
            }
            if pixels[i+1]>110 && pixels[i+1]<210 {video+=1}
        }
    }
    return ["glyphPixels":n,"width":max(0,x2-x1+1),"videoPixels":video]
}
let chinese=measure("captions"),english=measure("english"),disabled=measure("off")
let report=["Chinese":chinese,"English":english,"Disabled":disabled]
print(String(data:try JSONSerialization.data(withJSONObject:report,options:[.sortedKeys]),encoding:.utf8)!)
guard chinese["width"]! > 260, english["width"]! > chinese["width"]!,
      disabled["glyphPixels"] == 0, report.values.allSatisfy({$0["videoPixels"]!>25000}) else {exit(1)}

