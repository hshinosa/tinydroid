// tanya <file> <seconds>: asks macOS for permission to notify, and writes down what it answers and what holds then. For tests/macnote.sh, which puts it into bundles that are signed in different ways.
#import <AppKit/AppKit.h>
#import <UserNotifications/UserNotifications.h>
int main(int n, char **a) {
    @autoreleasepool {
        if (n < 3) return 2;
        NSString *file = @(a[1]); double wait = atof(a[2]);
        __block NSString *said = @"NO ANSWER: macOS is asking its user, or nobody listens";
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        // (macOS throws something if there is no bundle)
        @try {
            UNUserNotificationCenter *c = [UNUserNotificationCenter currentNotificationCenter];
            NSDate *t = [NSDate date];
            [c requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionSound completionHandler:^(BOOL ok, NSError *e) {
                NSString *s = [NSString stringWithFormat:@"%@ after %.0f ms%@", ok ? @"ALLOWED" : @"REFUSED", -[t timeIntervalSinceNow] * 1000, e ? [NSString stringWithFormat:@": %@ %ld, %@", e.domain, (long)e.code, e.localizedDescription] : @""];
                dispatch_async(dispatch_get_main_queue(), ^{ said = s; });
            }];
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(wait * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
                [c getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *s) {
                    dispatch_async(dispatch_get_main_queue(), ^{
                        [[NSString stringWithFormat:@"%@; permission %ld%@\n", said, (long)s.authorizationStatus, s ? @"" : @" (no settings at all)"] writeToFile:file atomically:YES encoding:NSUTF8StringEncoding error:nil];
                        exit(0);
                    });
                }];
            });
        } @catch (NSException *e) { [[NSString stringWithFormat:@"THROWN: %@\n", e] writeToFile:file atomically:YES encoding:NSUTF8StringEncoding error:nil]; return 1; }
        [NSApp run];
    }
    return 0;
}
