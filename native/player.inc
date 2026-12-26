#import <AVFoundation/AVFoundation.h>
#import <Accelerate/Accelerate.h>

// AVFoundation owns decoding and the playback clock. Only decoded BGRA
// buffers cross the boundary. There is no AVPlayerView or video overlay.
@interface MTMovie : NSObject
@property(nonatomic,strong)AVPlayer *player;
@property(nonatomic,strong)AVPlayerItemVideoOutput *output;
@end
@implementation MTMovie
@end
static NSMutableDictionary<NSNumber *,MTMovie *> *players;
static id playerAction(NSString *op, NSDictionary *a) {
    static uint64_t serial=0;
    if([op isEqual:@"play-open"]){
        NSURL *url;
        if([text(a[@"url"]) length]){
            url=[NSURL URLWithString:text(a[@"url"])];
            if(!([url.scheme.lowercaseString isEqual:@"https"]||[url.scheme.lowercaseString isEqual:@"http"]))return nil;
        }else{
            NSString *path=text(a[@"path"]);
            if(!path.length||![NSFileManager.defaultManager fileExistsAtPath:path])return nil;
            url=file(path);
        }
        if(!url)return nil;
        if(!players)players=[NSMutableDictionary dictionary];
        MTMovie *movie=[MTMovie new];
        AVPlayerItem *item=[AVPlayerItem playerItemWithURL:url];
        if([a[@"video"] boolValue]){
            movie.output=[[AVPlayerItemVideoOutput alloc] initWithPixelBufferAttributes:@{
                (id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_32BGRA)
            }];
            movie.output.suppressesPlayerRendering=YES;
            [item addOutput:movie.output];
        }
        movie.player=[AVPlayer playerWithPlayerItem:item];
        movie.player.muted=[a[@"muted"] boolValue];
        [movie.player play];
        NSNumber *key=@(++serial);players[key]=movie;
        return key;
    }
    NSNumber *key=a[@"id"];MTMovie *movie=players[key];
    if(!movie)return nil;
    AVPlayer *player=movie.player;AVPlayerItem *item=player.currentItem;
    if([op isEqual:@"play-close"]){
        [player pause];[player replaceCurrentItemWithPlayerItem:nil];[players removeObjectForKey:key];return @YES;
    }
    double duration=CMTimeGetSeconds(item.duration),sec=CMTimeGetSeconds(player.currentTime);
    if(!isfinite(duration)||duration<0)duration=0;
    if(!isfinite(sec)||sec<0)sec=0;
    if([op isEqual:@"play-seek"]&&duration>0){
        double fraction=MIN(1,MAX(0,[a[@"fraction"] doubleValue]));
        [player seekToTime:CMTimeMakeWithSeconds(fraction*duration,600) toleranceBefore:kCMTimeZero toleranceAfter:kCMTimeZero];
    }
    if([op isEqual:@"play-toggle"]){
        if(player.timeControlStatus==AVPlayerTimeControlStatusPaused){
            if(duration>0&&sec>=duration-0.05)[player seekToTime:kCMTimeZero];
            [player play];
        }else [player pause];
    }
    if([op isEqual:@"play-mute"])player.muted=!player.muted;
    if(item.status==AVPlayerItemStatusFailed||player.status==AVPlayerStatusFailed){
        return @{@"error":(item.error?:player.error).localizedDescription?:@"Media unavailable"};
    }
    return @{@"time":@(sec),@"duration":@(duration),@"muted":@(player.muted),
             @"ready":(item.status==AVPlayerItemStatusReadyToPlay?@YES:@NO),
             @"running":(player.timeControlStatus!=AVPlayerTimeControlStatusPaused?@YES:@NO)};
}

MTBitmap mt_video_frame(uint64_t ident){
    @autoreleasepool{
        MTBitmap res={0};
        AVPlayerItemVideoOutput *out=players[@(ident)].output;
        if(!out)return res;
        CMTime time=[out itemTimeForHostTime:CACurrentMediaTime()];
        if(!CMTIME_IS_NUMERIC(time)||![out hasNewPixelBufferForItemTime:time])return res;
        CVPixelBufferRef pixels=[out copyPixelBufferForItemTime:time itemTimeForDisplay:NULL];
        if(!pixels)return res;
        if(CVPixelBufferGetPixelFormatType(pixels)==kCVPixelFormatType_32BGRA &&
           CVPixelBufferLockBaseAddress(pixels,kCVPixelBufferLock_ReadOnly)==kCVReturnSuccess){
            size_t w=CVPixelBufferGetWidth(pixels),h=CVPixelBufferGetHeight(pixels);
            uint8_t *base=CVPixelBufferGetBaseAddress(pixels);
            size_t stride=CVPixelBufferGetBytesPerRow(pixels);
            if(base&&w&&h&&stride>=w*4){
                double scale=MIN(1.0,1440.0/MAX(w,h));
                uint32_t x=MAX(1,round(w*scale)),y=MAX(1,round(h*scale));
                uint8_t *dst=malloc((size_t)x*y*4);
                if(dst){
                    if(x==w&&y==h){
                        for(size_t j=0;j<h;j++)memcpy(dst+j*w*4,base+j*stride,w*4);
                        res=(MTBitmap){dst,x,y};
                    }else{
                        vImage_Buffer src={base,h,w,stride},dest={dst,y,x,x*4};
                        if(vImageScale_ARGB8888(&src,&dest,NULL,kvImageNoFlags)==kvImageNoError)res=(MTBitmap){dst,x,y};
                        else free(dst);
                    }
                }
            }
            CVPixelBufferUnlockBaseAddress(pixels,kCVPixelBufferLock_ReadOnly);
        }
        CVPixelBufferRelease(pixels);
        return res;
    }
}

