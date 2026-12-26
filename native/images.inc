// NSURLSession delivers the payload in small decoded chunks. Bound both the
// advertised and the actual body, including gzip/chunked responses. A session
// is private to one token and may be cancelled when the editor drops a job.
static const NSUInteger maxImageBytes = 64000000;
static NSMutableDictionary<NSNumber*,NSURLSession*> *activeImages;
static NSMutableDictionary<NSNumber*,NSData*> *downloadedImages;
static BOOL imageURL(NSURL *url){
    return ( [url.scheme.lowercaseString isEqual:@"http"] ||
             [url.scheme.lowercaseString isEqual:@"https"] ) &&
           url.host.length && !url.user && !url.password;
}
static NSString *imageExtension(NSData *data) {
    CGImageSourceRef source=CGImageSourceCreateWithData((__bridge CFDataRef)data,NULL);
    if(!source)return nil;
    NSString *type=(__bridge NSString*)CGImageSourceGetType(source);
    NSString *ext=type ? @{
        @"public.jpeg":@"jpg",@"public.png":@"png",@"com.compuserve.gif":@"gif",
        @"public.tiff":@"tif",@"public.heic":@"heic",@"public.heif":@"heif",
        @"org.webmproject.webp":@"webp",@"public.avif":@"avif",
        @"com.microsoft.ico":@"ico",@"com.microsoft.bmp":@"bmp",
        @"public.svg-image":@"svg",@"com.apple.icns":@"icns"
    }[type] : nil;
    CFRelease(source);
    return ext;
}
@interface MTImageDownload : NSObject<NSURLSessionDataDelegate>
@property(nonatomic,strong) NSNumber *key;
@property(nonatomic) NSUInteger limit;
@property(nonatomic,strong) NSDictionary *args;
@property(nonatomic,strong) NSMutableData *bytes;
@property(nonatomic,strong) NSString *failure;
@end
@implementation MTImageDownload
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response
    newRequest:(NSURLRequest *)request completionHandler:(void (^)(NSURLRequest *))done {
    if(!imageURL(request.URL)){
        self.failure=@"Invalid image redirect";
        done(nil);
    }else done(request);
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task
    didReceiveResponse:(NSURLResponse *)response
    completionHandler:(void (^)(NSURLSessionResponseDisposition))done {
    NSInteger status=[(NSHTTPURLResponse *)response statusCode];
    if(status<200||status>=300)self.failure=[NSString stringWithFormat:@"HTTP %ld",(long)status];
    if(response.expectedContentLength>(long long)self.limit)self.failure=@"Image too large";
    done(self.failure ? NSURLSessionResponseCancel : NSURLSessionResponseAllow);
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task
    didReceiveData:(NSData *)data {
    if(data.length>self.limit-self.bytes.length){
        self.failure=@"Image too large";
        [task cancel];
    }else if(!self.failure)[self.bytes appendData:data];
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    didCompleteWithError:(NSError *)error {
    NSString *problem=self.failure?:error.localizedDescription;
    NSData *data=self.bytes;
    if([self.args[@"kind"] isEqual:@"text-track"]){
        NSString *subtitles=problem ? nil : [[NSString alloc]initWithData:data encoding:NSUTF8StringEncoding];
        dispatch_async(dispatch_get_main_queue(),^{
            NSNumber *key=self.key;
            [activeImages removeObjectForKey:key];
            if(subtitles)reply(key,@{@"text":subtitles});
            else failed(key,problem?:@"Invalid subtitle text");
        });
        [session finishTasksAndInvalidate];
        return;
    }
    NSImage *im=problem ? nil : [[NSImage alloc]initWithData:data];
    NSString *ext=[self.args[@"store"] boolValue] ? imageExtension(data) : nil;
    dispatch_async(dispatch_get_main_queue(),^{
        NSNumber *key=self.key;
        [activeImages removeObjectForKey:key];
        if(problem || [abandoned containsObject:key]){failed(key,problem);return;}
        if(!im||im.size.width<=0||im.size.height<=0){failed(key,@"Image could not be decoded");return;}
        if([self.args[@"kind"] isEqual:@"copy-image"]){
            NSPasteboard *paste=activePasteboard();
            BOOL changed=NO;
            if(newestCopy==key.unsignedLongLongValue&&[self.args[@"generation"] integerValue]==paste.changeCount){
                [paste clearContents];
                changed=[paste writeObjects:@[im]];
            }
            reply(key,@{@"changed":@(changed)});
        }else if([self.args[@"store"] boolValue]){
            if(!ext){failed(key,@"Unsupported image format");return;}
            if(!downloadedImages)downloadedImages=[NSMutableDictionary new];
            downloadedImages[key]=data;
            reply(key,@{@"ext":ext});
        }else bitmapReady(key,im);
    });
    [session finishTasksAndInvalidate];
}
@end
static void startImage(NSNumber *key,NSDictionary *args) {
    NSURL *url=[NSURL URLWithString:text(args[@"url"])];
    if(!imageURL(url)||[abandoned containsObject:key]){failed(key,@"Invalid URL");return;}
    MTImageDownload *loader=[MTImageDownload new];
    loader.key=key;loader.args=args;loader.bytes=[NSMutableData data];
    loader.limit=[args[@"kind"] isEqual:@"text-track"] ? 2000000 : maxImageBytes;
    NSURLSessionConfiguration *config=NSURLSessionConfiguration.ephemeralSessionConfiguration;
    config.HTTPShouldSetCookies=NO;
    config.URLCredentialStorage=nil;
    config.URLCache=nil;
    config.timeoutIntervalForRequest=15;
    config.timeoutIntervalForResource=30;
    NSURLSession *session=[NSURLSession sessionWithConfiguration:config delegate:loader delegateQueue:nil];
    if(!activeImages)activeImages=[NSMutableDictionary new];
    activeImages[key]=session;
    [[session dataTaskWithURL:url] resume];
}
static id storeImage(NSDictionary *args) {
    NSNumber *key=args[@"id"];
    NSData *data=downloadedImages[key];
    [downloadedImages removeObjectForKey:key];
    if(!data)return @"Missing image";
    if(!text(args[@"path"]).length)return nil;
    NSError *error=nil;
    if([data writeToURL:file(args[@"path"]) options:NSDataWritingWithoutOverwriting error:&error])return nil;
    return error.localizedDescription?:@"Image copy failed";
}

