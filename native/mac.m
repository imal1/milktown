#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <PDFKit/PDFKit.h>
#import <JavaScriptCore/JavaScriptCore.h>
#import <compression.h>
#import <ImageIO/ImageIO.h>
#import <CoreText/CoreText.h>

typedef struct { uint8_t *data; uint32_t width,height; } MTBitmap;
static NSMutableDictionary<NSNumber*,NSDictionary*> *replies;
static NSMutableDictionary<NSNumber*,NSImage*> *bitmaps;
static NSMutableSet<NSNumber*> *abandoned;
static NSString *str(const char *c){return [NSString stringWithUTF8String:c?:""] ?: @"";}
static NSURL *file(NSString *path){return [NSURL fileURLWithPath:path?:@""];}
static NSString *text(id obj){return [obj isKindOfClass:NSString.class]?obj:@"";}
static id decode(const char *source){
    return [NSJSONSerialization JSONObjectWithData:[str(source) dataUsingEncoding:NSUTF8StringEncoding] options:NSJSONReadingFragmentsAllowed error:nil]?:@{};
}
static NSData *jsonData(id value){
    return [NSJSONSerialization dataWithJSONObject:value?:NSNull.null options:NSJSONWritingFragmentsAllowed error:nil];
}
static NSString *jsonString(id value){return [[NSString alloc]initWithData:jsonData(value) encoding:NSUTF8StringEncoding]?:@"null";}
// Keep file identity for the current session. File reference URLs must never
// be persisted to disk or reused after relaunching.
char *mt_file_reference(const char *value,bool resolve){
    @autoreleasepool{
        NSURL *url=resolve?[NSURL URLWithString:str(value)]:file(str(value));
        if(!url.isFileURL)return NULL;
        if(!resolve){
            NSString *identifier=url.fileReferenceURL.absoluteString;
            return identifier?strdup(identifier.UTF8String):NULL;
        }
        NSURL *target=url.filePathURL;
        if(!target||![target checkResourceIsReachableAndReturnError:nil])return NULL;
        for(NSString *part in target.pathComponents)
            if([part isEqual:@".Trash"]||[part isEqual:@".Trashes"]||[part isEqual:@".DocumentRevisions-V100"]||[part isEqual:@".TemporaryItems"])return NULL;
        return target.path?strdup(target.fileSystemRepresentation):NULL;
    }
}
static void initBridge(void){
    if(!replies){replies=[NSMutableDictionary new];bitmaps=[NSMutableDictionary new];abandoned=[NSMutableSet new];}
}
static void reply(NSNumber *token,NSDictionary *result){
    if([abandoned containsObject:token]){
        [bitmaps removeObjectForKey:token];[abandoned removeObject:token];return;
    }
    replies[token]=result?:@{@"cancel":@YES};
}
static void failed(NSNumber *token,NSString *reason){
    reply(token,@{@"error":reason?:@"Could not complete the operation"});
}
static void bitmapReady(NSNumber *token,NSImage *im){
    if(!im||im.size.width<=0||im.size.height<=0){failed(token,@"Image could not be decoded");return;}
    bitmaps[token]=im;
    reply(token,@{@"width":@(im.size.width),@"height":@(im.size.height)});
}
static MTBitmap raster(NSImage *im,NSSize sz,uint32_t tint,BOOL mask){
    if(!im||!isfinite(sz.width)||!isfinite(sz.height)||sz.width<=0||sz.height<=0)return (MTBitmap){0};
    uint32_t w=ceil(MIN(sz.width,1e8)*2),h=ceil(MIN(sz.height,1e8)*2);
    double factor=MIN(1,MIN(8192.0/MAX(w,h),sqrt(16000000.0/(w*(double)h))));
    w=MAX(1,round(w*factor));h=MAX(1,round(h*factor));
    uint8_t *pixels=calloc(w*h,4);
    if(!pixels)return (MTBitmap){0};
    CGColorSpaceRef cs=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx=CGBitmapContextCreate(pixels,w,h,8,w*4,cs,kCGBitmapByteOrder32Little|kCGImageAlphaPremultipliedFirst);
    CGColorSpaceRelease(cs);
    if(!ctx){free(pixels);return (MTBitmap){0};}
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext=[NSGraphicsContext graphicsContextWithCGContext:ctx flipped:NO];
    CGContextSetInterpolationQuality(ctx,kCGInterpolationHigh);
    CGFloat aspect=MIN(w/im.size.width,h/im.size.height);
    CGFloat width=im.size.width*aspect,height=im.size.height*aspect;
    [im drawInRect:NSMakeRect((w-width)/2,(h-height)/2,width,height) fromRect:NSZeroRect operation:NSCompositingOperationSourceOver fraction:1];
    if(mask){
        CGContextSetBlendMode(ctx,kCGBlendModeSourceIn);
        CGContextSetRGBFillColor(ctx,((tint>>16)&255)/255.,((tint>>8)&255)/255.,(tint&255)/255.,1);
        CGContextFillRect(ctx,CGRectMake(0,0,w,h));
    }
    [NSGraphicsContext restoreGraphicsState];CGContextRelease(ctx);
    for(size_t i=0;i<(size_t)w*h;i++){
        uint8_t *p=pixels+4*i;
        if(p[3]>0&&p[3]<255)for(int j=0;j<3;j++)p[j]=MIN(255,((int)p[j]*255+p[3]/2)/p[3]);
    }
    return (MTBitmap){pixels,w,h};
}
MTBitmap mt_bitmap(uint64_t key,const char *symbol,uint32_t color,uint32_t size){
    @autoreleasepool {
        if(key){
            NSImage *im=bitmaps[@(key)];[bitmaps removeObjectForKey:@(key)];
            return raster(im,im.size,0,NO);
        }
        NSImage *im=[NSImage imageWithSystemSymbolName:str(symbol) accessibilityDescription:nil];
        return raster(im,NSMakeSize(size,size),color,YES);
    }
}

