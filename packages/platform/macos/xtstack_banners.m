/* Whether macOS shows the banners of XTStack, and the question that lets the user allow them. `ui.desktop` posts the
 * banners and tells the clicks, but it has no call for the answer of the user. Ported from rune-notify (mac.rs). */
#import <Foundation/Foundation.h>
#import <UserNotifications/UserNotifications.h>

/* Only an app bundle has a notification center: without one, the call of the system throws. */
static BOOL xt_has_bundle(void) {
    NSBundle *bundle = [NSBundle mainBundle];
    return bundle.bundleIdentifier.length > 0 && [bundle.bundlePath.pathExtension isEqualToString:@"app"];
}

/* -1: no answer. 0: the user was not asked yet. 1: banners show. 2: the user blocks them. Waits at most 2 seconds, so
 * call it from a worker. */
int xt_banner_state(void) {
    @autoreleasepool {
        if (!xt_has_bundle()) return -1;
        __block int state = -1;
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        [[UNUserNotificationCenter currentNotificationCenter] getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *now) {
            switch (now.authorizationStatus) {
                case UNAuthorizationStatusNotDetermined: state = 0; break;
                case UNAuthorizationStatusDenied: state = 2; break;
                default: state = 1; break;
            }
            dispatch_semaphore_signal(done);
        }];
        if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 2 * (int64_t)NSEC_PER_SEC)) != 0) return -1;
        return state;
    }
}

/* Asks the user once. macOS remembers the answer, and a later call asks nothing. */
void xt_banner_ask(void) {
    @autoreleasepool {
        if (!xt_has_bundle()) return;
        [[UNUserNotificationCenter currentNotificationCenter]
            requestAuthorizationWithOptions:(UNAuthorizationOptionAlert | UNAuthorizationOptionSound)
                          completionHandler:^(__unused BOOL granted, __unused NSError *error) {}];
    }
}
