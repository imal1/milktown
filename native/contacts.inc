// CNContactPicker returns just the user's choice. Do not open a store or
// query the address book. An outstanding request owns its weak delegate.
#import <Contacts/Contacts.h>
#import <ContactsUI/ContactsUI.h>

@interface MTContactSelection : NSObject <CNContactPickerDelegate>
@property(nonatomic,strong) CNContactPicker *picker;
@property(nonatomic,strong) NSNumber *ticket;
@property(nonatomic,copy) NSString *key;
- (void)finish:(NSString *)field;
@end
static NSMutableDictionary<NSNumber *,MTContactSelection *> *contactSelections;
static NSString *contactText(id value){
    if([value isKindOfClass:NSString.class])return value;
    if([value isKindOfClass:CNPhoneNumber.class])return [(CNPhoneNumber*)value stringValue];
    if([value isKindOfClass:CNPostalAddress.class])return [CNPostalAddressFormatter stringFromPostalAddress:value style:CNPostalAddressFormatterStyleMailingAddress];
    if([value isKindOfClass:NSDateComponents.class]){
        NSDateComponents *day=value;
        if(day.month<1||day.month>12||day.day<1||day.day>31)return nil;
        return day.year==NSDateComponentUndefined?[NSString stringWithFormat:@"%02ld-%02ld",day.month,day.day]:
            [NSString stringWithFormat:@"%04ld-%02ld-%02ld",day.year,day.month,day.day];
    }
    return nil;
}
static NSArray<NSString*> *contactFields(void){
    return @[CNContactPhoneNumbersKey,CNContactEmailAddressesKey,CNContactPostalAddressesKey,
        CNContactUrlAddressesKey,CNContactBirthdayKey,CNContactOrganizationNameKey];
}
@implementation MTContactSelection
- (void)finish:(NSString *)field{
    NSNumber *ticket=self.ticket;
    if(!ticket)return;
    self.ticket=nil;
    self.picker.delegate=nil;
    [self.picker close];
    [contactSelections removeObjectForKey:ticket];
    reply(ticket,field.length?@{@"text":field}:nil);
}
- (void)contactPicker:(CNContactPicker*)picker didSelectContact:(CNContact*)contact{
    NSString *name=nil;
    @try{
        if([self.key isEqual:@"name"])name=[CNContactFormatter stringFromContact:contact style:CNContactFormatterStyleFullName];
    }@catch(NSException *exception){}
    [self finish:name];
}
- (void)contactPicker:(CNContactPicker*)picker didSelectContactProperty:(CNContactProperty *)property{
    BOOL allowed=[contactFields() containsObject:property.key]&&
        ([self.key isEqual:@"any"]||[property.key isEqual:self.key]);
    [self finish:allowed?contactText(property.value):nil];
}
- (void)contactPickerDidClose:(CNContactPicker*)picker{
    // AppKit may close the popover before the selection delegate runs.
    dispatch_async(dispatch_get_main_queue(),^{[self finish:nil];});
}
@end
static void pickContact(NSNumber *ticket,NSDictionary *a,NSWindow *w){
    NSView *view=w.contentView;
    NSString *field=text(a[@"field"]);
    NSDictionary *map=@{@"phone":CNContactPhoneNumbersKey,@"address":CNContactPostalAddressesKey,
        @"email":CNContactEmailAddressesKey,@"url":CNContactUrlAddressesKey,
        @"birthday":CNContactBirthdayKey,@"organization":CNContactOrganizationNameKey,
        @"name":@"name",@"any":@"any"};
    if(!view||w.attachedSheet||!map[field]){reply(ticket,nil);return;}
    if(!contactSelections)contactSelections=[NSMutableDictionary dictionary];
    MTContactSelection *selection=[MTContactSelection new];
    selection.ticket=ticket;
    selection.key=map[field];
    selection.picker=[CNContactPicker new];
    selection.picker.delegate=selection;
    if([field isEqual:@"any"])selection.picker.displayedKeys=contactFields();
    else if(![field isEqual:@"name"])selection.picker.displayedKeys=@[selection.key];
    contactSelections[ticket]=selection;
    CGFloat h=MAX(1,[a[@"height"] doubleValue]),y=[a[@"y"] doubleValue];
    NSRect r=NSMakeRect([a[@"x"] doubleValue],view.isFlipped?y:NSHeight(view.bounds)-y-h,1,h);
    @try {
        [selection.picker showRelativeToRect:r ofView:view preferredEdge:NSRectEdgeMaxY];
    }@catch(NSException *exception){
        [selection finish:nil];
    }
}