// Pure Foundation entry points. A folder scan owns one compiled expression
// throughout its worker thread and never touches the AppKit bridge state.
static NSRegularExpression *compiledSearch(NSString *pattern,BOOL regex,BOOL words,BOOL sensitive){
    if(!regex)pattern=[NSRegularExpression escapedPatternForString:pattern];
    if(words)pattern=[NSString stringWithFormat:@"\\b(?:%@)\\b",pattern];
    return [NSRegularExpression regularExpressionWithPattern:pattern options:sensitive?0:NSRegularExpressionCaseInsensitive error:nil];
}
void *mt_expression(const char *pattern,bool regex,bool words,bool sensitive){
    @autoreleasepool{return (__bridge_retained void *)compiledSearch(str(pattern),regex,words,sensitive);}
}
void mt_release_expression(void *expression){
    CFRelease(expression);
}
typedef void (*MatchVisitor)(void *,size_t,size_t,const uint8_t*,size_t);
bool mt_enumerate_matches(void *expression,const uint8_t *bytes,size_t len,
                          const uint8_t *sub,size_t subLen,size_t cap,void *ctx,MatchVisitor visit){
    @autoreleasepool{
        NSRegularExpression *pattern=(__bridge NSRegularExpression *)expression;
        NSString *text=[[NSString alloc]initWithBytes:bytes length:len encoding:NSUTF8StringEncoding];
        NSString *format=sub?[[NSString alloc]initWithBytes:sub length:subLen encoding:NSUTF8StringEncoding]:nil;
        if(!cap||!text)return true;
        __block bool complete=true;
        __block size_t count=0;
        CFAbsoluteTime deadline=CFAbsoluteTimeGetCurrent()+0.30;
        @try{
            [pattern enumerateMatchesInString:text options:NSMatchingReportProgress range:NSMakeRange(0,text.length) usingBlock:^(NSTextCheckingResult *r,NSMatchingFlags flags,BOOL *stop){
                if((flags & NSMatchingInternalError)||((!r||(count&4095)==0)&&CFAbsoluteTimeGetCurrent()>deadline)){
                    complete=false; *stop=YES; return;
                }
                if(!r)return;
                if(format){
                    @autoreleasepool{
                        NSString *value=[pattern replacementStringForResult:r inString:text offset:0 template:format];
                        visit(ctx,r.range.location,NSMaxRange(r.range),(const uint8_t *)value.UTF8String,[value lengthOfBytesUsingEncoding:NSUTF8StringEncoding]);
                    }
                }else visit(ctx,r.range.location,NSMaxRange(r.range),NULL,0);
                if(++count>=cap)*stop=YES;
            }];
        }@catch(NSException *e){return false;}
        return complete;
    }
}

