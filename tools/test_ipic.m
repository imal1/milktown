// Exercise the named-pasteboard adapter against an independent peer on a
// private pasteboard. No app launch, user files or service credentials.
#import <AppKit/AppKit.h>
static NSMutableSet *abandoned;
static NSDictionary *response;
static void failed(NSNumber *key,NSString *reason){response=@{@"error":reason?:@"failure"};}
static void reply(NSNumber *key,NSDictionary *result){response=result;}
#include "../native/ipic.inc"

@interface PeerRequest : NSObject <NSSecureCoding>
@property(nonatomic,strong) NSString *identifier;
@property(nonatomic,strong) NSData *data;
@property(nonatomic) NSInteger version;
@end
@implementation PeerRequest
+ (BOOL)supportsSecureCoding {return YES;}
- (void)encodeWithCoder:(NSCoder*)coder {}
- (instancetype)initWithCoder:(NSCoder*)coder {
    self=[super init];
    if(self){
        _version=[coder decodeIntegerForKey:@"version"];
        _identifier=[coder decodeObjectOfClass:NSString.class forKey:@"id"];
        _data=[coder decodeObjectOfClass:NSData.class forKey:@"imageData"];
    }
    return self;
}
@end
@interface PeerResponse : NSObject <NSCoding>
@property(nonatomic,copy) NSString *identifier;
@property(nonatomic,copy) NSString *url;
@end
@implementation PeerResponse
- (instancetype)initWithCoder:(NSCoder*)coder{return nil;}
- (void)encodeWithCoder:(NSCoder*)coder {
    [coder encodeObject:self.identifier forKey:@"id"];
    [coder encodeObject:self.url forKey:@"imageLink"];
    [coder encodeInteger:1 forKey:@"version"];
}
@end

static void step(void){
    [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.22]];
}
static PeerRequest *readRequest(NSPasteboard *board){
    NSData *raw=[board dataForType:@"net.toolinbox.ipic.pasteboard.iPicImage"];
    NSKeyedUnarchiver *decoder=[[NSKeyedUnarchiver alloc]initForReadingFromData:raw error:nil];
    [decoder setClass:PeerRequest.class forClassName:@"net.toolinbox.iPic.iPicImage"];
    PeerRequest *item=[decoder decodeObjectOfClass:PeerRequest.class forKey:NSKeyedArchiveRootObjectKey];
    [decoder finishDecoding];
    return item;
}
static void deliver(NSPasteboard *board,NSString *identifier,NSString *url){
    PeerResponse *peer=[PeerResponse new];
    peer.identifier=identifier;
    peer.url=url;
    NSKeyedArchiver *archive=[[NSKeyedArchiver alloc]initRequiringSecureCoding:NO];
    [archive setClassName:@"net.toolinbox.iPic.iPicUploadResult" forClass:PeerResponse.class];
    [archive encodeObject:peer forKey:NSKeyedArchiveRootObjectKey];
    [archive finishEncoding];
    [board clearContents];
    [board setData:archive.encodedData forType:@"net.toolinbox.ipic.pasteboard.iPicUploadResult"];
    step();
}
static MTIPicSession *begin(NSPasteboard *pb,NSArray *paths){
    response=nil;
    MTIPicSession *agent=[MTIPicSession new];
    agent.key=ipicBusy=@42;
    agent.paths=paths;
    agent.board=pb;
    [agent begin];
    return agent;
}
static void version(NSPasteboard *board,NSString *value){
    [board clearContents];
    [board setString:value forType:@"net.toolinbox.ipic.pasteboard.iPicUploaderVersionResult"];
    step();
}
int main(int argc,char **argv) {
    @autoreleasepool{
        assert(argc==2);
        NSPasteboard *pb=[NSPasteboard pasteboardWithUniqueName];
        NSString *directory=[NSString stringWithUTF8String:argv[1]];
        NSArray *files=@[[directory stringByAppendingPathComponent:@"图 一.png"],[directory stringByAppendingPathComponent:@"second.png"]];
        NSArray *values=@[@"First",@"Second"];
        for(int i=0;i<2;i++)assert([values[i] writeToFile:files[i] atomically:YES encoding:NSUTF8StringEncoding error:nil]);
        abandoned=[NSMutableSet new];
        begin(pb,files);
        assert([pb stringForType:@"net.toolinbox.ipic.pasteboard.iPicUploaderVersion"]!=nil);
        version(pb,@"1");
        PeerRequest *a=readRequest(pb);
        assert(a.version==1&&a.identifier.length&&[a.data isEqual:[values[0] dataUsingEncoding:NSUTF8StringEncoding]]);
        deliver(pb,@"ignore",@"https://example.invalid/ignore");
        assert(!response);
        deliver(pb,a.identifier,@"https://example.invalid/one");
        PeerRequest *b=readRequest(pb);
        assert(![b.identifier isEqual:a.identifier]&&[b.data isEqual:[values[1] dataUsingEncoding:NSUTF8StringEncoding]]);
        deliver(pb,b.identifier,@"https://example.invalid/two");
        NSArray *expected=@[@"https://example.invalid/one",@"https://example.invalid/two"];
        assert([response[@"urls"] isEqual:expected]&&!ipicBusy);
        begin(pb,files);
        version(pb,@"0");
        assert(response[@"error"]&&!ipicBusy);
        MTIPicSession *agent=begin(pb,files);
        agent.expires=0;
        step();
        assert(response[@"error"]&&!ipicBusy);
        begin(pb,files);
        [abandoned addObject:@42];
        step();
        assert(response[@"error"]&&!ipicBusy);
        [pb releaseGlobally];
        puts("[\"version_and_serialized_images\",\"unmatched_response_ignored\",\"unsupported_version\",\"timeout\",\"abandoned_upload\"]");
        return 0;
    }
}

