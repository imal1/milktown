// Only AppKit can publish a surface on the system Touch Bar. All commands,
// localized labels, state and the editing context come from the GPUI editor.
- (NSTouchBar *)makeTouchBar {
    NSString *layout=self.controls[@"layout"];
    if(!layout.length)return nil;
    NSTouchBar *bar=[NSTouchBar new];
    self.presentedBar=bar;
    bar.delegate=self;
    bar.customizationIdentifier=[@"io.milktown2.editor." stringByAppendingString:layout];
    NSMutableArray *items=[NSMutableArray array];
    for(NSString *item in self.controls[@"buttons"]){
        [items addObject:[item isEqual:@"space"]?NSTouchBarItemIdentifierFlexibleSpace:item];
    }
    bar.defaultItemIdentifiers=items;
    NSMutableOrderedSet *allowed=[NSMutableOrderedSet orderedSetWithArray:items];
    [allowed addObjectsFromArray:self.controls[@"optional"]];
    [allowed addObject:NSTouchBarItemIdentifierFlexibleSpace];
    bar.customizationAllowedItemIdentifiers=allowed.array;
    return bar;
}
- (void)touchAction:(NSButtonTouchBarItem *)sender {
    if(!sender.enabled||!self.controls[@"items"][sender.identifier])return;
    if(!self.touchEvents)self.touchEvents=[NSMutableArray array];
    [self.touchEvents addObject:@{@"touch":sender.identifier,@"generation":@(self.generation)}];
    for(NSString *key in @[@"blocks",@"lists",@"alignment"]){
        if([self.controls[@"items"][key][@"popover"] containsObject:sender.identifier]){
            NSPopoverTouchBarItem *popover=[self.presentedBar itemForIdentifier:key];
            [popover dismissPopover:sender];
        }
    }
}
- (NSTouchBarItem *)touchBar:(NSTouchBar *)bar makeItemForIdentifier:(NSTouchBarItemIdentifier)key {
    NSDictionary *spec=self.controls[@"items"][key];
    if(!spec)return nil;
    NSString *title=spec[@"title"],*label=spec[@"label"]?:title,*symbol=text(spec[@"icon"]);
    NSImage *image=symbol.length?[NSImage imageWithSystemSymbolName:symbol accessibilityDescription:label]:nil;
    if(spec[@"popover"]){
        NSPopoverTouchBarItem *item=[[NSPopoverTouchBarItem alloc]initWithIdentifier:key];
        item.showsCloseButton=YES;
        item.customizationLabel=label;
        if(image)item.collapsedRepresentationImage=image;
        else item.collapsedRepresentationLabel=title?:label;
        NSTouchBar *child=[NSTouchBar new];
        child.defaultItemIdentifiers=spec[@"popover"];
        child.delegate=self;
        item.popoverTouchBar=child;
        return item;
    }
    if(spec[@"group"]){
        NSMutableArray *members=[NSMutableArray array];
        for(NSString *identifier in spec[@"group"]){
            NSTouchBarItem *child=[self touchBar:bar makeItemForIdentifier:identifier];
            if(child)[members addObject:child];
        }
        NSGroupTouchBarItem *group=[NSGroupTouchBarItem groupItemWithIdentifier:key items:members];
        group.customizationLabel=label;
        return group;
    }
    NSButtonTouchBarItem *button=image?[NSButtonTouchBarItem buttonTouchBarItemWithIdentifier:key image:image target:self action:@selector(touchAction:)]:
                                      [NSButtonTouchBarItem buttonTouchBarItemWithIdentifier:key title:title target:self action:@selector(touchAction:)];
    button.customizationLabel=label;
    button.enabled=[spec[@"enabled"]boolValue];
    if([spec[@"checked"]boolValue])button.bezelColor=NSColor.controlAccentColor;
    return button;
}

