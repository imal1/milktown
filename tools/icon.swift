// Vector source for the Milktown 2 application icon. Compiled only by the packager.
import AppKit

func rgb(_ color: Int, opacity: CGFloat = 1) -> NSColor {
    return NSColor(srgbRed: CGFloat((color>>16)&255)/255,green: CGFloat((color>>8)&255)/255,blue: CGFloat(color&255)/255,alpha:opacity)
}
func rounded(_ x:CGFloat,_ y:CGFloat,_ w:CGFloat,_ h:CGFloat,_ r:CGFloat, color:Int) {
    rgb(color).setFill()
    NSBezierPath(roundedRect:NSRect(x:x,y:y,width:w,height:h),xRadius:r,yRadius:r).fill()
}
func paint(_ n:Int)->Data{
    let rep=NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:n,pixelsHigh:n,bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
    let canvas=NSGraphicsContext(bitmapImageRep:rep)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current=canvas
    let ctx=canvas.cgContext
    ctx.scaleBy(x:CGFloat(n)/1024,y:CGFloat(n)/1024)
    let frame=NSBezierPath(roundedRect:NSRect(x:100,y:100,width:824,height:824),xRadius:187,yRadius:187)
    ctx.saveGState()
    ctx.setShadow(offset:CGSize(width:0,height:-14),blur:18,color:rgb(0x021c23,opacity:0.34).cgColor)
    rgb(0x106c72).setFill();frame.fill();ctx.restoreGState()
    ctx.saveGState()
    frame.addClip()
    ctx.setShouldAntialias(false)
    for stripe in 0..<n {
        let t = min(1,max(0,(CGFloat(stripe)/CGFloat(n)-0.1)/0.8))
        let color = (Int(round(19 + 38*t)) << 16) | (Int(round(84 + 81*t)) << 8) | Int(round(94 + 59*t))
        ctx.setFillColor(rgb(color).cgColor)
        ctx.fill(CGRect(x:0,y:CGFloat(stripe)*1024/CGFloat(n),width:1024,height:1024/CGFloat(n)))
    }
    ctx.restoreGState()
    ctx.saveGState()
    ctx.translateBy(x:502,y:503)
    ctx.rotate(by:-0.11)
    rounded(-218,-270,458,557,50,color:0xb7ded7)
    ctx.restoreGState()
    ctx.saveGState()
    ctx.translateBy(x:494,y:528)
    ctx.rotate(by:0.11)
    let paper=NSBezierPath()
    paper.move(to:NSPoint(x:-237,y:-227))
    paper.curve(to:NSPoint(x:-182,y:-282),controlPoint1:NSPoint(x:-237,y:-261),controlPoint2:NSPoint(x:-216,y:-282))
    paper.line(to:NSPoint(x:184,y:-282))
    paper.curve(to:NSPoint(x:239,y:-227),controlPoint1:NSPoint(x:218,y:-282),controlPoint2:NSPoint(x:239,y:-261))
    paper.line(to:NSPoint(x:239,y:151))
    paper.line(to:NSPoint(x:106,y:284))
    paper.line(to:NSPoint(x:-182,y:284))
    paper.curve(to:NSPoint(x:-237,y:229),controlPoint1:NSPoint(x:-216,y:284),controlPoint2:NSPoint(x:-237,y:263))
    paper.close()
    ctx.saveGState();ctx.setShadow(offset:CGSize(width:0,height:-7),blur:15,color:rgb(0x06323a,opacity:0.34).cgColor)
    rgb(0xfffdf6).setFill();paper.fill();ctx.restoreGState()
    let fold=NSBezierPath()
    fold.move(to:NSPoint(x:106,y:284));fold.line(to:NSPoint(x:106,y:194))
    fold.curve(to:NSPoint(x:149,y:151),controlPoint1:NSPoint(x:106,y:168),controlPoint2:NSPoint(x:123,y:151))
    fold.line(to:NSPoint(x:239,y:151));fold.close()
    rgb(0xe5e5d9).setFill();fold.fill()
    let mark=NSBezierPath()
    mark.move(to:NSPoint(x:-126,y:-68));mark.line(to:NSPoint(x:-126,y:116))
    mark.line(to:NSPoint(x:-4,y:-13));mark.line(to:NSPoint(x:121,y:116))
    mark.line(to:NSPoint(x:121,y:-68));mark.lineWidth=50
    mark.lineCapStyle = .round;mark.lineJoinStyle = .round
    rgb(0x0c545c).setStroke();mark.stroke()
    rounded(-146,-190,226,28,14,color:0x57b2a5)
    rounded(108,-190,34,28,14,color:0xf1a756)
    ctx.restoreGState()
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using:.png,properties:[:])!
}
func tag(_ s:String)->Data {s.data(using:.ascii)!}
func uint(_ i:Int)->Data {withUnsafeBytes(of:UInt32(i).bigEndian){Data($0)}}
var body=Data()
for (tagName,n) in [("icp4",16),("icp5",32),("icp6",64),("ic07",128),("ic08",256),("ic09",512),("ic10",1024),("ic11",32),("ic12",64),("ic13",256),("ic14",512)]{
    let image=paint(n)
    body+=tag(tagName)+uint(image.count+8)+image
}
try (tag("icns")+uint(body.count+8)+body).write(to:URL(fileURLWithPath:CommandLine.arguments[1]))

