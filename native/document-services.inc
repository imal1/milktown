// Cocoa calls services synchronously. No background callback enters GPUI.
// Edits returned by another service carry the editor's selection generation.
@interface MTDocumentServices : NSResponder <NSServicesMenuRequestor,NSTouchBarDelegate>
@property(nonatomic,copy)NSString *selected;
@property(nonatomic,copy)NSDictionary *pending;
@property(nonatomic,copy)NSArray *lookupPoint;
@property(nonatomic,copy)NSArray<NSDictionary *> *availableServices;
@property(nonatomic,copy)NSArray<NSDictionary *> *deviceActions;
@property(nonatomic)BOOL editable;
@property(nonatomic)uint64_t generation;
@property(nonatomic)uint64_t sentGeneration;
@property(nonatomic)uint64_t cameraGeneration;
@property(nonatomic,copy)NSData *capture;
@property(nonatomic,strong)NSSharingServicePicker *sharing;
@property(nonatomic,copy)NSDictionary *controls;
@property(nonatomic,weak)NSTouchBar *presentedBar;
@property(nonatomic,strong)NSMutableArray<NSDictionary *> *touchEvents;
@end
static NSMutableArray<NSString *> *incomingSelections;
static MTDocumentServices *provider;
static NSMapTable<NSWindow *,MTDocumentServices *> *windows;
@implementation MTDocumentServices
#include "touch-bar.inc"
- (void)quickLookWithEvent:(NSEvent *)event {
    NSView *view=event.window.contentView;
    if(!view){[super quickLookWithEvent:event];return;}
    NSPoint point=[view convertPoint:event.locationInWindow fromView:nil];
    self.lookupPoint=@[@(point.x),@(view.isFlipped?point.y:NSHeight(view.bounds)-point.y)];
}
- (void)newMarkdownDocument:(NSPasteboard *)board userData:(NSString *)userData error:(NSString **)error {
    NSString *source=[board stringForType:NSPasteboardTypeString];
    if(!source.length){
        if(error)*error=@"No text selected";
        return;
    }
    [incomingSelections addObject:source];
}
- (id)validRequestorForSendType:(NSPasteboardType)send returnType:(NSPasteboardType)receive {
    if(!send&&self.editable&&receive&&([NSImage.imageTypes containsObject:receive]||[receive isEqual:NSPasteboardTypePDF])){
        self.cameraGeneration=self.generation;
        return self;
    }
    if([send isEqual:NSPasteboardTypeString]&&self.selected.length&&
       (!receive||(self.editable&&[receive isEqual:NSPasteboardTypeString])))return self;
    return [super validRequestorForSendType:send returnType:receive];
}
- (BOOL)writeSelectionToPasteboard:(NSPasteboard *)board types:(NSArray<NSPasteboardType> *)types {
    if(![types containsObject:NSPasteboardTypeString]||!self.selected.length)return NO;
    self.sentGeneration=self.generation;
    [board clearContents];
    return [board setString:self.selected forType:NSPasteboardTypeString];
}
- (BOOL)readSelectionFromPasteboard:(NSPasteboard *)board {
    if(!self.editable)return NO;
    NSString *output=[board stringForType:NSPasteboardTypeString];
    if(self.cameraGeneration&&(!output||!self.sentGeneration)&&
        ([board availableTypeFromArray:@[NSPasteboardTypePDF]]||[board canReadItemWithDataConformingToTypes:NSImage.imageTypes])){
        // A scan is a multipage PDF. Keep that original, and the original
        // JPEG/HEIC camera data when supplied, instead of saving a thumbnail.
        NSString *type=[board availableTypeFromArray:@[NSPasteboardTypePDF,@"public.heic",@"public.jpeg",NSPasteboardTypePNG]];
        NSDictionary *extensions=@{NSPasteboardTypePDF:@"pdf",@"public.heic":@"heic",@"public.jpeg":@"jpg",NSPasteboardTypePNG:@"png"};
        NSData *data=type?[board dataForType:type]:nil;
        if(!data.length){
            NSImage *image=[[NSImage alloc]initWithPasteboard:board];
            NSData *tiff=image.TIFFRepresentation;
            NSBitmapImageRep *rep=tiff?[NSBitmapImageRep imageRepWithData:tiff]:nil;
            data=[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
            type=NSPasteboardTypePNG;
        }
        if(!data.length||self.capture)return NO;
        self.capture=data;
        self.pending=@{@"attachment":extensions[type],@"generation":@(self.cameraGeneration)};
        self.cameraGeneration=0;
        return YES;
    }
    if(!output||!self.sentGeneration)return NO;
    self.pending=@{@"text":output,@"generation":@(self.sentGeneration)};
    self.sentGeneration=0;
    return YES;
}
@end
#import <objc/runtime.h>

// GPUI handles the applicationWillTerminate notification. Add the optional
// veto callback on our application delegate only when it has no such method.
// Defer the GPUI save sheet to a regular event-loop turn, outside Cocoa's
// synchronous terminate: callback. A second quit after closing all documents
// falls through to the framework's normal shutdown path.
static BOOL requestQuit=NO;
static BOOL approvedQuit=NO;
static NSApplicationTerminateReply shouldTerminate(id sender,SEL selector,NSApplication *app){
    if(approvedQuit){approvedQuit=NO;return NSTerminateNow;}
    for(NSWindow *window in app.windows){
        if([windows objectForKey:window]){
            requestQuit=YES;
            return NSTerminateCancel;
        }
    }
    return NSTerminateNow;
}
#include "menu.inc"
// AppKit owns the service objects and validates their availability. GPUI
// only receives display labels. Never dispatch an item that moved to another
// menu, changed identity, or belongs to a stale selection.
static void collectServices(NSMenu *menu, NSString *prefix, NSMutableArray *items, NSMutableArray *labels){
    [menu update];
    for(NSMenuItem *item in menu.itemArray){
        if(!item.isEnabled||item.isHidden||item.isSeparatorItem||!item.title.length)continue;
        NSString *label=[prefix stringByAppendingString:item.title];
        if(item.submenu){
            collectServices(item.submenu,[label stringByAppendingString:@" › "],items,labels);
        }else if(item.action){
            [items addObject:@{@"item":item,@"name":item.title,@"action":NSStringFromSelector(item.action),
                               @"menu":menu,@"target":[NSValue valueWithNonretainedObject:item.target]}];
            [labels addObject:label];
        }
    }
}
static BOOL validService(NSDictionary *saved,NSMenu *root){
    NSMenuItem *item=saved[@"item"];
    if(!item.action||item.menu!=saved[@"menu"]||
       item.target!=[saved[@"target"] nonretainedObjectValue]||![item.title isEqual:saved[@"name"]]||
       ![NSStringFromSelector(item.action) isEqual:saved[@"action"]])return NO;
    while(item&&item.isEnabled&&!item.isHidden){
        NSMenu *menu=item.menu;
        if(menu&&menu==root)return YES;
        NSMenu *parent=menu.supermenu;
        if(!parent)return NO;
        NSInteger index=[parent indexOfItemWithSubmenu:menu];
        item=index>=0?[parent itemAtIndex:index]:nil;
    }
    return NO;
}

// Use only the device actions AppKit actually supplied in the File menu.
static NSMenu *deviceMenu(void){
    NSMenu *bar=NSApp.mainMenu;
    if(bar!=registeredBar||bar.numberOfItems<2)return nil;
    NSMenu *files=[bar itemAtIndex:1].submenu;
    for(NSMenuItem *item in files.itemArray){
        if([item.identifier isEqual:NSMenuItemImportFromDeviceIdentifier]&&item.enabled&&!item.hidden)
            return item.submenu;
    }
    return nil;
}
static id serviceAction(NSString *op,NSDictionary *args,NSWindow *w){
    if([op isEqual:@"services-approved"]){approvedQuit=YES;return nil;}
    if([op isEqual:@"services-quit"]){
        BOOL pending=requestQuit;requestQuit=NO;return @(pending);
    }
    if([op isEqual:@"services-install"]){
        if(!provider){
            provider=[MTDocumentServices new];
            incomingSelections=[NSMutableArray array];
            windows=[NSMapTable weakToStrongObjectsMapTable];
            NSApp.servicesProvider=provider;
            [NSApp registerServicesMenuSendTypes:@[NSPasteboardTypeString]
                returnTypes:@[NSPasteboardTypeString,NSPasteboardTypePNG,NSPasteboardTypeTIFF,NSPasteboardTypePDF]];
            NSTouchBar.automaticCustomizeTouchBarMenuItemEnabled=YES;
            Class delegate=object_getClass(NSApp.delegate);
            SEL check=@selector(applicationShouldTerminate:);
            if(delegate&&!class_getInstanceMethod(delegate,check)){
                class_addMethod(delegate,check,(IMP)shouldTerminate,"Q@:@");
            }
        }
        return NSApp.servicesProvider==provider?@YES:@NO;
    }
    if([op isEqual:@"services-menu"])return registerMenu(args);
    if([op isEqual:@"services-shortcuts"]){
        NSMutableDictionary *keys=[NSMutableDictionary dictionary];
        for(NSString *command in menuEntries){
            NSMenuItem *item=menuEntries[command];
            if(!item.submenu&&item.userKeyEquivalent.length)
                keys[command]=@[item.keyEquivalent,@(item.keyEquivalentModifierMask)];
        }
        return keys;
    }
    if([op isEqual:@"services-menu-update"])return applyMenu(args);
    if([op isEqual:@"services-recent"]){
        NSInteger i=[args[@"index"] integerValue];
        if(i<0||i>=recentMenu.numberOfItems-2||NSApp.mainMenu!=registeredBar)return nil;
        return [recentMenu itemAtIndex:i].representedObject;
    }
    if([op isEqual:@"services-take"]){
        if(!incomingSelections.count)return nil;
        NSArray *requests=[incomingSelections copy];[incomingSelections removeAllObjects];
        return requests;
    }
    if([op isEqual:@"services-context-test"]&&getenv("MILKTOWN_TEST_CLIPBOARD")){
        NSMenu *root=[NSMenu new],*search=[NSMenu new];
        root.autoenablesItems=NO;search.autoenablesItems=NO;
        [root addItemWithTitle:@"Search" action:NULL keyEquivalent:@""].submenu=search;
        NSMenuItem *chosen=[search addItemWithTitle:@"查词" action:@selector(copy:) keyEquivalent:@""];
        [search addItemWithTitle:@"hidden" action:@selector(copy:) keyEquivalent:@""].hidden=YES;
        [search addItemWithTitle:@"disabled" action:@selector(copy:) keyEquivalent:@""].enabled=NO;
        NSMutableArray *items=[NSMutableArray array],*labels=[NSMutableArray array];
        collectServices(root,@"",items,labels);
        if(items.count!=1||!validService(items.firstObject,root))return nil;
        chosen.title=@"changed";
        if(validService(items.firstObject,root))return nil;
        chosen.title=@"查词";
        chosen.target=root;
        if(validService(items.firstObject,root))return nil;
        chosen.target=nil;
        [search removeItem:chosen];
        if(validService(items.firstObject,root))return nil;
        [root addItem:chosen];
        if(validService(items.firstObject,root))return nil;
        return labels;
    }
    if([op isEqual:@"services-registered"]&&getenv("MILKTOWN_TEST_CLIPBOARD")){
        NSMenu *menu=NSApp.servicesMenu;
        if(![menu isKindOfClass:NSMenu.class])return menu?NSStringFromClass(menu.class):@"missing";
        NSMenu *appMenu=[NSApp.mainMenu itemAtIndex:0].submenu;
        NSMenu *sub=([appMenu itemWithTitle:@"服务"]?:[appMenu itemWithTitle:@"Services"]).submenu;
        return sub&&menu==sub&&menu.supermenu==appMenu?@YES:@NO;
    }
    if([op isEqual:@"services-test"]&&getenv("MILKTOWN_TEST_CLIPBOARD")){
        NSPasteboard *board=activePasteboard();
        [provider newMarkdownDocument:board userData:nil error:NULL];
        MTDocumentServices *responder=[MTDocumentServices new];
        responder.selected=[board stringForType:NSPasteboardTypeString];
        responder.editable=YES;responder.generation=12;
        if([responder validRequestorForSendType:NSPasteboardTypeString returnType:NSPasteboardTypeString]!=responder)return nil;
        if(![responder writeSelectionToPasteboard:board types:@[NSPasteboardTypeString]])return nil;
        // A service can spin a nested run loop while a different range is selected.
        responder.generation=13;
        if(![responder readSelectionFromPasteboard:board])return nil;
        return responder.pending;
    }
    if(!w||!windows)return nil;
    MTDocumentServices *bridge=[windows objectForKey:w];
    if([op isEqual:@"services-selection-test"]&&getenv("MILKTOWN_TEST_CLIPBOARD")){
        return bridge.selected.length?@(bridge.generation):nil;
    }
    BOOL device=[args[@"device"]boolValue];
    if([op isEqual:@"services-options"]){
        if(!bridge||[args[@"generation"] unsignedLongLongValue]!=bridge.generation)return nil;
        if(getenv("MILKTOWN_TEST_CLIPBOARD")||!w.isKeyWindow||(!bridge.selected.length&&!bridge.editable))return @[];
        NSMutableArray *items=[NSMutableArray array],*labels=[NSMutableArray array];
        if(device){
            if(!bridge.editable)return @[];
            collectServices(deviceMenu(),@"",items,labels);
            bridge.deviceActions=items;
        }else{
            collectServices(NSApp.servicesMenu,@"",items,labels);
            bridge.availableServices=items;
        }
        return labels;
    }
    if([op isEqual:@"services-run"]){
        if(getenv("MILKTOWN_TEST_CLIPBOARD")||!w.isKeyWindow||(!bridge.selected.length&&!bridge.editable))return @NO;
        NSUInteger slot=[args[@"slot"] unsignedIntegerValue];
        uint64_t generation=[args[@"generation"] unsignedLongLongValue];
        NSArray *actions=device?bridge.deviceActions:bridge.availableServices;
        if(generation!=bridge.generation||slot>=actions.count||(device&&!bridge.editable))return @NO;
        NSDictionary *saved=actions[slot];
        bridge.availableServices=nil;bridge.deviceActions=nil;
        if(!validService(saved,device?deviceMenu():NSApp.servicesMenu))return @NO;
        dispatch_async(dispatch_get_main_queue(),^{
            if(!w.isKeyWindow||generation!=bridge.generation||!validService(saved,device?deviceMenu():NSApp.servicesMenu))return;
            NSMenuItem *item=saved[@"item"];
            NSInteger index=[item.menu indexOfItem:item];
            if(index>=0)[item.menu performActionForItemAtIndex:index];
        });
        return @YES;
    }
    if([op isEqual:@"services-select"]){
        if(!bridge&&w.contentView){
            bridge=[MTDocumentServices new];
            bridge.nextResponder=w.contentView.nextResponder;
            [windows setObject:bridge forKey:w];w.contentView.nextResponder=bridge;
        }
        bridge.availableServices=nil;bridge.deviceActions=nil;
        bridge.selected=text(args[@"text"]);
        bridge.editable=[args[@"editable"]boolValue];bridge.generation=[args[@"generation"]unsignedLongLongValue];
        return nil;
    }
    if([op isEqual:@"services-touch"]){
        if(![bridge.controls isEqual:args]){
            bridge.controls=args;bridge.touchBar=nil;
        }
        return nil;
    }
    if([op isEqual:@"services-touch-test"]&&getenv("MILKTOWN_TEST_CLIPBOARD")){
        NSTouchBar *bar=bridge.touchBar;
        for(NSString *name in bridge.controls[@"buttons"]){
            if(![name isEqual:@"space"]&&![bar itemForIdentifier:name])return nil;
        }
        NSString *action=text(args[@"action"]);
        if(action.length){
            NSTouchBarItem *item=[bridge touchBar:bar makeItemForIdentifier:action];
            if(![item isKindOfClass:NSButtonTouchBarItem.class])return nil;
            [bridge touchAction:(NSButtonTouchBarItem *)item];
        }
        return bridge.controls[@"layout"];
    }
    if([op isEqual:@"services-asset"]){
        NSData *capture=bridge.capture;
        bridge.capture=nil;
        if(!capture.length||!bridge.editable||!text(args[@"path"]).length||
           bridge.generation!=[args[@"generation"]unsignedLongLongValue])return @NO;
        return @([capture writeToURL:file(args[@"path"]) options:NSDataWritingWithoutOverwriting error:nil]);
    }
    if([op isEqual:@"services-share"]){
        if(!bridge)return @NO;
        uint64_t generation=[args[@"generation"] unsignedLongLongValue];
        id item;
        if(args[@"generation"]){
            if(!generation||generation!=bridge.generation||!bridge.selected.length)return @NO;
            item=bridge.selected;
        }else{
            if(!text(args[@"path"]).length)return @NO;
            NSURL *url=file(args[@"path"]);
            if(![url checkResourceIsReachableAndReturnError:nil])return @NO;
            item=url;
        }
        NSSharingServicePicker *picker=[[NSSharingServicePicker alloc]initWithItems:@[item]];
        if(!picker)return @NO;
        if(getenv("MILKTOWN_TEST_CLIPBOARD"))return @YES;
        bridge.sharing=picker;
        // Present AppKit's picker outside the GPUI menu callback.
        dispatch_async(dispatch_get_main_queue(),^{
            NSView *view=w.contentView;
            if(!view||bridge.sharing!=picker||!w.visible||(generation&&generation!=bridge.generation))return;
            CGFloat x=generation?[args[@"x"] doubleValue]:NSMidX(view.bounds);
            CGFloat y=generation?[args[@"y"] doubleValue]:30;
            NSRect anchor=NSMakeRect(x,view.isFlipped?y:NSHeight(view.bounds)-y,1,1);
            [picker showRelativeToRect:anchor ofView:view preferredEdge:NSMinYEdge];
        });
        return @YES;
    }
    if([op isEqual:@"services-camera-test"]&&getenv("MILKTOWN_TEST_CLIPBOARD")){
        NSResponder *responder=w.firstResponder;
        NSString *type=args[@"type"];
        id target=[responder validRequestorForSendType:nil returnType:type];
        if(!target||target!=bridge)return @NO;
        if([args[@"validate"]boolValue])return @YES;
        NSPasteboard *board=[NSPasteboard pasteboardWithUniqueName];
        NSData *content=nil;
        if([type isEqual:NSPasteboardTypePDF]){
            NSView *sample=[[NSView alloc]initWithFrame:NSMakeRect(0,0,42,42)];
            content=[sample dataWithPDFInsideRect:sample.bounds];
        }else content=[NSData dataWithContentsOfFile:args[@"path"]];
        BOOL accepted=content&&[board setData:content forType:type]&&[target readSelectionFromPasteboard:board];
        [board releaseGlobally];
        return @(accepted);
    }
    if([op isEqual:@"services-reply"]){
        if(bridge.lookupPoint){
            NSDictionary *hit=@{@"point":bridge.lookupPoint};bridge.lookupPoint=nil;return hit;
        }
        NSDictionary *result=bridge.pending;bridge.pending=nil;
        if(result)return result;
        if(bridge.touchEvents.count){
            result=bridge.touchEvents.firstObject;[bridge.touchEvents removeObjectAtIndex:0];
            return result;
        }
        return bridge.presentedBar.visible?@{@"interactive":@YES}:nil;
    }
    return nil;
}

