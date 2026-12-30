// Only loaded by the dedicated sandbox child in tools/lifecycle.py.
// No picker UI, contact store, external applications or user files.
#import <AppKit/AppKit.h>
#import <Contacts/Contacts.h>
#import <ContactsUI/ContactsUI.h>
#import <objc/runtime.h>

@interface FixtureProperty : NSObject
@property(nonatomic,copy) NSString *key;
@property(nonatomic,strong) id value;
@end
@implementation FixtureProperty
@end

@protocol MarkdownSource
- (void)newMarkdownDocument:(NSPasteboard *)board userData:(NSString *)data error:(NSString **)error;
@end

@interface AppKitFixture : NSObject <NSSecureCoding>
@property(nonatomic,copy) NSString *requestID;
@property(nonatomic,copy) NSData *image;

@end

// Each method has the real selector and ABI. The entire child is disposable.
// Fail closed before exercising a command if a selector ever changes.
static BOOL substitute(Class target, SEL action) {
    Method real = class_getInstanceMethod(target, action);
    Class fixture = class_isMetaClass(target) ? object_getClass(AppKitFixture.class) : AppKitFixture.class;
    Method stub = class_getInstanceMethod(fixture, action);
    if (!real || !stub || strcmp(method_getTypeEncoding(real),method_getTypeEncoding(stub))) {
        NSLog(@"Cannot substitute %@ on %@", NSStringFromSelector(action), target);
        return NO;
    }
    method_setImplementation(real, method_getImplementation(stub));
    return YES;
}

static NSString *learned, *utterance, *definition;
static NSPasteboard *peer;
static BOOL launchDenied;
static BOOL paused;

@implementation AppKitFixture
// A separate, private board talks to the real iPic adapter. Never even
// look up the registered uploader or request the shared iPic pasteboard.
+ (BOOL)prepareUpload {
    peer = [NSPasteboard pasteboardWithUniqueName];
    Class ws = NSWorkspace.sharedWorkspace.class;
    return peer && substitute(ws, @selector(openApplicationAtURL:configuration:completionHandler:))
        && substitute(ws, @selector(URLForApplicationWithBundleIdentifier:))
        && substitute(object_getClass(NSPasteboard.class), @selector(pasteboardWithName:));
}
- (NSURL *)URLForApplicationWithBundleIdentifier:(NSString *)identifier {
    return [identifier isEqual:@"net.toolinbox.ipic"] ? [NSURL fileURLWithPath:@"Fixture.app"] : nil;
}
- (void)openApplicationAtURL:(NSURL *)url configuration:(NSWorkspaceOpenConfiguration *)config
           completionHandler:(void (^)(NSRunningApplication *,NSError *))done {
    assert(!config.activates && [url.lastPathComponent isEqual:@"Fixture.app"]);
    if (launchDenied) done(nil, [NSError errorWithDomain:@"fixture" code:1
        userInfo:@{NSLocalizedDescriptionKey:@"Uploader refused"}]);
    else done(NSRunningApplication.currentApplication, nil);
}
+ (NSPasteboard *)pasteboardWithName:(NSString *)name {
    return [name isEqual:@"net.toolinbox.ipic.pasteboard"] ? peer : nil;
}
+ (BOOL)acceptUpload {
    if (![peer stringForType:@"net.toolinbox.ipic.pasteboard.iPicUploaderVersion"]) return NO;
    [peer clearContents];
    return [peer setString:@"1" forType:@"net.toolinbox.ipic.pasteboard.iPicUploaderVersionResult"];
}
+ (BOOL)supportsSecureCoding { return YES; }
- (instancetype)initWithCoder:(NSCoder *)coder {
    if ((self = [super init])) {
        if ([coder decodeIntegerForKey:@"version"] != 1) return nil;
        _requestID = [coder decodeObjectOfClass:NSString.class forKey:@"id"];
        _image = [coder decodeObjectOfClass:NSData.class forKey:@"imageData"];
    }
    return self;
}
- (void)encodeWithCoder:(NSCoder *)coder {
    [coder encodeObject:self.requestID forKey:@"id"];
    [coder encodeInteger:1 forKey:@"version"];
    [coder encodeObject:@"https://example.invalid/picture.png" forKey:@"imageLink"];
}
+ (BOOL)finishUpload {
    NSData *raw = [peer dataForType:@"net.toolinbox.ipic.pasteboard.iPicImage"];
    if (!raw.length) return NO;
    NSKeyedUnarchiver *decoder = [[NSKeyedUnarchiver alloc] initForReadingFromData:raw error:nil];
    [decoder setClass:self forClassName:@"net.toolinbox.iPic.iPicImage"];
    AppKitFixture *image = [decoder decodeObjectOfClass:self forKey:NSKeyedArchiveRootObjectKey];
    [decoder finishDecoding];
    if (!image.requestID.length || ![image.image isEqual:[NSData dataWithContentsOfFile:@"services/sample.png"]]) return NO;
    NSKeyedArchiver *reply = [[NSKeyedArchiver alloc] initRequiringSecureCoding:YES];
    [reply setClassName:@"net.toolinbox.iPic.iPicUploadResult" forClass:self];
    [reply encodeObject:image forKey:NSKeyedArchiveRootObjectKey];
    [reply finishEncoding];
    [peer clearContents];
    launchDenied = YES;
    return [peer setData:reply.encodedData forType:@"net.toolinbox.ipic.pasteboard.iPicUploadResult"];
}
+ (void)releasePeer { [peer releaseGlobally]; peer = nil; }

