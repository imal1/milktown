// Make a small, silent diagnostic clip with the system encoder.
import AVFoundation
import Foundation
import CoreVideo

let path = URL(fileURLWithPath: CommandLine.arguments[1])
if FileManager.default.fileExists(atPath:path.path) {try FileManager.default.removeItem(at:path)}
let writer = try AVAssetWriter(outputURL:path,fileType:.mp4)
// The large variant exercises native downscaling without an audio track.
let scale=CommandLine.arguments.dropFirst(2).contains("--large") ? 10 : 1
let width=176*scale, height=96*scale
let track = AVAssetWriterInput(mediaType:.video,outputSettings:[
    AVVideoCodecKey: AVVideoCodecType.h264,AVVideoWidthKey:width,AVVideoHeightKey:height
])
let output = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput:track,sourcePixelBufferAttributes:[
    kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
    kCVPixelBufferWidthKey as String: width,kCVPixelBufferHeightKey as String: height
])
guard writer.canAdd(track) else {exit(1)}
writer.add(track)
guard writer.startWriting() else {exit(1)}
writer.startSession(atSourceTime:.zero)
let deadline=Date(timeIntervalSinceNow:20)
for frame in 0..<48 {
    while !track.isReadyForMoreMediaData {
        guard Date()<deadline && writer.status == .writing else {exit(1)}
        Thread.sleep(forTimeInterval:0.003)
    }
    var ref: CVPixelBuffer?
    guard let pool = output.pixelBufferPool, CVPixelBufferPoolCreatePixelBuffer(nil,pool,&ref)==kCVReturnSuccess,
          let buffer=ref else { exit(1) }
    CVPixelBufferLockBaseAddress(buffer,[])
    let stride=CVPixelBufferGetBytesPerRow(buffer)
    let pixels=CVPixelBufferGetBaseAddress(buffer)!.assumingMemoryBound(to:UInt8.self)
    for row in 0..<height {
        for column in 0..<width {
            let i=row*stride+column*4
            pixels[i]=UInt8(frame*5)
            pixels[i+1]=UInt8((row/scale)*2)
            pixels[i+2]=UInt8((column/(22*scale))*34)
            pixels[i+3]=255
        }
    }
    CVPixelBufferUnlockBaseAddress(buffer,[])
    guard output.append(buffer,withPresentationTime:CMTime(value:Int64(frame),timescale:12)) else {exit(1)}
}
track.markAsFinished()
let done=DispatchSemaphore(value:0)
writer.finishWriting {done.signal()}
guard done.wait(timeout:.now()+8) == .success, writer.status == .completed else {exit(1)}

