// Adapter for the documented iPicUploader v1 named-pasteboard protocol.
// Use per-archive class mappings. Never accept arbitrary archived objects.
static NSString *const ipicImageType=@"net.toolinbox.ipic.pasteboard.iPicImage";
static NSString *const ipicReplyType=@"net.toolinbox.ipic.pasteboard.iPicUploadResult";
static NSString *const ipicVersion=@"net.toolinbox.ipic.pasteboard.iPicUploaderVersion";
static NSString *const ipicVersionReply=@"net.toolinbox.ipic.pasteboard.iPicUploaderVersionResult";
static NSString *const ipicRequestClass=@"net.toolinbox.iPic.iPicImage";
static NSString *const ipicResultClass=@"net.toolinbox.iPic.iPicUploadResult";

@interface MTImageEnvelope : NSObject <NSCoding>
@property(nonatomic,copy) NSString *identifier;
@property(nonatomic,copy) NSData *data;
@end
@implementation MTImageEnvelope
- (instancetype)initWithCoder:(NSCoder*)coder { return nil; }
- (void)encodeWithCoder:(NSCoder*)encoder {
    [encoder encodeInteger:1 forKey:@"version"];
    [encoder encodeObject:self.identifier forKey:@"id"];
    [encoder encodeObject:self.data forKey:@"imageData"];
}
@end

@interface MTImageLink : NSObject <NSSecureCoding>
@property(nonatomic,copy) NSString *identifier;
@property(nonatomic,copy) NSString *link;
@end
@implementation MTImageLink
+ (BOOL)supportsSecureCoding {return YES;}
- (void)encodeWithCoder:(NSCoder*)coder {}
- (instancetype)initWithCoder:(NSCoder*)coder {
    self=[super init];
    if(self){
        _identifier=[coder decodeObjectOfClass:NSString.class forKey:@"id"];
        _link=[coder decodeObjectOfClass:NSString.class forKey:@"imageLink"];
    }
    return self;
}
@end

static NSNumber *ipicBusy;
@interface MTIPicSession : NSObject
@property(nonatomic,strong) NSNumber *key;
@property(nonatomic,strong) NSPasteboard *board;
@property(nonatomic,strong) NSArray<NSString*> *paths;
@property(nonatomic,strong) NSMutableArray<NSString*> *links;
@property(nonatomic,copy) NSString *expected;
@property(nonatomic) NSInteger change;
@property(nonatomic) NSTimeInterval expires;
- (void)begin;
@end
@implementation MTIPicSession
- (void)finish:(NSString*)error {
    if(![ipicBusy isEqual:self.key])return;
    ipicBusy=nil;
    if(error)failed(self.key,error);
    else reply(self.key,@{@"urls":self.links});
}
- (void)sendNext {
    if(self.links.count==self.paths.count){[self finish:nil];return;}
    NSString *path=self.paths[self.links.count];
    NSDictionary *attributes=[[NSFileManager defaultManager]attributesOfItemAtPath:path error:nil];
    if(attributes.fileSize>64000000){[self finish:@"Image too large"];return;}
    MTImageEnvelope *item=[MTImageEnvelope new];
    item.identifier=NSUUID.UUID.UUIDString;
    item.data=[NSData dataWithContentsOfFile:path options:NSDataReadingMappedIfSafe error:nil];
    if(!item.data.length){[self finish:@"Cannot read image"];return;}
    NSKeyedArchiver *archive=[[NSKeyedArchiver alloc]initRequiringSecureCoding:NO];
    [archive setClassName:ipicRequestClass forClass:MTImageEnvelope.class];
    [archive encodeObject:item forKey:NSKeyedArchiveRootObjectKey];
    [archive finishEncoding];
    self.expected=item.identifier;
    [self.board clearContents];
    if(![self.board setData:archive.encodedData forType:ipicImageType]){
        [self finish:@"Cannot contact iPic"];return;
    }
    self.change=self.board.changeCount;
    self.expires=NSProcessInfo.processInfo.systemUptime+120;
}
- (void)readReply {
    if(!self.expected){
        NSString *version=[self.board stringForType:ipicVersionReply];
        if(version.integerValue>=1)[self sendNext];
        else if(version)[self finish:@"Incompatible iPic version"];
        return;
    }
    NSData *result=[self.board dataForType:ipicReplyType];
    if(!result.length)return;
    if(result.length>1048576){[self finish:@"Invalid iPic reply"];return;}
    NSKeyedUnarchiver *decoder=[[NSKeyedUnarchiver alloc]initForReadingFromData:result error:nil];
    decoder.requiresSecureCoding=YES;
    [decoder setClass:MTImageLink.class forClassName:ipicResultClass];
    MTImageLink *item=[decoder decodeObjectOfClass:MTImageLink.class forKey:NSKeyedArchiveRootObjectKey];
    [decoder finishDecoding];
    if(![self.expected isEqual:item.identifier])return;
    if(!item.link.length){[self finish:@"iPic upload failed"];return;}
    [self.links addObject:item.link];
    [self sendNext];
}
- (void)poll {
    if(![self.key isEqual:ipicBusy])return;
    if([abandoned containsObject:self.key]){[self finish:@"Cancelled"];return;}
    if(NSProcessInfo.processInfo.systemUptime>=self.expires){[self finish:@"iPic timed out"];return;}
    @try {
        if(self.change!=self.board.changeCount){
            self.change=self.board.changeCount;
            [self readReply];
        }
    } @catch(NSException *exception) {[self finish:@"Invalid iPic response"];return;}
    if([self.key isEqual:ipicBusy]){
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW,100*NSEC_PER_MSEC),dispatch_get_main_queue(),^{[self poll];});
    }
}
- (void)begin {
    self.links=[NSMutableArray new];
    self.expires=NSProcessInfo.processInfo.systemUptime+12;
    [self.board clearContents];
    if(![self.board setString:@"" forType:ipicVersion]){[self finish:@"Cannot contact iPic"];return;}
    self.change=self.board.changeCount;
    [self poll];
}
@end

static void startIPic(NSNumber *key, NSArray *paths) {
    if(ipicBusy){failed(key,@"iPic is busy");return;}
    NSWorkspace *ws=NSWorkspace.sharedWorkspace;
    NSURL *app=[ws URLForApplicationWithBundleIdentifier:@"net.toolinbox.ipic"];
    if(!app){failed(key,@"iPic is not installed");return;}
    ipicBusy=key;
    NSWorkspaceOpenConfiguration *config=[NSWorkspaceOpenConfiguration configuration];
    config.activates=NO;
    [ws openApplicationAtURL:app configuration:config completionHandler:^(NSRunningApplication *application,NSError *error){
        dispatch_async(dispatch_get_main_queue(),^{
            MTIPicSession *agent=[MTIPicSession new];
            agent.key=key;
            if(error||[abandoned containsObject:key]){
                [agent finish:error.localizedDescription?:@"Cancelled"];return;
            }
            agent.paths=paths;
            agent.board=[NSPasteboard pasteboardWithName:@"net.toolinbox.ipic.pasteboard"];
            [agent begin];
        });
    }];
}