static id systemAction(NSString *op,NSDictionary *a,NSWindow *w);
static void submit(NSNumber *token,NSString *op,NSDictionary *a,NSWindow *w);
char *mt_call(const char *name,const char *arg,void *view){
    @autoreleasepool{
        initBridge();
        @try {
            id result=systemAction(str(name),decode(arg),[(__bridge NSView*)view window]);
            return result?strdup(jsonString(result).UTF8String):NULL;
        } @catch (NSException *e){NSLog(@"Milktown: %@",e.reason);return NULL;}
    }
}
static NSPasteboard *activePasteboard(void);
static uint64_t newestCopy;
void mt_submit(uint64_t key,const char *name,const char *arg,void *view){
    initBridge();
    NSDictionary *args=decode(arg);NSString *op=str(name);NSWindow *window=[(__bridge NSView*)view window];
    // Take the generation before queuing. A second Copy may be handled by
    // GPUI before this work even reaches the AppKit event loop.
    if([args[@"kind"] isEqual:@"copy-image"] || [args[@"kind"] isEqual:@"mathml"]){
        NSMutableDictionary *params=[args mutableCopy];
        params[@"generation"]=@(activePasteboard().changeCount);
        args=params;
        newestCopy=key;
    }else if(args[@"clipboard"]){newestCopy=key;}
    dispatch_async(dispatch_get_main_queue(),^{
        @try {submit(@(key),op,args,window);}
        @catch (NSException *e){failed(@(key),e.reason);}
    });
}
static NSPasteboard *activePasteboard(void){
    if(!getenv("MILKTOWN_TEST_CLIPBOARD"))return NSPasteboard.generalPasteboard;
    static NSPasteboard *private;
    if(!private)private=[NSPasteboard pasteboardWithUniqueName];
    return private;
}
#include "contacts.inc"
#include "document-services.inc"
static id extraAction(NSString *op,NSDictionary *a,NSWindow *w);
#include "player.inc"
#include "images.inc"
#include "update.inc"
#include "ipic.inc"
static NSTextCheckingTypes spellingTypes(NSDictionary *a){
    return NSTextCheckingTypeSpelling | ([a[@"grammar"] boolValue] ? NSTextCheckingTypeGrammar : 0);
}
static NSArray *spellingRanges(NSArray<NSTextCheckingResult*> *results,NSUInteger length){
    NSMutableArray *ranges=[NSMutableArray new];
    for(NSTextCheckingResult *item in results){
        NSRange r=item.range;
        if(r.location==NSNotFound||r.length==0||NSMaxRange(r)>length)continue;
        BOOL grammar=item.resultType==NSTextCheckingTypeGrammar;
        if(grammar&&item.grammarDetails.count){
            for(NSDictionary *detail in item.grammarDetails){
                NSValue *fragment=detail[NSGrammarRange];
                if(!fragment)continue;
                NSRange local=fragment.rangeValue;
                if(local.location!=NSNotFound&&local.length&&NSMaxRange(local)<=r.length)
                    [ranges addObject:@[@(r.location+local.location),@(r.location+NSMaxRange(local)),@YES]];
            }
        }else [ranges addObject:@[@(r.location),@(NSMaxRange(r)),@(grammar)]];
    }
    return ranges;
}
static id systemAction(NSString *op,NSDictionary *a,NSWindow *w){
    if([op isEqual:@"today"]){
        NSDateFormatter *day=[NSDateFormatter new];
        day.locale=[NSLocale localeWithLocaleIdentifier:@"en_US_POSIX"];
        day.dateFormat=@"yyyy-MM-dd";
        return @{@"date":[day stringFromDate:NSDate.date]};
    }
    if([op hasPrefix:@"play-"])return playerAction(op,a);
    if([op isEqual:@"sample-images"]){
        for(NSString *path in a[@"paths"]){
            NSBitmapImageRep *image=[[NSBitmapImageRep alloc]initWithBitmapDataPlanes:nil pixelsWide:32 pixelsHigh:32 bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:128 bitsPerPixel:32];
            if(!image.bitmapData)return @NO;
            BOOL apple=[path.lastPathComponent isEqual:@"Apple.png"];
            for(int y=0;y<32;y++)for(int x=0;x<32;x++){
                uint8_t *p=image.bitmapData+4*(32*y+x);
                p[0]=apple?215:40;p[1]=80+4*y;p[2]=apple?42:200;p[3]=(x-16)*(x-16)+(y-16)*(y-16)<190?255:0;
            }
            NSData *bytes=[image representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
            if(![bytes writeToURL:file(path) options:NSDataWritingWithoutOverwriting error:nil])return @NO;
        }
        return @YES;
    }
    if([op isEqual:@"store-image"])return storeImage(a);
    if([op isEqual:@"forget"]){
        NSNumber *token=a[@"id"];
        if(!replies[token])[abandoned addObject:token];
        [contactSelections[token] finish:nil];
        [activeImages[token] invalidateAndCancel];
        [activeUpdates[token] invalidateAndCancel];
        [activeUpdates removeObjectForKey:token];
        [downloadedImages removeObjectForKey:token];
        [replies removeObjectForKey:token];[bitmaps removeObjectForKey:token];return nil;
    }
    if([op isEqual:@"poll"]){id value=replies[a[@"id"]];[replies removeObjectForKey:a[@"id"]];return value;}
    if([op hasPrefix:@"services-"])return serviceAction(op,a,w);
    if([op isEqual:@"font-info"]){
        NSData *data=[NSData dataWithContentsOfFile:text(a[@"path"]) options:NSDataReadingMappedIfSafe error:nil];
        if(!data.length || data.length>32*1024*1024)return nil;
        NSArray *faces=CFBridgingRelease(CTFontManagerCreateFontDescriptorsFromData((__bridge CFDataRef)data));
        if(!faces.count)return nil;
        CTFontDescriptorRef descriptor=(__bridge CTFontDescriptorRef)faces.firstObject;
        NSString *name=CFBridgingRelease(CTFontDescriptorCopyAttribute(descriptor,kCTFontFamilyNameAttribute));
        if(!name.length)return nil;
        return @{@"family":name,@"base64":[data base64EncodedStringWithOptions:0]};
    }
    if([op isEqual:@"resume-windows"])return @(!getenv("MILKTOWN_HOME")&&[NSUserDefaults.standardUserDefaults boolForKey:@"NSQuitAlwaysKeepsWindows"]);
    if([op isEqual:@"locale"])return @([NSLocale.preferredLanguages.firstObject hasPrefix:@"zh"]);
    if([op isEqual:@"word-range"]){
        NSString *value=text(a[@"text"]);
        NSUInteger pos=[a[@"index"] unsignedIntegerValue];
        if(!value.length||pos>value.length)return nil;
        __block NSArray *range=nil;
        [value enumerateSubstringsInRange:NSMakeRange(0,value.length)
             options:NSStringEnumerationByWords|NSStringEnumerationSubstringNotRequired|NSStringEnumerationLocalized
             usingBlock:^(NSString *s,NSRange r,NSRange enclosing,BOOL *stop){
                if(NSLocationInRange(pos,r)||(pos==value.length&&pos==NSMaxRange(r))){
                    range=@[@(r.location),@(NSMaxRange(r))];*stop=YES;
                }else if(r.location>pos){*stop=YES;}
             }];
        return range;
    }
    if([op isEqual:@"definition"]){
        NSView *view=w.contentView;
        NSString *value=text(a[@"text"]);
        if(!view||!value.length)return @NO;
        CGFloat y=[a[@"y"] doubleValue];
        NSPoint origin=NSMakePoint([a[@"x"] doubleValue],view.isFlipped?y:NSHeight(view.bounds)-y);
        NSAttributedString *word=[[NSAttributedString alloc]initWithString:value];
        dispatch_async(dispatch_get_main_queue(),^{
            if(view.window.isKeyWindow)[view showDefinitionForAttributedString:word atPoint:origin];
        });
        return @YES;
    }
    if([op isEqual:@"copy"]){
        NSPasteboard *p=activePasteboard();
        if(a[@"ticket"] && [a[@"ticket"] unsignedLongLongValue]!=newestCopy)return nil;
        if(a[@"generation"] && [a[@"generation"] integerValue]!=p.changeCount)return nil;
        [p clearContents];
        [p setString:text(a[@"text"]) forType:NSPasteboardTypeString];
        if(a[@"markdown"]!=NSNull.null)[p setString:text(a[@"markdown"]?:a[@"text"]) forType:@"io.milktown.markdown"];
        if([text(a[@"html"]) length])[p setString:a[@"html"] forType:NSPasteboardTypeHTML];
        return @(p.changeCount);
    }
    if([op isEqual:@"copy-file-list"]){
        NSMutableArray *files=[NSMutableArray array];
        for(NSString *path in a[@"paths"]){
            if(![path isAbsolutePath]||![NSFileManager.defaultManager fileExistsAtPath:path])return @NO;
            [files addObject:file(path)];
        }
        if(!files.count)return @NO;
        NSPasteboard *board=activePasteboard();
        newestCopy=0;
        [board clearContents];
        return @([board writeObjects:files]);
    }
    if([op isEqual:@"has-file-list"]){
        return @([activePasteboard() canReadObjectForClasses:@[NSURL.class] options:@{NSPasteboardURLReadingFileURLsOnlyKey:@YES}]);
    }
    if([op isEqual:@"paste-file-list"]){
        NSArray *urls=[activePasteboard() readObjectsForClasses:@[NSURL.class] options:@{NSPasteboardURLReadingFileURLsOnlyKey:@YES}];
        return [urls valueForKey:@"path"]?:@[];
    }
    if([op isEqual:@"paste-link"]){
        NSPasteboard *p=activePasteboard();
        return [p stringForType:NSPasteboardTypeURL]?:[p stringForType:NSPasteboardTypeString];
    }
    if([op isEqual:@"paste"]){
        NSPasteboard *p=activePasteboard();
        NSURL *u=[NSURL URLFromPasteboard:p];
        NSArray *urls=[p readObjectsForClasses:@[NSURL.class] options:@{NSPasteboardURLReadingFileURLsOnlyKey:@YES}];
        NSString *source=[p stringForType:@"io.milktown.markdown"];
        NSString *plain=[p stringForType:NSPasteboardTypeString],*html=[p stringForType:NSPasteboardTypeHTML];
        if(!html.length && !source && [p availableTypeFromArray:@[NSPasteboardTypeRTF]]){
            NSData *data=[p dataForType:NSPasteboardTypeRTF];
            if(data.length&&data.length<=8388608){
                NSAttributedString *rich=[[NSAttributedString alloc] initWithRTF:data documentAttributes:NULL];
                if(!plain)plain=rich.string;
                NSData *converted=[rich dataFromRange:NSMakeRange(0,rich.length) documentAttributes:@{NSDocumentTypeDocumentAttribute:NSHTMLTextDocumentType,NSCharacterEncodingDocumentAttribute:@(NSUTF8StringEncoding)} error:NULL];
                if(converted)html=[[NSString alloc] initWithData:converted encoding:NSUTF8StringEncoding];
            }
        }
        return @{@"ours":(source?@YES:@NO),@"markdown":source?:@"",@"text":plain?:@"",@"generation":@(p.changeCount),
                @"html":html?:@"",
                @"file":u.fileURL?u.path:@"",@"files":[urls valueForKey:@"path"]?:@[],
                @"image":([p availableTypeFromArray:@[NSPasteboardTypePNG,NSPasteboardTypeTIFF]]?@YES:@NO)};
    }
    if([op isEqual:@"paste-image"]){
        NSPasteboard *p=activePasteboard();
        NSData *data=[p dataForType:NSPasteboardTypePNG];
        if(!data){
            NSData *tiff=[p dataForType:NSPasteboardTypeTIFF];
            NSBitmapImageRep *rep=tiff?[NSBitmapImageRep imageRepWithData:tiff]:nil;
            data=[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        }
        return @([data writeToURL:file(a[@"path"]) options:NSDataWritingWithoutOverwriting error:nil]);
    }
    if(getenv("MILKTOWN_TEST_CLIPBOARD") &&
       ([op isEqual:@"open"] || [op isEqual:@"reveal"] || [op isEqual:@"clearRecent"]))return @NO;
    if([op isEqual:@"keyboard-shortcuts"]){
        if(getenv("MILKTOWN_TEST_CLIPBOARD"))return @NO;
        NSString *pane;
        if(NSProcessInfo.processInfo.operatingSystemVersion.majorVersion>=13)pane=@"x-apple.systempreferences:com.apple.Keyboard-Settings.extension?Shortcuts";
        else pane=@"x-apple.systempreferences:com.apple.preference.keyboard?Shortcuts";
        return @([NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:pane]]);
    }
    if([op isEqual:@"open"]){
        NSURL *url=a[@"url"]?[NSURL URLWithString:a[@"url"]]:file(a[@"path"]);
        if(!url)return @NO;
        dispatch_async(dispatch_get_main_queue(),^{[NSWorkspace.sharedWorkspace openURL:url];});return @YES;
    }
    if([op isEqual:@"reveal"]){[NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[file(a[@"path"])]];return nil;}
    if([op isEqual:@"recent"]){if(getenv("MILKTOWN_HOME"))return nil;[NSDocumentController.sharedDocumentController noteNewRecentDocumentURL:file(a[@"path"])];return nil;}
    if([op isEqual:@"clearRecent"]){if(getenv("MILKTOWN_HOME"))return nil;[NSDocumentController.sharedDocumentController clearRecentDocuments:nil];return nil;}
    if([op isEqual:@"top"]){w.level=[a[@"on"] boolValue]?NSFloatingWindowLevel:NSNormalWindowLevel;return nil;}
    if([op isEqual:@"tab"]){
        NSInteger n=[a[@"parent"] integerValue];NSWindow *parent=[NSApp windowWithWindowNumber:n];
        if(parent&&w&&parent!=w&&parent.tabGroup!=w.tabGroup){[parent addTabbedWindow:w ordered:NSWindowAbove];}
        else if(parent&&w&&parent!=w&&!parent.tabGroup){[parent addTabbedWindow:w ordered:NSWindowAbove];}
        return nil;
    }
    if([op isEqual:@"window"]){return @(w.windowNumber);}
    if([op isEqual:@"cmd"]){
        NSString *idn=text(a[@"cmd"]);
        dispatch_async(dispatch_get_main_queue(),^{
            if([idn isEqual:@"minimize"])[w miniaturize:nil];
            if([idn isEqual:@"all"])[NSApp arrangeInFront:nil];
            if([idn isEqual:@"nexttab"])[w selectNextTab:nil];
            if([idn isEqual:@"prevtab"])[w selectPreviousTab:nil];
            if([idn isEqual:@"mergetabs"])[w mergeAllWindows:nil];
            if([idn isEqual:@"movetab"])[w moveTabToNewWindow:nil];
            if([idn isEqual:@"tabs"])[w toggleTabBar:nil];
            if([idn isEqual:@"hide"])[NSApp hide:nil];
            if([idn isEqual:@"hideothers"])[NSApp hideOtherApplications:nil];
            if([idn isEqual:@"showall"])[NSApp unhideAllApplications:nil];
            if([idn isEqual:@"about"])[NSApp orderFrontStandardAboutPanel:nil];
        });return nil;
    }
    if([op isEqual:@"copy-file-image"]){
        NSImage *image=[[NSImage alloc] initWithContentsOfFile:text(a[@"path"])];
        if(!image)return @NO;
        NSPasteboard *board=activePasteboard();[board clearContents];
        return @([board writeObjects:@[image]]);
    }
    if([op isEqual:@"copy-exclusive"]){
        NSError *error=nil;
        if(![NSFileManager.defaultManager copyItemAtURL:file(a[@"path"]) toURL:file(a[@"dest"]) error:&error])
            return error.localizedDescription?:@"Could not copy the file";
        return @YES;
    }
    if([op isEqual:@"move-exclusive"]){
        NSError *error=nil;
        BOOL ok=[NSFileManager.defaultManager moveItemAtURL:file(a[@"path"]) toURL:file(a[@"dest"]) error:&error];
        return ok?nil:error.localizedDescription;
    }
    if([op isEqual:@"trash"]){
        NSError *error=nil;NSURL *target=nil;
        BOOL ok=[NSFileManager.defaultManager trashItemAtURL:file(a[@"path"]) resultingItemURL:&target error:&error];
        if(!ok)return error.localizedDescription?:@"Could not move item to Trash";
        return @{@"target":target.path?:@""};
    }
    if([op isEqual:@"spell-tag"])return @([NSSpellChecker uniqueSpellDocumentTag]);
    if([op isEqual:@"spell-close"]){[NSSpellChecker.sharedSpellChecker closeSpellDocumentWithTag:[a[@"tag"] integerValue]];return nil;}
    if([op isEqual:@"spell"]){
        NSString *s=text(a[@"text"]);
        return spellingRanges([NSSpellChecker.sharedSpellChecker checkString:s range:NSMakeRange(0,s.length) types:spellingTypes(a) options:nil inSpellDocumentWithTag:[a[@"tag"] integerValue] orthography:nil wordCount:NULL],s.length);
    }
    if([op isEqual:@"substitute"]){
        NSSpellChecker *checker=NSSpellChecker.sharedSpellChecker;
        NSString *word=text(a[@"word"]);
        if(!word.length)return nil;
        if([a[@"textReplacement"]boolValue]){
            NSString *replacement=checker.userReplacementsDictionary[word];
            if(replacement.length)return replacement;
        }
        if([a[@"autocorrect"]boolValue]){
            return [checker correctionForWordRange:NSMakeRange(0,word.length) inString:word language:checker.language inSpellDocumentWithTag:[a[@"tag"] integerValue]];
        }
        return nil;
    }
    if([op isEqual:@"learn"]){[NSSpellChecker.sharedSpellChecker learnWord:a[@"word"]];return nil;}
    if([op isEqual:@"unlearn"]){[NSSpellChecker.sharedSpellChecker unlearnWord:a[@"word"]];return nil;}
    if([op isEqual:@"ignore-word"]){[NSSpellChecker.sharedSpellChecker ignoreWord:a[@"word"] inSpellDocumentWithTag:[a[@"tag"] integerValue]];return nil;}
    if([op isEqual:@"suggest"]){
        NSString *s=text(a[@"word"]);return [NSSpellChecker.sharedSpellChecker guessesForWordRange:NSMakeRange(0,s.length) inString:s language:nil inSpellDocumentWithTag:[a[@"tag"] integerValue]];
    }
    return extraAction(op,a,w);
}
static void submitExtra(NSNumber *token,NSString *op,NSDictionary *a,NSWindow *w);
static void submit(NSNumber *token,NSString *op,NSDictionary *a,NSWindow *w){
    if([op isEqual:@"pick-contact"]){pickContact(token,a,w);return;}
    if([op isEqual:@"http-get"]){startUpdateFetch(token,a,NO);return;}
    if([op isEqual:@"download-file"]){startUpdateFetch(token,a,YES);return;}
    if([op isEqual:@"ipic"]){startIPic(token,a[@"paths"]);return;}
    if([op isEqual:@"spell"]){
        NSString *s=text(a[@"text"]);
        NSUInteger length=s.length;
        [NSSpellChecker.sharedSpellChecker requestCheckingOfString:s range:NSMakeRange(0,length) types:spellingTypes(a) options:nil inSpellDocumentWithTag:[a[@"tag"] integerValue] completionHandler:^(NSInteger sequence,NSArray<NSTextCheckingResult *> *results,NSOrthography *orthography,NSInteger wordCount){
            NSArray *ranges=spellingRanges(results,length);
            dispatch_async(dispatch_get_main_queue(),^{reply(token,@{@"ranges":ranges});});
        }];
        return;
    }
    if([op isEqual:@"openPanel"]||[op isEqual:@"savePanel"]){
        NSSavePanel *p=nil;
        if([op isEqual:@"openPanel"]){
            NSOpenPanel *panel=[NSOpenPanel openPanel];
            panel.canChooseDirectories=[a[@"folder"] boolValue]||[a[@"both"] boolValue];
            panel.canChooseFiles=![a[@"folder"] boolValue];panel.allowsMultipleSelection=[a[@"multiple"] boolValue];
            p=panel;
        }else{
            p=[NSSavePanel savePanel];p.nameFieldStringValue=text(a[@"name"]);p.canCreateDirectories=YES;
        }
        if(text(a[@"dir"]).length)p.directoryURL=file(a[@"dir"]);
        void (^done)(NSModalResponse)=^(NSModalResponse code){
            if(code!=NSModalResponseOK){reply(token,nil);return;}
            NSMutableArray *paths=[NSMutableArray array];
            if([p isKindOfClass:NSOpenPanel.class])for(NSURL *url in ((NSOpenPanel*)p).URLs)[paths addObject:url.path];
            else [paths addObject:p.URL.path];
            reply(token,@{@"paths":paths,@"path":paths.firstObject?:@""});
        };
        if(w)[p beginSheetModalForWindow:w completionHandler:done];else [p beginWithCompletionHandler:done];return;
    }
    if([op isEqual:@"image"]){
        NSString *remote=text(a[@"url"]);NSString *path=text(a[@"path"]);
        if(remote.length){
            startImage(token,a);
        }else{
            dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{
                NSImage *im=nil;
                if(text(a[@"data"]).length){NSURL *url=[NSURL URLWithString:a[@"data"]];if([url.scheme isEqual:@"data"])im=[[NSImage alloc]initWithData:[NSData dataWithContentsOfURL:url]];}
                else im=[[NSImage alloc]initWithContentsOfFile:path];
                dispatch_async(dispatch_get_main_queue(),^{bitmapReady(token,im);});
            });
        }
        return;
    }
    submitExtra(token,op,a,w);
}
#include "services.inc"
#include "offscreen.inc"


