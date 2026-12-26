// Resource names are relative to the signed bundle. Only this allowlist is served to WebKit.
static NSURL *resourceRoot(void){
    NSString *path=NSProcessInfo.processInfo.environment[@"MILKTOWN_RESOURCES"];
    if(path.length)return file(path);
    NSURL *url=NSBundle.mainBundle.resourceURL;
    if([NSBundle.mainBundle.bundleURL.pathExtension isEqual:@"app"])return url;
    return file([NSFileManager.defaultManager.currentDirectoryPath stringByAppendingPathComponent:@"assets"]);
}
static NSData *decompressAsset(NSString *path){
    NSURL *url=[resourceRoot() URLByAppendingPathComponent:path];
    NSData *encoded=[NSData dataWithContentsOfURL:url options:NSDataReadingMappedIfSafe error:NULL];
    if(encoded.length<5)return nil;
    uint32_t len=0;memcpy(&len,encoded.bytes,4);
    if(!len||len>96*1024*1024)return nil;
    NSMutableData *result=[NSMutableData dataWithLength:len];
    if(compression_decode_buffer(result.mutableBytes,len,(const uint8_t*)encoded.bytes+4,encoded.length-4,NULL,COMPRESSION_LZMA)!=len)return nil;
    return result;
}
static NSDictionary *unpackGroup(NSString *name){
    NSData *raw=decompressAsset([@"vendor/" stringByAppendingString:name]);
    NSMutableDictionary *files=[NSMutableDictionary dictionary];
    NSUInteger i=0;const uint8_t *bytes=raw.bytes;
    while(i+8<=raw.length){
        uint32_t keyLen=0,dataLen=0;
        memcpy(&keyLen,bytes+i,4);memcpy(&dataLen,bytes+i+4,4);i+=8;
        if(i+keyLen+dataLen>raw.length||keyLen==0||keyLen>2048)return @{};
        NSString *key=[[NSString alloc]initWithBytes:bytes+i length:keyLen encoding:NSUTF8StringEncoding];
        if(!key)return @{};
        i+=keyLen;files[key]=[raw subdataWithRange:NSMakeRange(i,dataLen)];i+=dataLen;
    }
    return files;
}
extern bool mt_decode_glyphs(const uint8_t *data,size_t len,uint8_t *out,size_t size);
static NSData *originalGlyphs(NSData *packed){
    if(packed.length<8||memcmp(packed.bytes,"MTG1",4))return nil;
    uint32_t len=0;
    const uint8_t *bytes=packed.bytes;
    memcpy(&len,bytes+4,4);
    if(!len||len>32*1024*1024)return nil;
    NSMutableData *decoded=[NSMutableData dataWithLength:len];
    return mt_decode_glyphs(bytes+8,packed.length-8,decoded.mutableBytes,len)?decoded:nil;
}
static NSData *localAsset(NSString *name){
    if(!name.length||name.length>250||[name containsString:@".."]||[name containsString:@"\\"]||[name hasPrefix:@"/"])return nil;
    // Foreground and background lexers share immutable byte buffers only.
    if([name hasPrefix:@"syntax/languages/"]){
        static NSDictionary *languages;
        static dispatch_once_t once;
        dispatch_once(&once,^{languages=[unpackGroup(@"syntax.bin") copy];});
        return languages[name];
    }
    if([name isEqual:@"syntax/highlight.min.js"]){
        static NSData *highlighter;
        static dispatch_once_t once;
        dispatch_once(&once,^{highlighter=decompressAsset(@"vendor/syntax/highlight.min.js");});
        return highlighter;
    }
    static NSMutableDictionary *cache;
    if(!cache)cache=[NSMutableDictionary dictionary];
    NSString *group=nil;
    if([name hasPrefix:@"newcm/svg/dynamic/"])group=@"font.bin";
    else if([name isEqual:@"mathjax-mhchem-font-extension/svg.js"])group=@"mhchem.bin";
    else if([name hasPrefix:@"math/input/tex/extensions/"]||[name isEqual:@"math/ui/safe.js"])group=@"mathjax.bin";
    if(group){
        if(!cache[group])cache[group]=unpackGroup(group);
        if([group isEqual:@"font.bin"]){
            if(!cache[name])cache[name]=originalGlyphs(cache[group][name]);
            return cache[name];
        }
        return cache[group][name];
    }
    if(![@[@"mermaid.js",@"zenuml.js",@"sequence.js",@"raphael.js",@"underscore.js",@"flow.js",@"math/tex-svg.js"] containsObject:name])return nil;
    if(!cache[name])cache[name]=decompressAsset([@"vendor/" stringByAppendingString:name]);
    return cache[name];
}
static NSString *javascript(NSString *name){
    NSData *d=localAsset(name);
    return d?[[NSString alloc]initWithData:d encoding:NSUTF8StringEncoding]:nil;
}
static id tokens(NSDictionary *a){
    static JSContext *foreground,*background;
    JSContext *context=NSThread.isMainThread?foreground:background;
    if(!context){
        context=[JSContext new];
        if(NSThread.isMainThread)foreground=context;
        else background=context;
        [context evaluateScript:@"var window=globalThis;var self=globalThis;var console={log(){},warn(){},error(){}};"];
        [context evaluateScript:javascript(@"syntax/highlight.min.js")?:@""];
        [context evaluateScript:@"function lex(text,lang){"
            "let a=[],map={keyword:1,literal:1,selector:1,operator:1,string:2,regexp:2,number:3,attr:3,attribute:3,"
            "comment:4,quote:4,title:5,built_in:5,variable:5,function:5,type:6,meta:6,tag:7,name:7,symbol:7,params:8};"
            // One ASCII category per UTF-16 unit. Do not bridge thousands of
            // little token arrays and duplicate the source back into Rust.
            "function push(t,c){if(t)a.push(String(c).repeat(t.length))}"
            "let js=lang==='javascript'||lang==='typescript',def=false;"
            "function walk(n,c){if(typeof n==='string')return push(n,c);let scope=String(n.scope||n.kind).split('.')[0],h=map[scope]||c;"
            "if(js){if(scope==='params')h=5;else if(scope==='title'&&!def||scope==='variable'||scope==='built_in')h=0;"
            "def=scope==='keyword'&&/^(import|function|class|const|let|var|interface|as)$/.test(n.children[0])}"
            "for(let x of n.children||[])walk(x,h)}"
            "try{if(!hljs.getLanguage(lang))return '';let r=hljs.highlight(text,{language:lang,ignoreIllegals:true});walk(r._emitter.rootNode,0);return a.join('')}catch(e){return ''}}"];
    }
    NSString *lang=[[text(a[@"lang"]) componentsSeparatedByCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet].firstObject lowercaseString];
    NSDictionary *aliases=@{@"react":@"javascript",@"jsx":@"javascript",@"tsx":@"typescript",@"sh":@"bash",@"shell":@"bash",@"js":@"javascript",@"rs":@"rust",@"py":@"python",@"zsh":@"bash",@"objc":@"objectivec",@"c++":@"cpp",@"c#":@"csharp",@"vue":@"xml",@"m":@"objectivec",@"yml":@"yaml",@"tex":@"latex",@"md":@"markdown"};
    lang=aliases[lang]?:lang;
    if(!lang.length||lang.length>45)return @"";
    if(![[context[@"hljs"][@"getLanguage"] callWithArguments:@[lang]] toBool]){
        NSString *script=javascript([NSString stringWithFormat:@"syntax/languages/%@.min.js",lang]);
        if(script)[context evaluateScript:script];
    }
    JSValue *value=[context[@"lex"] callWithArguments:@[text(a[@"text"]),lang]];
    return value.isString?[value toString]:@"";
}
static NSString *dataURL(NSString *path){
    NSDictionary *mimes=@{@"jpg":@"jpeg",@"jpeg":@"jpeg",@"png":@"png",@"gif":@"gif",@"webp":@"webp",@"svg":@"svg+xml",@"ico":@"x-icon",@"tif":@"tiff",@"tiff":@"tiff",@"bmp":@"bmp",@"heif":@"heif",@"heic":@"heic",@"avif":@"avif"};
    NSString *mime=mimes[path.pathExtension.lowercaseString];
    if(!mime)return nil;
    NSDictionary *meta=[NSFileManager.defaultManager attributesOfItemAtPath:path error:NULL];
    if(![meta[NSFileType] isEqualToString:NSFileTypeRegular]||[meta[NSFileSize] unsignedLongLongValue]>64000000)return nil;
    NSData *data=[NSData dataWithContentsOfFile:path];
    if(!data)return nil;
    if(![mime isEqual:@"svg+xml"]){
        CGImageSourceRef source=CGImageSourceCreateWithData((__bridge CFDataRef)data,NULL);
        if(!source)return nil;
        CFRelease(source);
    }
    return [NSString stringWithFormat:@"data:image/%@;base64,%@",mime,[data base64EncodedStringWithOptions:0]];
}
static id extraAction(NSString *op,NSDictionary *a,NSWindow *w){
    if([op isEqual:@"properties"]){
        NSArray *keys=@[NSURLLocalizedTypeDescriptionKey,NSURLFileSizeKey,NSURLCreationDateKey,NSURLContentModificationDateKey];
        NSDictionary *info=[file(a[@"path"]) resourceValuesForKeys:keys error:NULL];
        if(!info)return nil;
        NSDateFormatter *format=[NSDateFormatter new];format.dateStyle=NSDateFormatterMediumStyle;format.timeStyle=NSDateFormatterMediumStyle;
        return @{@"kind":info[NSURLLocalizedTypeDescriptionKey]?:@"",
                 @"size":info[NSURLFileSizeKey]?[NSByteCountFormatter stringFromByteCount:[info[NSURLFileSizeKey]longLongValue] countStyle:NSByteCountFormatterCountStyleFile]:@"",
                 @"created":info[NSURLCreationDateKey]?[format stringFromDate:info[NSURLCreationDateKey]]:@"",
                 @"modified":info[NSURLContentModificationDateKey]?[format stringFromDate:info[NSURLContentModificationDateKey]]:@""};
    }
    if([op isEqual:@"initialize"]){[NSApplication sharedApplication];return @YES;}
    if([op isEqual:@"pump"]){
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:MIN(0.5,[a[@"seconds"] doubleValue])]];return nil;
    }
    if([op isEqual:@"notices"]){NSData *data=decompressAsset(@"vendor/notices.bin");return data?[[NSString alloc]initWithData:data encoding:NSUTF8StringEncoding]:nil;}
    if([op isEqual:@"languages"]){
        static NSArray *names;
        if(!names){
            NSMutableSet *values=[NSMutableSet setWithArray:@[@"mermaid",@"math",@"sequence",@"flow",@"flowchart",@"react",@"jsx",@"tsx",@"vue",@"zsh",@"sh",@"js",@"py",@"rs",@"yml",@"objc",@"tex",@"md",@"c++",@"c#"]];
            for(NSString *path in unpackGroup(@"syntax.bin")){
                [values addObject:path.lastPathComponent.stringByDeletingPathExtension.stringByDeletingPathExtension];
            }
            names=[values.allObjects sortedArrayUsingSelector:@selector(compare:)];
        }
        return names;
    }
    if([op isEqual:@"highlight"])return tokens(a);
    if([op isEqual:@"data-uri"])return dataURL(text(a[@"path"]));
    if([op isEqual:@"version"]){
        NSURL *url=file(a[@"path"]);__block BOOL ok=NO;
        NSFileCoordinator *coordinator=[[NSFileCoordinator alloc] initWithFilePresenter:nil];
        [coordinator coordinateWritingItemAtURL:url options:0 error:nil byAccessor:^(NSURL *coordinated){
            ok=[NSFileVersion addVersionOfItemAtURL:coordinated withContentsOfURL:coordinated options:0 error:nil]!=nil;
        }];
        return @(ok);
    }
    if([op isEqual:@"versions"]){
        NSMutableArray *array=[NSMutableArray array];
        NSDateFormatter *fmt=[NSDateFormatter new];fmt.dateStyle=NSDateFormatterMediumStyle;fmt.timeStyle=NSDateFormatterMediumStyle;
        NSArray *versions=[NSFileVersion otherVersionsOfItemAtURL:file(a[@"path"])];
        for(NSFileVersion *version in [versions sortedArrayUsingDescriptors:@[[NSSortDescriptor sortDescriptorWithKey:@"modificationDate" ascending:NO]]]){
            if(!version.URL.path||!version.modificationDate)continue;
            [array addObject:@{@"path":version.URL.path,@"date":[fmt stringFromDate:version.modificationDate],
                               @"token":@([(id)version.persistentIdentifier hash])}];
        }
        return array;
    }
    if([op isEqual:@"remove-version"]){
        // Re-resolve the selected historical item during the coordinated write.
        // Never pass a caller-supplied URL to a file deletion API.
        NSURL *url=file(a[@"path"]);
        NSFileCoordinator *coordinator=[[NSFileCoordinator alloc] initWithFilePresenter:nil];
        __block BOOL ok=NO;
        [coordinator coordinateWritingItemAtURL:url options:0 error:nil byAccessor:^(NSURL *coordinated){
            NSFileVersion *current=[NSFileVersion currentVersionOfItemAtURL:coordinated];
            for(NSFileVersion *version in [NSFileVersion otherVersionsOfItemAtURL:coordinated]){
                if(![version isEqual:current] && [version.URL.path isEqual:a[@"versionPath"]] &&
                   [a[@"token"] isEqual:@([(id)version.persistentIdentifier hash])]){
                    ok=[version removeAndReturnError:nil];break;
                }
            }
        }];
        return @(ok);
    }
    if([op isEqual:@"speak"]||[op isEqual:@"stop-speak"]||[op isEqual:@"pause-speak"]){
        static NSSpeechSynthesizer *synth;
        if(!synth)synth=[[NSSpeechSynthesizer alloc]initWithVoice:nil];
        static BOOL paused=NO;
        if([op isEqual:@"pause-speak"]){
            if(paused)[synth continueSpeaking];else [synth pauseSpeakingAtBoundary:NSSpeechImmediateBoundary];
            paused=!paused;return nil;
        }
        paused=NO;
        [synth stopSpeaking];
        if([op isEqual:@"speak"])[synth startSpeakingString:text(a[@"text"])];
        return nil;
    }
    return nil;
}

