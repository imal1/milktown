// Exercise the application's public NSApplicationDelegate and NSMenu entry
// points locally, without using Apple events, Accessibility or the Dock.
#import <AppKit/AppKit.h>
#define CHECK(condition) do { if (!(condition)) { \
    fprintf(stderr, "Startup fixture failed at %d: %s\n", __LINE__, #condition); exit(1); \
} } while (0)

@protocol MarkdownService
- (void)newMarkdownDocument:(NSPasteboard *)board userData:(NSString *)data error:(NSString **)error;
@end

static NSWindow *findWindow(NSString *title) {
    NSWindow *match = nil;
    for (NSWindow *window in NSApp.windows) {
        if (![window.title isEqual:title] || !window.visible) continue;
        if (match) NSLog(@"Duplicate title %@", title);
        CHECK(!match);
        match = window;
    }
    return match;
}

static BOOL containsText(NSWindow *window, NSString *expected) {
    NSResponder<NSTextInputClient> *client = (id)window.firstResponder;
    if (![client respondsToSelector:@selector(attributedSubstringForProposedRange:actualRange:)]) return NO;
    NSRange actual = NSMakeRange(0,4096);
    NSAttributedString *contents = [client attributedSubstringForProposedRange:actual actualRange:&actual];
    return [contents.string isEqual:expected];
}

static void choose(NSMenu *menu, NSString *title) {
    NSMenuItem *item = [menu itemWithTitle:title];
    CHECK(item && item.enabled && !item.hidden);
    [menu performActionForItemAtIndex:[menu indexOfItem:item]];
}

static void record(NSString *name) {
    fprintf(stderr, "test macos::%s ... ok\n", name.UTF8String);
    static NSMutableArray *checks;
    if (!checks) checks = [NSMutableArray array];
    [checks addObject:name];
    NSData *json = [NSJSONSerialization dataWithJSONObject:checks options:0 error:nil];
    CHECK([json writeToFile:@"startup/checks.json" atomically:YES]);
}

@interface StartupFixture : NSObject
@end
@implementation StartupFixture
+ (void)watchLaunch {
    __block NSInteger stage = 0;
    __block NSInteger waits = 0;
    [NSTimer scheduledTimerWithTimeInterval:0.25 repeats:YES block:^(NSTimer *timer) {
        NSMenu *files = [NSApp.mainMenu itemWithTitle:@"File"].submenu;
        NSMenu *application = [NSApp.mainMenu itemAtIndex:0].submenu;
        NSWindow *untitled = findWindow(@"Untitled");
        NSWindow *note = findWindow(@"URL.md");
        NSWindow *draft = findWindow(@"Draft.md");
        if (!files) return;
        switch (stage) {
            case 0:
                if (!draft) return;
                if ((!draft.documentEdited || !containsText(draft, @"Latest draft")) && ++waits < 20) return;
                waits = 0;
                CHECK(draft.documentEdited && containsText(draft, @"Latest draft"));
                record(@"appkit_recovered_draft_wins_over_duplicate_launch_paths");
                [draft performClose:nil];
                break;
            case 1:
                CHECK(draft && draft.documentEdited);
                record(@"appkit_native_close_is_vetoed_for_dirty_documents");
                // Tear down only this disposable draft after observing the veto.
                [draft close];
                break;
            case 2:
                if (draft) return;
                [NSApp.delegate applicationShouldHandleReopen:NSApp hasVisibleWindows:NO];
                break;
            case 3:
                if (!untitled) return;
                CHECK(!untitled.documentEdited);
                record(@"appkit_reopen_without_windows_opens_a_clean_document");
                [untitled performClose:nil];
                break;
            case 4:
                if (untitled) return;
                choose(files, @"New");
                break;
            case 5:
                if (!untitled) return;
                CHECK(!untitled.documentEdited);
                record(@"appkit_windowless_new_opens_a_clean_document");
                [untitled performClose:nil];
                break;
            case 6:
                if (untitled) return;
                choose(application, [application itemWithTitle:@"Settings…"] ? @"Settings…" : @"Preferences…");
                break;
            case 7: {
                NSWindow *prefs = findWindow(@"Preferences");
                if (!prefs) return;
                record(@"appkit_windowless_settings_opens_preferences");
                [prefs performClose:nil];
                break;
            }
            case 8: {
                if (findWindow(@"Preferences")) return;
                NSURL *file = [NSURL fileURLWithPath:@"startup/URL.md"];
                [NSApp.delegate application:NSApp openURLs:@[file, [NSURL URLWithString:@"about:blank"], file]];
                break;
            }
            case 9:
                if (!note) return;
                if (!containsText(note, @"Opened locally") && ++waits < 20) return;
                waits = 0;
                CHECK(!untitled && containsText(note, @"Opened locally"));
                record(@"appkit_late_open_urls_ignores_non_files_and_deduplicates_documents");
                [note performClose:nil];
                break;
            case 10:
                if (note) return;
                choose([files itemWithTitle:@"Open Recent"].submenu, @"URL.md");
                break;
            case 11:
                if (!note) return;
                if (!containsText(note, @"Opened locally") && ++waits < 20) return;
                waits = 0;
                CHECK(containsText(note, @"Opened locally"));
                record(@"appkit_windowless_recent_reopens_the_selected_file");
                [note performClose:nil];
                break;
            case 12:
                if (note) return;
                choose(files, @"Reopen Closed File");
                break;
            case 13:
                if (!note) return;
                if (!containsText(note, @"Opened locally") && ++waits < 20) return;
                waits = 0;
                CHECK(containsText(note, @"Opened locally"));
                record(@"appkit_windowless_reopen_restores_the_closed_file");
                // Reopen may leave the blank window that handled the command.
                // Keep this independent of the new-document service below.
                if (untitled) {
                    CHECK(!untitled.documentEdited);
                    [untitled performClose:nil];
                }
                [note performClose:nil];
                break;
            case 14: {
                if (note || untitled) return;
                NSPasteboard *board = [NSPasteboard pasteboardWithUniqueName];
                CHECK([board setString:@"From local service" forType:NSPasteboardTypeString]);
                id<MarkdownService> provider = NSApp.servicesProvider;
                NSString *error = nil;
                [provider newMarkdownDocument:board userData:nil error:&error];
                [board releaseGlobally];
                CHECK(!error);
                break;
            }
            case 15:
                if (!untitled) return;
                if ((!untitled.documentEdited || !containsText(untitled, @"From local service")) && ++waits < 20) return;
                waits = 0;
                CHECK(untitled.documentEdited && containsText(untitled, @"From local service"));
                record(@"appkit_service_creates_an_unsaved_document_with_the_original_selection");
                [untitled close];
                break;
            case 16:
                if (untitled) return;
                [timer invalidate];
                choose(application, @"Quit Milktown");
                break;
        }
        stage++;
    }];
}
@end