- (instancetype)initWithVoice:(NSString *)voice { return [AppKitFixture new]; }
- (BOOL)startSpeakingString:(NSString *)text { utterance = text; paused = NO; return YES; }
- (void)pauseSpeakingAtBoundary:(NSSpeechBoundary)boundary { paused = YES; }
- (void)continueSpeaking { paused = NO; }
- (void)stopSpeaking { utterance = nil; }
+ (NSString *)audibleText { return paused ? @"" : (utterance ?: @""); }

- (void)showDefinitionForAttributedString:(NSAttributedString *)term atPoint:(NSPoint)origin {
    assert(NSPointInRect(origin, [(NSView *)(id)self bounds]));
    definition = term.string;
}
+ (NSString *)dictionaryText { return definition ?: @""; }
+ (BOOL)lookupSelection:(NSWindow *)window {
    NSResponder<NSTextInputClient> *input = (id)window.firstResponder;
    NSResponder *service = [window.firstResponder validRequestorForSendType:NSPasteboardTypeString returnType:nil];
    if (!service || ![input respondsToSelector:@selector(firstRectForCharacterRange:actualRange:)]) return NO;
    NSRange actual = input.selectedRange;
    NSRect screen = [input firstRectForCharacterRange:actual actualRange:&actual];
    NSRect local = [window convertRectFromScreen:screen];
    NSEvent *event = [NSEvent mouseEventWithType:NSEventTypeLeftMouseDown
        location:NSMakePoint(NSMidX(local),NSMidY(local)) modifierFlags:0 timestamp:0
        windowNumber:window.windowNumber context:nil eventNumber:0 clickCount:1 pressure:1.0];
    [service quickLookWithEvent:event];
    return event != nil;
}

- (void)learnWord:(NSString *)word { learned = word.copy; }
- (void)unlearnWord:(NSString *)word { if ([word isEqual:learned]) learned = nil; }
- (NSInteger)requestCheckingOfString:(NSString *)text range:(NSRange)range types:(NSTextCheckingTypes)types
                             options:(NSDictionary *)options inSpellDocumentWithTag:(NSInteger)tag
                   completionHandler:(void (^)(NSInteger,NSArray *,NSOrthography *,NSInteger))completion {
    NSMutableArray *problems = [NSMutableArray array];
    NSRange typo = [text rangeOfString:@"wrod"];
    if (typo.location != NSNotFound && ![learned isEqual:@"wrod"])
        [problems addObject:[NSTextCheckingResult spellCheckingResultWithRange:typo]];
    NSRange sentence = [text rangeOfString:@"They goes home."];
    if ((types & NSTextCheckingTypeGrammar) && sentence.location != NSNotFound) {
        NSDictionary *details = @{ NSGrammarRange: [NSValue valueWithRange:NSMakeRange(5, 4)] };
        [problems addObject:[NSTextCheckingResult grammarCheckingResultWithRange:sentence details:@[details]]];
    }
    static NSInteger token;
    NSInteger sequence = ++token;
    dispatch_async(dispatch_get_main_queue(), ^{ completion(sequence, problems, nil, 0); });
    return sequence;
}

