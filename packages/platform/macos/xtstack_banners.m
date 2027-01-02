/* Whether macOS shows the banners of XTStack, and the question that lets the user allow them. `ui.desktop` posts the
 * banners and tells the clicks, but it has no call for the answer of the user. Ported from rune-notify (mac.rs). */
#import <Foundation/Foundation.h>
#import <UserNotifications/UserNotifications.h>
#import <objc/runtime.h>

/* The delegate of the notification center in `ui.desktop`. It tells the clicks, but without a method of its own for a
 * banner that arrives while the app is in front, macOS shows nothing then. */
static const char *const XT_DELEGATE = "BloodDesktopNotifDelegate";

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

/* Gives the delegate that method: the banner shows and stays in the list, as in the Rust app (rune-notify, mac.rs).
 * Call it before the first banner call of `ui.desktop`, which sets the delegate. */
void xt_banner_present(void) {
    Class delegate = objc_getClass(XT_DELEGATE);
    if (delegate == Nil) return;
    IMP present = imp_implementationWithBlock(^(__unused id self, __unused UNUserNotificationCenter *center,
                                                UNNotification *note, void (^done)(UNNotificationPresentationOptions)) {
        UNNotificationPresentationOptions options = UNNotificationPresentationOptionList | UNNotificationPresentationOptionBanner;
        if (note.request.content.sound != nil) options |= UNNotificationPresentationOptionSound;
        done(options);
    });
    class_addMethod(delegate, @selector(userNotificationCenter:willPresentNotification:withCompletionHandler:), present, "v@:@@@?");
}

/* For the tests: what the delegate answers for a banner that arrives in front. 0 when it has no such method, -1 when
 * the program has no such delegate. Nothing is posted. */
int xt_banner_front_options(void) {
    @autoreleasepool {
        Class delegate = objc_getClass(XT_DELEGATE);
        if (delegate == Nil) return -1;
        id<UNUserNotificationCenterDelegate> one = [[delegate alloc] init];
        if (![one respondsToSelector:@selector(userNotificationCenter:willPresentNotification:withCompletionHandler:)]) return 0;
        __block int got = 0;
        id nothing = nil;
        [one userNotificationCenter:nothing willPresentNotification:nothing withCompletionHandler:^(UNNotificationPresentationOptions options) {
            got = (int)options;
        }];
        return got;
    }
}