typedef struct { uint8_t *data; size_t len; } MTBytes;
// A file-system path loses the sandbox extension carried by NSFileVersion.URL.
// Resolve the selected version in the current file's coordinated read and keep
// that URL alive for the entire access. Return bytes to the usual Rust decoder.
MTBytes mt_version_bytes(const char *path,const char *expected,uint64_t token){
    @autoreleasepool {
        __block NSData *data=nil;
        NSURL *url=file(str(path));
        NSFileCoordinator *coordinator=[[NSFileCoordinator alloc] initWithFilePresenter:nil];
        NSError *error=nil;
        [coordinator coordinateReadingItemAtURL:url options:NSFileCoordinatorReadingWithoutChanges error:&error byAccessor:^(NSURL *current){
            for(NSFileVersion *v in [NSFileVersion otherVersionsOfItemAtURL:current]){
                NSURL *source=v.URL;
                if(![source.path isEqual:str(expected)]||[(id)v.persistentIdentifier hash]!=token)continue;
                BOOL scope=[source startAccessingSecurityScopedResource];
                NSError *readError=nil;
                data=[NSData dataWithContentsOfURL:source options:0 error:&readError];
                if(scope)[source stopAccessingSecurityScopedResource];
                if(readError&&getenv("MILKTOWN_TRACE"))fprintf(stderr,"NSFileVersion read failed %s %ld (scope %d)\n",readError.domain.UTF8String,(long)readError.code,scope);
                break;
            }
        }];
        if(!data)return (MTBytes){0};
        uint8_t *copy=malloc(MAX(data.length,1));
        if(!copy)return (MTBytes){0};
        if(data.length)memcpy(copy,data.bytes,data.length);
        return (MTBytes){copy,data.length};
    }
}
static NSStringEncoding encoding(const char *name){
    CFStringEncoding value=CFStringConvertIANACharSetNameToEncoding((__bridge CFStringRef)str(name));
    return value==kCFStringEncodingInvalidId?0:CFStringConvertEncodingToNSStringEncoding(value);
}
MTBytes mt_transcode(const uint8_t *bytes,size_t length,const char *src,const char *dst){
    @autoreleasepool{
        NSStringEncoding input=encoding(src),output=encoding(dst);
        if(!input||!output)return (MTBytes){0};
        NSString *text=[[NSString alloc] initWithBytes:bytes length:length encoding:input];
        NSData *encoded=[text dataUsingEncoding:output allowLossyConversion:NO];
        if(!encoded)return (MTBytes){0};
        uint8_t *copy=malloc(MAX(encoded.length,1));
        if(!copy)return (MTBytes){0};
        if(encoded.length)memcpy(copy,encoded.bytes,encoded.length);
        return (MTBytes){copy,encoded.length};
    }
}