+ (instancetype)sharedSpellChecker { return [AppKitFixture new]; }
- (void)closeSpellDocumentWithTag:(NSInteger)tag {}
- (NSString *)language { return @"en"; }
- (NSDictionary *)userReplacementsDictionary { return @{@"omw":@"On my way"}; }
- (NSString *)correctionForWordRange:(NSRange)range inString:(NSString *)word
                          language:(NSString *)language inSpellDocumentWithTag:(NSInteger)tag {
    return [[word substringWithRange:range] isEqual:@"teh"] ? @"the" : nil;
}
+ (BOOL)rejectEmptyDocument {
    NSPasteboard *board = [NSPasteboard pasteboardWithUniqueName];
    NSString *error = nil;
    id<MarkdownSource> provider = NSApp.servicesProvider;
    [provider newMarkdownDocument:board userData:nil error:&error];
    [board releaseGlobally];
    return error.length > 0;
}

+ (BOOL)importTIFF:(NSWindow *)window {
    id<NSServicesMenuRequestor> target = [window.firstResponder
        validRequestorForSendType:nil returnType:NSPasteboardTypeTIFF];
    NSImage *image = [[NSImage alloc] initWithContentsOfFile:@"services/sample.png"];
    NSPasteboard *board = [NSPasteboard pasteboardWithUniqueName];
    BOOL accepted = target && image && [board setData:image.TIFFRepresentation forType:NSPasteboardTypeTIFF]
        && [target readSelectionFromPasteboard:board];
    [board releaseGlobally];
    return accepted;
}

+ (BOOL)replaceSelection:(NSWindow *)window {
    id<NSServicesMenuRequestor> target = [window.firstResponder
        validRequestorForSendType:NSPasteboardTypeString returnType:NSPasteboardTypeString];
    NSPasteboard *board = [NSPasteboard pasteboardWithUniqueName];
    BOOL wrote = [target writeSelectionToPasteboard:board types:@[NSPasteboardTypeString]];
    NSString *selection = [board stringForType:NSPasteboardTypeString];
    [board clearContents];
    BOOL accepted = wrote && selection.length
        && [board setString:[@"review " stringByAppendingString:selection] forType:NSPasteboardTypeString]
        && [target readSelectionFromPasteboard:board];
    [board releaseGlobally];
    return accepted;
}

+ (BOOL)install {
    if (!NSThread.isMainThread || !getenv("MILKTOWN_TEST_CLIPBOARD")) return NO;
    return substitute(CNContactPicker.class, @selector(showRelativeToRect:ofView:preferredEdge:))
        && substitute(NSSpeechSynthesizer.class, @selector(initWithVoice:))
        && substitute(NSView.class, @selector(showDefinitionForAttributedString:atPoint:))
        && substitute(object_getClass(NSSpellChecker.class), @selector(sharedSpellChecker));
}

- (void)showRelativeToRect:(NSRect)rect ofView:(NSView *)view preferredEdge:(NSRectEdge)edge {
    CNContactPicker *picker = (id)self;
    assert(view.window && NSHeight(rect) > 0 && NSIntersectsRect(view.bounds, rect));
    id<CNContactPickerDelegate> destination = picker.delegate;
    [destination contactPickerDidClose:picker];
    if ([picker.displayedKeys isEqual:@[CNContactEmailAddressesKey]]) {
        FixtureProperty *property = [FixtureProperty new];
        property.key = CNContactEmailAddressesKey;
        property.value = @"writer@example.invalid";
        [destination contactPicker:picker didSelectContactProperty:(id)property];
    }
}
@end
