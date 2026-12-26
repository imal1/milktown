// AppKit runs all menu callbacks on its main thread. Preserve GPUI tags and
// targets. The OS remains responsible for the Services and device submenus.
static __weak NSMenu *registeredBar;
static NSArray *menuCatalog;
static BOOL menuChinese;
static NSMutableDictionary<NSString *, NSMenuItem *> *menuEntries;
static NSMenu *recentMenu;
static NSMenu *themesMenu;
static void bindMenu(NSMenu *menu, NSArray *items){
    // GPUI uses a single action type for all document commands. AppKit's
    // generic validator therefore cannot decide per-command availability.
    menu.autoenablesItems=NO;
    for(NSArray *entry in items){
        NSString *key=entry[0];
        NSMenuItem *item=[menu itemWithTitle:entry[1]];
        if(!item&&[key isEqual:@"preferences"])item=[menu itemWithTitle:@"Settings…"];
        if(!item)continue;
        // gpui-fast 0.1.24 otherwise gives AppKit literal "enter"/"tab".
        if([item.keyEquivalent isEqual:@"enter"])item.keyEquivalent=@"\r";
        else if([item.keyEquivalent isEqual:@"tab"])item.keyEquivalent=@"\t";
        if([key isEqual:@"services"]){
            // When the language or theme list changes GPUI replaces the
            // menu bar. AppKit can retain the first registered Services menu.
            NSMenu *services=NSApp.servicesMenu;
            if(!services)NSApp.servicesMenu=item.submenu;
            else if(services!=item.submenu){
                NSMenu *old=services.supermenu;
                NSInteger i=[old indexOfItemWithSubmenu:services];
                if(old&&i>=0)[old itemAtIndex:i].submenu=nil;
                item.submenu=services;
            }
            continue;
        }
        if([key isEqual:@"recent"]){
            recentMenu=item.submenu;
            recentMenu.autoenablesItems=NO;
        }
        menuEntries[key]=item;
        if([entry[2] count])bindMenu(item.submenu,entry[2]);
    }
}
static void updateRecent(NSArray *recent,NSString *empty){
    NSInteger count=recentMenu.numberOfItems-2; // separator and Clear Menu
    for(NSInteger i=0;i<count;i++){
        NSMenuItem *item=[recentMenu itemAtIndex:i];
        BOOL valid=(NSUInteger)i<recent.count;
        item.hidden=!valid&&i>0;
        item.enabled=valid;
        item.representedObject=valid?recent[i][1]:nil;
        NSString *name=valid?recent[i][0]:empty;
        if(![item.title isEqual:name])item.title=name;
        item.toolTip=valid?recent[i][1]:nil;
    }
    if(count>0)[recentMenu itemAtIndex:count+1].enabled=recent.count!=0;
}
static NSNumber *applyMenu(NSDictionary *args){
    if(!registeredBar||NSApp.mainMenu!=registeredBar||menuChinese!=[args[@"zh"] boolValue])return @NO;
    if(args[@"catalog"]&&![menuCatalog isEqual:args[@"catalog"]])return @NO;
    if(args[@"recent"])updateRecent(args[@"recent"],args[@"emptyTitle"]);
    NSSet *checks=[NSSet setWithArray:args[@"checked"]];
    NSSet *blocked=[NSSet setWithArray:args[@"disabled"]];
    NSDictionary *names=args[@"names"];
    for(NSString *key in menuEntries){
        NSMenuItem *item=menuEntries[key];
        BOOL enabled=![blocked containsObject:key];
        if(item.isEnabled!=enabled)item.enabled=enabled;
        if([key isEqual:@"history-delete"]&&item.isHidden==enabled)item.hidden=!enabled;
        NSInteger on=[checks containsObject:key]?NSControlStateValueOn:NSControlStateValueOff;
        if(item.state!=on)item.state=on;
        if(names[key]&&![item.title isEqual:names[key]])item.title=names[key];
    }
    NSArray *themes=menuCatalog[1];
    for(NSUInteger i=0;i<themes.count&&i<(NSUInteger)themesMenu.numberOfItems;i++){
        NSMenuItem *item=[themesMenu itemAtIndex:i];
        BOOL enabled=![blocked containsObject:@"theme-selection"];
        if(item.isEnabled!=enabled)item.enabled=enabled;
        NSInteger on=[checks containsObject:themes[i]]?NSControlStateValueOn:NSControlStateValueOff;
        if(item.state!=on)item.state=on;
    }
    return @YES;
}
static NSNumber *registerMenu(NSDictionary *args){
    NSMenu *menu=NSApp.mainMenu;
    if(menu.numberOfItems<2)return @NO;
    menuEntries=[NSMutableDictionary dictionary];
    menuCatalog=args[@"catalog"];
    menuChinese=[args[@"zh"] boolValue];
    registeredBar=menu;
    recentMenu=nil;themesMenu=nil;
    for(NSArray *group in args[@"groups"]){
        NSMenu *sub=[group[0] isEqual:@"Milktown 2"]?[menu itemAtIndex:0].submenu:[menu itemWithTitle:group[1]].submenu;
        if([group[0] isEqual:@"Window"]&&NSApp.windowsMenu!=sub)NSApp.windowsMenu=sub;
        if([group[0] isEqual:@"Themes"]){themesMenu=sub;sub.autoenablesItems=NO;}
        else bindMenu(sub,group[2]);
    }
    // AppKit recognizes the placeholder by identifier and supplies devices.
    NSMenu *files=[menu itemAtIndex:1].submenu;
    NSInteger idx=[files indexOfItemWithTitle:text(args[@"before"])];
    if(files&&idx>=0){
        NSMenuItem *device=[[NSMenuItem alloc]initWithTitle:text(args[@"title"]) action:nil keyEquivalent:@""];
        device.identifier=NSMenuItemImportFromDeviceIdentifier;
        [files insertItem:device atIndex:idx];
    }
    return applyMenu(args);
}

