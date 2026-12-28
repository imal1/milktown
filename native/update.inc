// Native NSURLSession transport for release update metadata and archives.
// Uses system TLS and proxy configuration with strict URL and size bounds.
static const NSUInteger maxUpdateMetaBytes = 2097152;
static const NSUInteger maxUpdateArchiveBytes = 67108864;
static NSMutableDictionary<NSNumber*,NSURLSession*> *activeUpdates;

static BOOL updateURLAllowed(NSURL *url, BOOL httpsOnly) {
    if (!url || !url.host.length || url.user || url.password) return NO;
    NSString *scheme = url.scheme.lowercaseString;
    if ([scheme isEqual:@"https"]) return YES;
    if (!httpsOnly && [scheme isEqual:@"http"]) {
        NSString *host = url.host.lowercaseString;
        return [host isEqual:@"127.0.0.1"] || [host isEqual:@"localhost"] || [host isEqual:@"::1"];
    }
    return NO;
}

@interface MTUpdateDownload : NSObject<NSURLSessionDataDelegate>
@property(nonatomic,strong) NSNumber *key;
@property(nonatomic) NSUInteger limit;
@property(nonatomic) BOOL httpsOnly;
@property(nonatomic,strong) NSString *destPath;
@property(nonatomic,strong) NSFileHandle *handle;
@property(nonatomic,strong) NSMutableData *bytes;
@property(nonatomic) NSUInteger written;
@property(nonatomic,strong) NSString *failure;
@end

@implementation MTUpdateDownload
- (void)closeHandle {
    if (self.handle) {
        [self.handle closeFile];
        self.handle = nil;
    }
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response
    newRequest:(NSURLRequest *)request completionHandler:(void (^)(NSURLRequest *))done {
    if (!updateURLAllowed(request.URL, self.httpsOnly)) {
        self.failure = @"Invalid update redirect";
        done(nil);
    } else {
        done(request);
    }
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task
    didReceiveResponse:(NSURLResponse *)response
    completionHandler:(void (^)(NSURLSessionResponseDisposition))done {
    NSInteger status = [(NSHTTPURLResponse *)response statusCode];
    if (status < 200 || status >= 300) {
        self.failure = [NSString stringWithFormat:@"HTTP %ld", (long)status];
    } else if (response.expectedContentLength > (long long)self.limit) {
        self.failure = @"Update file too large";
    } else if (self.destPath.length) {
        NSFileManager *fm = NSFileManager.defaultManager;
        [fm removeItemAtPath:self.destPath error:nil];
        if (![fm createFileAtPath:self.destPath contents:nil attributes:nil]) {
            self.failure = @"Could not create download file";
        } else {
            self.handle = [NSFileHandle fileHandleForWritingAtPath:self.destPath];
            if (!self.handle) self.failure = @"Could not open download file";
        }
    }
    done(self.failure ? NSURLSessionResponseCancel : NSURLSessionResponseAllow);
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task
    didReceiveData:(NSData *)data {
    if (self.failure) return;
    if (data.length > self.limit - self.written) {
        self.failure = @"Update file too large";
        [task cancel];
        return;
    }
    if (self.destPath.length) {
        @try {
            [self.handle writeData:data];
            self.written += data.length;
        } @catch (NSException *e) {
            self.failure = e.reason ?: @"Download write failed";
            [task cancel];
        }
    } else {
        [self.bytes appendData:data];
        self.written += data.length;
    }
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    didCompleteWithError:(NSError *)error {
    [self closeHandle];
    NSString *problem = self.failure ?: error.localizedDescription;
    if (problem && self.destPath.length) {
        [NSFileManager.defaultManager removeItemAtPath:self.destPath error:nil];
    }
    NSString *body = (!problem && !self.destPath.length)
        ? [[NSString alloc] initWithData:self.bytes encoding:NSUTF8StringEncoding]
        : nil;
    NSUInteger total = self.written;
    NSString *path = self.destPath;
    dispatch_async(dispatch_get_main_queue(), ^{
        NSNumber *key = self.key;
        [activeUpdates removeObjectForKey:key];
        if (problem || [abandoned containsObject:key]) {
            if (path.length) [NSFileManager.defaultManager removeItemAtPath:path error:nil];
            failed(key, problem ?: @"Cancelled");
        } else if (path.length) {
            reply(key, @{@"path": path, @"bytes": @(total)});
        } else if (body) {
            reply(key, @{@"text": body});
        } else {
            failed(key, @"Invalid UTF-8 response");
        }
    });
    [session finishTasksAndInvalidate];
}
@end

static void startUpdateFetch(NSNumber *key, NSDictionary *args, BOOL toFile) {
    BOOL httpsOnly = args[@"httpsOnly"] ? [args[@"httpsOnly"] boolValue] : YES;
    NSURL *url = [NSURL URLWithString:text(args[@"url"])];
    if (!updateURLAllowed(url, httpsOnly) || [abandoned containsObject:key]) {
        failed(key, @"Invalid update URL");
        return;
    }
    NSString *dest = toFile ? text(args[@"path"]) : @"";
    if (toFile && !dest.length) {
        failed(key, @"Missing download path");
        return;
    }
    MTUpdateDownload *loader = [MTUpdateDownload new];
    loader.key = key;
    loader.httpsOnly = httpsOnly;
    loader.destPath = dest;
    loader.bytes = toFile ? nil : [NSMutableData data];
    NSUInteger cap = toFile ? maxUpdateArchiveBytes : maxUpdateMetaBytes;
    NSUInteger requested = [args[@"maxBytes"] unsignedIntegerValue];
    loader.limit = (requested > 0 && requested < cap) ? requested : cap;
    NSURLSessionConfiguration *config = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    config.HTTPShouldSetCookies = NO;
    config.URLCredentialStorage = nil;
    config.URLCache = nil;
    config.timeoutIntervalForRequest = toFile ? 30 : 15;
    config.timeoutIntervalForResource = toFile ? 300 : 30;
    NSMutableURLRequest *req = [NSMutableURLRequest requestWithURL:url];
    NSString *ua = text(args[@"userAgent"]);
    if (ua.length) [req setValue:ua forHTTPHeaderField:@"User-Agent"];
    NSString *accept = text(args[@"accept"]);
    if (accept.length) [req setValue:accept forHTTPHeaderField:@"Accept"];
    NSURLSession *session = [NSURLSession sessionWithConfiguration:config delegate:loader delegateQueue:nil];
    if (!activeUpdates) activeUpdates = [NSMutableDictionary new];
    activeUpdates[key] = session;
    [[session dataTaskWithRequest:req] resume];
}
