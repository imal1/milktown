// WebKit never participates in a document window. Only sanitized special content,
// style queries and export jobs can use these isolated, nonpersistent surfaces.
// A single immutable decompression is shared by Core Text/GPUI and exports.
// The process retains the data while GPUI can be shaping or drawing a line.
#ifdef MILKTOWN_NATIVE_COVERAGE
#include "../tools/coverage/web.m"
#endif
static NSData *adventor(unsigned i){
    static NSDictionary<NSString*,NSData*> *faces;
    static dispatch_once_t once;
    dispatch_once(&once,^{ faces=[unpackGroup(@"adventor.bin") copy]; });
    return faces[@(i).stringValue];
}
const uint8_t *mt_adventor(unsigned index,size_t *length){
    @autoreleasepool{
        NSData *data=adventor(index);
        *length=data.length;
        return data.bytes;
    }
}
static NSString *embeddedFaces(NSString *css){
    static NSDictionary<NSString*,NSString*> *styles;
    if(!css.length)return @"";
    if(!styles){
        NSMutableDictionary *result=[NSMutableDictionary dictionary];
        NSURL *type=[resourceRoot() URLByAppendingPathComponent:@"vendor/type" isDirectory:YES];
        for(NSURL *file in [NSFileManager.defaultManager contentsOfDirectoryAtURL:type includingPropertiesForKeys:nil options:0 error:NULL]){
            if(![file.pathExtension isEqual:@"woff2"])continue;
            NSArray *parts=[file.lastPathComponent.stringByDeletingPathExtension componentsSeparatedByString:@"-"];
            if(parts.count!=3)continue;
            NSData *font=[NSData dataWithContentsOfURL:file];
            if(!font.length)continue;
            NSMutableString *group=result[parts[0]];
            if(!group){group=[NSMutableString string];result[parts[0]]=group;}
            [group appendFormat:@"@font-face{font-family:'%@';font-weight:%@;font-style:%@;src:url(data:font/woff2;base64,%@) format('woff2')}\n",parts[0],parts[1],parts[2],[font base64EncodedStringWithOptions:0]];
        }
        styles=result;
    }
    NSMutableString *fonts=[NSMutableString string];
    for(NSString *name in [styles.allKeys sortedArrayUsingSelector:@selector(compare:)]){
        if([css localizedCaseInsensitiveContainsString:name])[fonts appendString:styles[name]];
    }
    if([css localizedCaseInsensitiveContainsString:@"TeX Gyre Adventor"]){
        for(unsigned i=0;i<4;i++){
            NSData *data=adventor(i);
            if(data.length)[fonts appendFormat:@"@font-face{font-family:'TeX Gyre Adventor';font-weight:%u;font-style:%@;src:url(data:font/otf;base64,%@) format('opentype')}\n",i<2?400:700,i%2?@"italic":@"normal",[data base64EncodedStringWithOptions:0]];
        }
    }
    return fonts;
}
@interface MTLocalScheme : NSObject<WKURLSchemeHandler>
@end
@implementation MTLocalScheme
- (void)webView:(WKWebView *)webView startURLSchemeTask:(id<WKURLSchemeTask>)task {
    NSURL *url=task.request.URL;
    NSString *name=[url.path hasPrefix:@"/"]?[url.path substringFromIndex:1]:@"";
    if(getenv("MILKTOWN_TRACE"))NSLog(@"Loading %@",name);
    NSData *data=[url.host isEqual:@"assets"]?localAsset(name):nil;
    if(!data){
        if(getenv("MILKTOWN_TRACE"))NSLog(@"Offline asset not found: %@",name);
        [task didFailWithError:[NSError errorWithDomain:NSURLErrorDomain code:NSURLErrorFileDoesNotExist userInfo:nil]];
        return;
    }
    NSURLResponse *response=[[NSURLResponse alloc]initWithURL:url MIMEType:@"application/javascript" expectedContentLength:data.length textEncodingName:@"utf-8"];
    [task didReceiveResponse:response];[task didReceiveData:data];[task didFinish];
}
- (void)webView:(WKWebView *)webView stopURLSchemeTask:(id<WKURLSchemeTask>)task {}
@end
static NSString *headerText(NSString *template,NSDictionary *a,NSInteger page,NSInteger pages){
    if(!template.length)return @"";
    NSString *today=text(a[@"variables"][@"today"]);
    NSDictionary *fields=a[@"metadata"];
    NSDictionary *vars=@{@"title":text(a[@"title"]),@"filename":text(a[@"filename"]),
        @"author":text(fields[@"author"]),@"subject":text(fields[@"subject"]),
        @"pageNo":@(page).stringValue,@"pageCount":@(pages).stringValue,@"totalPages":@(pages).stringValue,
        @"date":text(fields[@"date"]).length?fields[@"date"]:today,@"today":today};
    static NSRegularExpression *pattern;
    if(!pattern)pattern=[NSRegularExpression regularExpressionWithPattern:@"\\$\\{([\\w.-]+)\\}" options:0 error:nil];
    NSMutableString *result=[template mutableCopy];
    for(NSTextCheckingResult *match in [[pattern matchesInString:template options:0 range:NSMakeRange(0,template.length)] reverseObjectEnumerator]){
        NSString *key=[template substringWithRange:[match rangeAtIndex:1]];
        NSString *value=vars[key]?:a[@"variables"][key];
        if([value isKindOfClass:NSString.class])[result replaceCharactersInRange:match.range withString:value];
    }
    return result;
}
static void drawHeader(NSString *s,CGFloat w,CGFloat left,CGFloat y){
    if(!s.length)return;
    NSDictionary *attrs=@{NSFontAttributeName:[NSFont systemFontOfSize:9.5],NSForegroundColorAttributeName:[NSColor colorWithWhite:0.43 alpha:1]};
    CGFloat width=MIN(w,[s sizeWithAttributes:attrs].width);
    [s drawInRect:NSMakeRect(left+(w-width)/2,y,width,15) withAttributes:attrs];
}
static NSData *paginatePDF(NSArray<NSData*> *parts,NSDictionary *a,NSDictionary *info){
    CGFloat w=[a[@"width"] doubleValue],h=[a[@"height"] doubleValue];
    NSArray *m=a[@"margins"];
    CGFloat mt=[m[0] doubleValue],mb=[m[1] doubleValue],ml=[m[2] doubleValue],mr=[m[3] doubleValue];
    CGRect paper=CGRectMake(0,0,w,h);
    if(!parts.count)return nil;
    NSMutableData *paged=[NSMutableData data];
    CGDataConsumerRef consumer=CGDataConsumerCreateWithCFData((__bridge CFMutableDataRef)paged);
    NSDictionary *fields=a[@"metadata"];
    NSMutableDictionary *meta=[@{(__bridge NSString*)kCGPDFContextTitle:text(a[@"title"]),
        (__bridge NSString*)kCGPDFContextCreator:text(fields[@"creator"]).length?fields[@"creator"]:@"Milktown"} mutableCopy];
    if(text(fields[@"author"]).length)meta[(__bridge NSString*)kCGPDFContextAuthor]=fields[@"author"];
    if(text(fields[@"subject"]).length)meta[(__bridge NSString*)kCGPDFContextSubject]=fields[@"subject"];
    if([fields[@"keywords"] isKindOfClass:NSArray.class])meta[(__bridge NSString*)kCGPDFContextKeywords]=fields[@"keywords"];
    CGContextRef pdf=CGPDFContextCreate(consumer,&paper,(__bridge CFDictionaryRef)meta);CGDataConsumerRelease(consumer);
    if(!pdf)return nil;
    NSArray<NSNumber*> *breaks=info[@"breaks"];
    for(NSUInteger index=0;index<parts.count;index++){
        CGDataProviderRef provider=CGDataProviderCreateWithCFData((__bridge CFDataRef)parts[index]);
        CGPDFDocumentRef source=CGPDFDocumentCreateWithProvider(provider);CGDataProviderRelease(provider);
        CGPDFPageRef original=source?CGPDFDocumentGetPage(source,1):NULL;
        if(!original){
            if(source)CGPDFDocumentRelease(source);
            CGPDFContextClose(pdf);CGContextRelease(pdf);return nil;
        }
        CGRect src=CGPDFPageGetBoxRect(original,kCGPDFMediaBox);
        CGFloat factor=(w-ml-mr)/MAX(1,src.size.width);
        CGFloat srcH=src.size.height*factor;
        CGPDFContextBeginPage(pdf,NULL);
        CGContextSaveGState(pdf);
        CGFloat top=breaks[index].doubleValue;
        CGFloat bottom=index+1<breaks.count?breaks[index+1].doubleValue:top+srcH;
        CGFloat visible=MAX(0,MIN(h-mt-mb,bottom-top));
        CGContextClipToRect(pdf,CGRectMake(ml,h-mt-visible,w-ml-mr,visible));
        CGContextTranslateCTM(pdf,ml,h-mt-srcH);
        CGContextScaleCTM(pdf,factor,factor);
        CGContextDrawPDFPage(pdf,original);
        CGContextRestoreGState(pdf);
        for(NSArray *anchor in info[@"anchors"]){
            CGFloat y=[anchor[1] doubleValue];
            if(y<top||y>=bottom)continue;
            CGPDFContextAddDestinationAtPoint(pdf,(__bridge CFStringRef)anchor[0],CGPointMake(ml,h-mt-y+top));
        }
        for(NSArray *link in info[@"links"]){
            CGFloat x=[link[1] doubleValue],y=[link[2] doubleValue],lw=[link[3] doubleValue],lh=[link[4] doubleValue];
            if(y+lh<=top||y>=bottom)continue;
            CGRect hit=CGRectIntersection(CGRectMake(ml+x,h-mt-y+top-lh,lw,lh),CGRectMake(ml,h-mt-visible,w-ml-mr,visible));
            if(CGRectIsEmpty(hit))continue;
            NSString *target=text(link[0]);
            if([target hasPrefix:@"mt-"]){
                CGPDFContextSetDestinationForRect(pdf,(__bridge CFStringRef)target,hit);
            }else{
                NSURL *url=[NSURL URLWithString:target];
                if(url&&[@[@"http",@"https",@"mailto",@"tel"] containsObject:url.scheme.lowercaseString])
                    CGPDFContextSetURLForRect(pdf,(__bridge CFURLRef)url,hit);
            }
        }
        if(mt>13||mb>13){
            [NSGraphicsContext saveGraphicsState];
            NSGraphicsContext.currentContext=[NSGraphicsContext graphicsContextWithCGContext:pdf flipped:NO];
            NSString *header=headerText(text(a[@"header"]),a,index+1,breaks.count);
            NSString *footer=headerText(text(a[@"footer"]),a,index+1,breaks.count);
            if([a[@"numbers"] boolValue]&&![text(a[@"footer"]) containsString:@"${pageNo}"]&&![text(a[@"header"]) containsString:@"${pageNo}"]){
                footer=footer.length?[footer stringByAppendingFormat:@"   %lu",index+1]:@(index+1).stringValue;
            }
            if(mt>13)drawHeader(header,w-ml-mr,ml,h-mt*0.52-7);
            if(mb>13)drawHeader(footer,w-ml-mr,ml,mb*0.52-8);
            [NSGraphicsContext restoreGraphicsState];
        }
        CGPDFContextEndPage(pdf);
        CGPDFDocumentRelease(source);
    }
    if([a[@"outline"] boolValue]&&[info[@"outline"] count]){
        NSString *children=(__bridge NSString*)kCGPDFOutlineChildren;
        NSMutableDictionary *root=[NSMutableDictionary dictionary];
        NSMutableArray *stack=[NSMutableArray arrayWithObject:root];
        NSMutableArray *levels=[NSMutableArray arrayWithObject:@0];
        for(NSArray *heading in info[@"outline"]){
            CGFloat y=[heading[1] doubleValue];NSUInteger index=0;NSInteger level=[heading[2] integerValue];
            while(index+1<breaks.count&&breaks[index+1].doubleValue<=y)index++;
            CGRect dest=CGRectMake(ml,h-mt-y+breaks[index].doubleValue-20,w-ml-mr,20);
            NSMutableDictionary *item=[@{(__bridge NSString*)kCGPDFOutlineTitle:text(heading[0]),
                (__bridge NSString*)kCGPDFOutlineDestination:@(index+1),
                (__bridge NSString*)kCGPDFOutlineDestinationRect:CFBridgingRelease(CGRectCreateDictionaryRepresentation(dest))} mutableCopy];
            while(levels.count>1&&[levels.lastObject integerValue]>=level){[stack removeLastObject];[levels removeLastObject];}
            NSMutableDictionary *parent=stack.lastObject;
            if(!parent[children])parent[children]=[NSMutableArray array];
            [parent[children] addObject:item];[stack addObject:item];[levels addObject:@(level)];
        }
        CGPDFContextSetOutline(pdf,(__bridge CFDictionaryRef)root);
    }
    CGPDFContextClose(pdf);CGContextRelease(pdf);return paged;
}
@interface MTSurface : NSObject<WKNavigationDelegate>
@property(nonatomic,strong) WKWebView *view;
@property(nonatomic,strong) NSNumber *token;
@property(nonatomic,copy) NSString *op;
@property(nonatomic,copy) NSDictionary *args;
@property(nonatomic,weak) NSWindow *parent;
@property(nonatomic,strong) NSPrintInfo *printSettings;
@property(nonatomic,strong) NSPrintOperation *printJob;
@property(nonatomic,assign) BOOL reusable;
@property(nonatomic,assign) BOOL physics;
@property(nonatomic,assign) BOOL finished;
@end
static NSMutableDictionary<NSNumber*,MTSurface*> *activeSurfaces;
static NSMutableArray<MTSurface*> *idleSurfaces;
@implementation MTSurface
- (void)complete:(NSDictionary*)response error:(NSString*)reason {
    if(self.finished)return;
    self.finished=YES;
    if(reason.length)failed(self.token,reason);
    else if(response)reply(self.token,response);
    self.args=nil;self.parent=nil;self.printJob=nil;self.printSettings=nil;
    if(self.reusable&&!reason.length&&idleSurfaces.count<3){
        [idleSurfaces addObject:self];
    }else{
        self.view.navigationDelegate=nil;
        [self.view stopLoading];self.view=nil;
    }
    // A document-modal delegate can have just this final owner.
    [activeSurfaces removeObjectForKey:self.token];
}
- (void)save:(NSData*)data warning:(NSString*)warning {
    if(self.finished)return;
    NSString *path=text(self.args[@"path"]);
    NSError *err=nil;
    if(!path.length||!data.length||![data writeToFile:path options:NSDataWritingAtomic error:&err]){
        [self complete:nil error:err.localizedDescription?:@"Cannot write export"];return;
    }
    [self complete:@{@"path":path,@"warning":warning?:@""} error:nil];
}
- (void)finishPicture:(NSImage*)image error:(NSError*)error info:(NSDictionary*)info {
    if(self.finished)return;
    if(!image){[self complete:nil error:error.localizedDescription?:@"Cannot render image"];return;}
    NSString *kind=self.args[@"kind"];
    if([self.op isEqual:@"render"]){
        image.size=NSMakeSize([info[@"width"] doubleValue],[info[@"height"] doubleValue]);
        bitmapReady(self.token,image);
        [self complete:nil error:nil];return;
    }
    if([kind isEqual:@"copy-image"]){
        NSPasteboard *p=activePasteboard();
        BOOL fresh=self.token.unsignedLongLongValue==newestCopy && p.changeCount==[self.args[@"generation"] integerValue];
        if(fresh){[p clearContents];fresh=[p writeObjects:@[image]];}
        [self complete:@{@"changed":@(fresh)} error:nil];return;
    }
    NSBitmapImageRep *rep=[NSBitmapImageRep imageRepWithData:image.TIFFRepresentation];
    BOOL jpeg=[self.args[@"imageFormat"] isEqual:@"JPEG"];
    NSData *data=[rep representationUsingType:jpeg?NSBitmapImageFileTypeJPEG:NSBitmapImageFileTypePNG properties:@{NSImageCompressionFactor:@0.93}];
    [self save:data warning:info[@"warning"]];
}
- (void)pageLayoutDidEnd:(NSPageLayout *)panel returnCode:(NSInteger)code contextInfo:(void *)context {
    if(code==NSModalResponseOK)NSPrintInfo.sharedPrintInfo=self.printSettings;
    [self complete:@{@"ok":code==NSModalResponseOK ? @YES : @NO} error:nil];
}
- (void)printOperationDidRun:(NSPrintOperation *)job success:(BOOL)success contextInfo:(void *)context {
    // Let AppKit finish unwinding the print operation before releasing it.
    dispatch_async(dispatch_get_main_queue(),^{ [self complete:@{@"ok":@(success)} error:nil]; });
}
- (void)printPart:(NSMutableArray*)parts info:(NSDictionary*)info {
    if(self.finished)return;
    NSArray *breaks=info[@"breaks"];
    NSUInteger index=parts.count;
    if(index==breaks.count){
        NSData *data=paginatePDF(parts,self.args,info);
        if(!data.length){[self complete:nil error:@"Could not create PDF"];return;}
        if([self.args[@"kind"] isEqual:@"pdf"]){[self save:data warning:info[@"warning"]];return;}
        PDFDocument *doc=[[PDFDocument alloc]initWithData:data];
        NSWindow *parent=self.parent;
        if(!parent||parent.attachedSheet){[self complete:nil error:@"The document is not available for printing"];return;}
        NSPrintOperation *job=[doc printOperationForPrintInfo:self.printSettings scalingMode:kPDFPrintPageScaleToFit autoRotate:YES];
        if(!job){[self complete:nil error:@"Could not prepare printing"];return;}
        self.printJob=job;
        job.jobTitle=text(self.args[@"title"]);
        job.showsPrintPanel=YES;
        [job runOperationModalForWindow:parent delegate:self didRunSelector:@selector(printOperationDidRun:success:contextInfo:) contextInfo:NULL];
        return;
    }
    CGFloat top=[breaks[index] doubleValue];
    CGFloat bottom=index+1<breaks.count?[breaks[index+1] doubleValue]:[info[@"height"] doubleValue];
    WKPDFConfiguration *config=[WKPDFConfiguration new];
    config.rect=CGRectMake(0,top,[info[@"width"] doubleValue],MAX(1,bottom-top));
    [self.view callAsyncJavaScript:@"return window.__printPage(index)" arguments:@{@"index":@(index)}
        inFrame:nil inContentWorld:WKContentWorld.pageWorld completionHandler:^(id value,NSError *layoutError){
        if(self.finished)return;
        if(layoutError){[self complete:nil error:layoutError.localizedDescription];return;}
        [self.view createPDFWithConfiguration:config completionHandler:^(NSData *payload,NSError *error){
            if(!payload){[self complete:nil error:error.localizedDescription?:@"PDF page generation failed"];return;}
            [parts addObject:payload];[self printPart:parts info:info];
        }];
    }];
}
- (void)finishLayout:(NSDictionary*)info {
    if(self.finished)return;
    if(text(info[@"error"]).length){[self complete:nil error:info[@"error"]];return;}
    if(info[@"mathml"]){
        [self complete:@{@"mathml":info[@"mathml"],@"generation":self.args[@"generation"]} error:nil];return;
    }
    if([self.op isEqual:@"paste-html"]||[self.op isEqual:@"css"]){[self complete:info error:nil];return;}
    if(info[@"html"] && self.args[@"clipboard"]){
        NSMutableDictionary *data=[self.args[@"clipboard"] mutableCopy];
        if([data[@"id"] isEqual:@"copy-html"]){
            data[@"markdown"]=data[@"text"]=info[@"html"];
        }else{data[@"html"]=info[@"html"];}
        data[@"ticket"]=self.token;
        id generation=systemAction(@"copy",data,nil);
        [self complete:@{@"changed":(generation?@YES:@NO),@"warning":text(info[@"warning"])} error:nil];
        return;
    }
    if(info[@"svg"]){[self save:[info[@"svg"] dataUsingEncoding:NSUTF8StringEncoding] warning:nil];return;}
    if(info[@"html"]){[self save:[info[@"html"] dataUsingEncoding:NSUTF8StringEncoding] warning:info[@"warning"]];return;}
    CGFloat width=MAX(1,[info[@"width"] doubleValue]),height=MAX(1,ceil([info[@"height"] doubleValue]));
    NSString *kind=self.args[@"kind"];BOOL pdf=[kind isEqual:@"pdf"]||[kind isEqual:@"print"];
    if(!isfinite(width)||!isfinite(height)||width>18000||height>(pdf?500000:50000)){
        [self complete:nil error:@"Document exceeds WebKit’s drawing area"];return;
    }
    CGRect rect=CGRectMake(0,0,width,height);
    if(height>self.view.frame.size.height){
        [self.view setFrameSize:NSMakeSize(self.view.frame.size.width,ceil(height)+2.)];
        [self.view evaluateJavaScript:@"document.documentElement.offsetHeight" completionHandler:^(id value,NSError *error){
            if(!self.finished)[self finishLayout:info];
        }];
        return;
    }
    if(pdf){[self printPart:[NSMutableArray array] info:info];return;}
    WKSnapshotConfiguration *config=[WKSnapshotConfiguration new];
    config.rect=rect;config.afterScreenUpdates=YES;
    CGFloat multiplier=MIN(2.0,MIN(16000.0/MAX(width,height),sqrt(56000000.0/(width*height))));
    CGFloat scale=MAX(1,NSScreen.mainScreen.backingScaleFactor);
    if([self.args[@"kind"] isEqual:@"image"]){
        NSString *quality=text(self.args[@"quality"]);
        CGFloat requested=[quality isEqual:@"Medium"]?1:[quality isEqual:@"High"]?1.5:[quality isEqual:@"Best"]?scale:2;
        multiplier=MIN(requested,multiplier);
    }
    config.snapshotWidth=@(MAX(1,ceil(width*multiplier/scale)));
    [self.view takeSnapshotWithConfiguration:config completionHandler:^(NSImage *image,NSError *error){
        [self finishPicture:image error:error info:info];
    }];
}
- (void)execute {
    static NSString *script;
#ifdef MILKTOWN_NATIVE_COVERAGE
    if(!script)script=[MTWebCoverage script];
#endif
    if(!script)script=[NSString stringWithContentsOfURL:[resourceRoot() URLByAppendingPathComponent:@"offscreen.js"] encoding:NSUTF8StringEncoding error:NULL];
    if(!script){[self complete:nil error:@"Missing offscreen.js"];return;}
    NSMutableDictionary *args=[self.args mutableCopy];
    if([self.op isEqual:@"export"]||[self.op isEqual:@"css"]){
        NSString *css=args[@"css"];
        if(css)args[@"css"]=[embeddedFaces(css) stringByAppendingString:css];
    }
    [self.view callAsyncJavaScript:script arguments:@{@"args":args,@"op":self.op} inFrame:nil inContentWorld:WKContentWorld.pageWorld completionHandler:^(id value,NSError *error){
        if(error||![value isKindOfClass:NSDictionary.class]){
            if(getenv("MILKTOWN_TRACE"))NSLog(@"WebKit error: %@",error);
            [self complete:nil error:error.userInfo[@"WKJavaScriptExceptionMessage"]?:error.localizedDescription?:@"Offscreen renderer failed"];
        }else [self finishLayout:value];
    }];
}
- (void)webView:(WKWebView*)view didFinishNavigation:(WKNavigation*)navigation{[self execute];}
- (void)webView:(WKWebView*)view didFailNavigation:(WKNavigation*)navigation withError:(NSError*)error{[self complete:nil error:error.localizedDescription];}
- (void)webViewWebContentProcessDidTerminate:(WKWebView*)view{[self complete:nil error:@"WebKit process ended"];}
- (void)run {
    NSDictionary *a=self.args;
    self.reusable=[self.op isEqual:@"render"] && ![text(a[@"source"]) containsString:@"\\require"];
    CGFloat width=MAX(1,[a[@"width"] doubleValue]);
    if([a[@"kind"] isEqual:@"pdf"]||[a[@"kind"] isEqual:@"print"])width=MAX(1,width-[a[@"margins"][2] doubleValue]-[a[@"margins"][3] doubleValue]);
    CGRect frame=CGRectMake(0,0,width,900);
    if(self.view){self.view.frame=frame;[self execute];return;}
    WKWebViewConfiguration *configuration=[WKWebViewConfiguration new];
#ifdef MILKTOWN_NATIVE_COVERAGE
    [configuration.userContentController addScriptMessageHandler:[MTWebCoverage new] name:@"coverage"];
#endif
    configuration.websiteDataStore=WKWebsiteDataStore.nonPersistentDataStore;
    configuration.preferences.javaScriptCanOpenWindowsAutomatically=NO;
    if([configuration.preferences respondsToSelector:NSSelectorFromString(@"setInactiveSchedulingPolicy:")]){
        [configuration.preferences setValue:@(2) forKey:@"inactiveSchedulingPolicy"]; // WKInactiveSchedulingPolicyNone on macOS 14+
    }
    [configuration setURLSchemeHandler:[MTLocalScheme new] forURLScheme:@"milktown"];
    WKWebView *view=[[WKWebView alloc]initWithFrame:frame configuration:configuration];
    self.view=view;view.navigationDelegate=self;view.allowsLinkPreview=NO;
    BOOL online=[self.op isEqual:@"export"]&&[a[@"online"] boolValue];
    NSString *html=[NSString stringWithFormat:
        @"<!doctype html><html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src milktown:; style-src 'unsafe-inline'; img-src data: %@; font-src data:; object-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'\"><style id='mt-style'></style></head><body><main id='mt-root'></main></body></html>",online?@"https: http:":@""];
    [view loadHTMLString:html baseURL:[NSURL URLWithString:@"milktown://assets/"]];
}
@end
static void submitExtra(NSNumber *token,NSString *op,NSDictionary *a,NSWindow *w){
    if([op isEqual:@"highlight"]){
        static dispatch_queue_t lexer;
        static dispatch_once_t once;
        dispatch_once(&once,^{lexer=dispatch_queue_create("app.milktown.syntax",DISPATCH_QUEUE_SERIAL);});
        dispatch_async(lexer,^{
            @autoreleasepool {
                NSString *colors=@"";
                @try { colors=tokens(a); } @catch (NSException *exception) { colors=@""; }
                dispatch_async(dispatch_get_main_queue(),^{reply(token,@{@"colors":colors});});
            }
        });
        return;
    }
    BOOL setup=[op isEqual:@"page-setup"];
    BOOL printing=[op isEqual:@"export"]&&[a[@"kind"] isEqual:@"print"];
    NSPrintInfo *settings=nil;
    if(setup||printing){
        if(!w||w.attachedSheet){failed(token,@"The document is not available for printing");return;}
        settings=[NSPrintInfo.sharedPrintInfo copy];
        if(printing&&settings.paperSize.width>=144&&settings.paperSize.height>=144){
            NSMutableDictionary *args=[a mutableCopy];
            NSSize size=settings.paperSize;
            args[@"width"]=@(size.width);
            args[@"height"]=@(size.height);
            NSMutableArray *m=[a[@"margins"] mutableCopy];
            for(int i=0;i<4;i+=2){
                double ratio=MIN(1,((i?size.width:size.height)-100)/MAX(1,[m[i] doubleValue]+[m[i+1] doubleValue]));
                m[i]=@([m[i] doubleValue]*ratio);m[i+1]=@([m[i+1] doubleValue]*ratio);
            }
            args[@"margins"]=m;
            a=args;
        }
    }
    if(!setup&&![op isEqual:@"render"]&&![op isEqual:@"export"]&&![op isEqual:@"figure"]&&![op isEqual:@"css"]&&![op isEqual:@"paste-html"]){
        failed(token,@"Unknown system action");return;
    }
    if(!activeSurfaces){activeSurfaces=[NSMutableDictionary dictionary];idleSurfaces=[NSMutableArray array];}
    MTSurface *surface=nil;
    BOOL physics=[a[@"physics"] boolValue];
    if([op isEqual:@"render"]&&idleSurfaces.count){
        for(NSInteger i=idleSurfaces.count-1;i>=0;i--){
            MTSurface *current=idleSurfaces[i];
            if(current.physics==physics){surface=current;[idleSurfaces removeObjectAtIndex:i];break;}
        }
        if(!surface&&idleSurfaces.count>=3)[idleSurfaces removeObjectAtIndex:0];
    }
    if(!surface)surface=[MTSurface new];
    surface.physics=physics;
    surface.op=op;surface.token=token;surface.finished=NO;surface.args=a;surface.parent=w;activeSurfaces[token]=surface;
    surface.printSettings=settings;
    if(setup){
        [[NSPageLayout pageLayout] beginSheetWithPrintInfo:settings modalForWindow:w delegate:surface
            didEndSelector:@selector(pageLayoutDidEnd:returnCode:contextInfo:) contextInfo:NULL];
        return;
    }
    [surface run];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,32*NSEC_PER_SEC),dispatch_get_main_queue(),^{
        MTSurface *running=activeSurfaces[token];if(!running||running.printJob)return;
        [running complete:nil error:@"Offscreen rendering timed out"];
    });
}

