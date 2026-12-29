// Included only by the instrumented debug build. No script input or document
// data is persisted. Each WebKit callback sends Istanbul statement counters.
@interface MTWebCoverage : NSObject <WKScriptMessageHandler>
@end
@implementation MTWebCoverage
+ (NSString *)directory {
    return NSProcessInfo.processInfo.environment[@"MILKTOWN_WEB_COVERAGE"];
}
+ (NSString *)script {
    NSString *path = [self.directory stringByAppendingPathComponent:@"offscreen.js"];
    return [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:NULL];
}
- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)message {
    NSString *dir = [MTWebCoverage.directory stringByAppendingPathComponent:@"counts"];
    NSString *path = [dir stringByAppendingPathComponent:NSUUID.UUID.UUIDString];
    if (![message.body isKindOfClass:NSString.class] ||
        ![message.body writeToFile:path atomically:YES encoding:NSUTF8StringEncoding error:NULL]) {
        NSLog(@"Unable to record WKWebView coverage");
        exit(1);
    }
}
@end
