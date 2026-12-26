// Delegate tests with in-memory values only. No contact store, picker UI or
// system clipboard is used.
#import <AppKit/AppKit.h>
static NSDictionary *result;
static NSUInteger calls;
static void reply(NSNumber *key, NSDictionary *payload){
    assert(key.unsignedIntegerValue==42);
    calls++;result=payload;
}
static NSString *text(id obj){return [obj isKindOfClass:NSString.class]?obj:@"";}
#include "../native/contacts.inc"
@interface PropertyEvent:NSObject
@property(nonatomic,copy) NSString *key;
@property(nonatomic,strong) id value;
@end
@implementation PropertyEvent
@end
static MTContactSelection *begin(NSString *key){
    calls=0;result=nil;
    MTContactSelection *selection=[MTContactSelection new];
    selection.ticket=@42;
    selection.key=key;
    contactSelections=[@{@42:selection} mutableCopy];
    return selection;
}
static NSString *deliver(NSString *wanted,NSString *sent,id value){
    PropertyEvent *event=[PropertyEvent new];
    event.key=sent;event.value=value;
    MTContactSelection *selection=begin(wanted);
    [selection contactPicker:[CNContactPicker new] didSelectContactProperty:(CNContactProperty*)event];
    [selection finish:@"Ignored"];
    assert(!contactSelections.count && calls==1);
    return result[@"text"];
}
int main(void){@autoreleasepool{
    CNPhoneNumber *number=[CNPhoneNumber phoneNumberWithStringValue:@"+1 415 555 0123"];
    CNMutablePostalAddress *address=[CNMutablePostalAddress new];
    address.street=@"25 Apple Rd";address.city=@"East Bay";address.ISOCountryCode=@"US";
    NSDateComponents *birthday=[NSDateComponents new];birthday.month=2;birthday.day=3;
    MTContactSelection *selection=begin(@"name");
    CNMutableContact *person=[CNMutableContact new];person.givenName=@"Robin";person.familyName=@"Lake";
    [selection contactPicker:[CNContactPicker new] didSelectContact:person];
    BOOL fullName=[result[@"text"] containsString:@"Robin"]&&[result[@"text"] containsString:@"Lake"];
    selection=begin(@"any");[selection finish:nil];[selection finish:@"late"];
    BOOL cancel=!contactSelections.count && result==nil && calls==1;
    NSDictionary *checks=@{
        @"name":@(fullName),
        @"cancel_and_late_reply":@(cancel),
        @"phone_string":@([deliver(@"any",CNContactPhoneNumbersKey,number) isEqual:number.stringValue]),
        @"email_string":@([deliver(CNContactEmailAddressesKey,CNContactEmailAddressesKey,@"writer@example.invalid") isEqual:@"writer@example.invalid"]),
        @"mailing_address":@([deliver(@"any",CNContactPostalAddressesKey,address) containsString:address.street]),
        @"birthday_without_year":@([deliver(@"any",CNContactBirthdayKey,birthday) isEqual:@"02-03"]),
        @"reject_unrequested_property":@( (BOOL)(deliver(CNContactEmailAddressesKey,CNContactPhoneNumbersKey,number)==nil) ),
        @"reject_outside_field_list":@( (BOOL)(deliver(@"any",@"unknown",@"ignored")==nil) )
    };
    NSData *data=[NSJSONSerialization dataWithJSONObject:checks options:NSJSONWritingSortedKeys error:nil];
    fwrite(data.bytes,1,data.length,stdout);
    return [checks.allValues containsObject:@NO]?1:0;
}}

