/* What the app needs from macOS and `ui` does not give: whether the system is dark, and the files that are dropped on the
 * window. */
#import <Cocoa/Cocoa.h>
#import <objc/runtime.h>

/* 1 when the system is dark. Asked from any thread, and it follows a change of the system. */
int xt_system_dark(void) {
    @autoreleasepool {
        return [[[NSUserDefaults standardUserDefaults] stringForKey:@"AppleInterfaceStyle"] isEqualToString:@"Dark"] ? 1 : 0;
    }
}

/* 1 when the user asked the system for less motion: Accessibility, Reduce motion. */
int xt_system_calm(void) {
    @autoreleasepool {
        return [[NSWorkspace sharedWorkspace] accessibilityDisplayShouldReduceMotion] ? 1 : 0;
    }
}

/* The drops that wait for the app: each path, and where it was let go, in points from the top left corner of the view.
 * Touched on the main thread only. */
@interface XtDrop : NSObject
@property(copy) NSString *path;
@property NSPoint at;
@end
@implementation XtDrop
@end

static NSMutableArray<XtDrop *> *xt_drops;

static NSArray<NSURL *> *xt_drop_urls(NSPasteboard *board) {
    return [board readObjectsForClasses:@[ NSURL.class ] options:@{NSPasteboardURLReadingFileURLsOnlyKey : @YES}];
}

static NSDragOperation xt_drag_over(__unused id self, __unused SEL cmd, id<NSDraggingInfo> info) {
    return xt_drop_urls(info.draggingPasteboard).count > 0 ? NSDragOperationCopy : NSDragOperationNone;
}

static BOOL xt_drag_drop(id self, __unused SEL cmd, id<NSDraggingInfo> info) {
    NSView *view = self;
    NSArray<NSURL *> *urls = xt_drop_urls(info.draggingPasteboard);
    if (urls.count == 0) return NO;
    NSPoint at = [view convertPoint:info.draggingLocation fromView:nil];
    if (!view.isFlipped) at.y = view.bounds.size.height - at.y;
    if (xt_drops == nil) xt_drops = [NSMutableArray array];
    for (NSURL *url in urls) {
        XtDrop *drop = [[XtDrop alloc] init];
        drop.path = url.path;
        drop.at = at;
        [xt_drops addObject:drop];
    }
    /* Ends the wait of the window loop, so that the files are there at once. */
    NSEvent *wake = [NSEvent otherEventWithType:NSEventTypeApplicationDefined
                                       location:NSZeroPoint
                                  modifierFlags:0
                                      timestamp:0
                                   windowNumber:0
                                        context:nil
                                        subtype:0
                                          data1:0
                                          data2:0];
    [NSApp postEvent:wake atStart:NO];
    return YES;
}

static void xt_drop_teach(Class type) {
    class_addMethod(type, @selector(draggingEntered:), (IMP)xt_drag_over, "Q@:@");
    class_addMethod(type, @selector(draggingUpdated:), (IMP)xt_drag_over, "Q@:@");
    class_addMethod(type, @selector(performDragOperation:), (IMP)xt_drag_drop, "B@:@");
}

static void xt_drop_register(NSView *view, Class type) {
    if ([view isKindOfClass:type]) [view registerForDraggedTypes:@[ NSPasteboardTypeFileURL ]];
    for (NSView *child in view.subviews) xt_drop_register(child, type);
}

/* Lets the views of the open windows take files. Call it from the window's thread after the window is open. */
void xt_drop_install(void) {
    @autoreleasepool {
        Class type = objc_getClass("UiMetalView");
        if (type == Nil || NSApp == nil) return;
        xt_drop_teach(type);
        for (NSWindow *window in NSApp.windows) {
            if (window.contentView != nil) xt_drop_register(window.contentView, type);
        }
    }
}

/* Takes the oldest dropped path into `path` and its point into `at` (x, y). Gives the length of the path, 0 when none
 * waits. A path that does not fit is left out. */
size_t xt_drop_take(uint8_t *path, size_t cap, float *at) {
    @autoreleasepool {
        while (xt_drops.count > 0) {
            XtDrop *drop = xt_drops[0];
            [xt_drops removeObjectAtIndex:0];
            NSData *text = [drop.path dataUsingEncoding:NSUTF8StringEncoding];
            if (text.length == 0 || text.length > cap) continue;
            memcpy(path, text.bytes, text.length);
            at[0] = (float)drop.at.x;
            at[1] = (float)drop.at.y;
            return text.length;
        }
        return 0;
    }
}

/* For the tests: a view that is on no screen, and a drag that names one file. */
@interface XtDropTestView : NSView
@end
@implementation XtDropTestView
- (BOOL)isFlipped { return YES; }
@end

@interface XtDropTestDrag : NSObject
@property(strong) NSPasteboard *board;
@property NSPoint place;
@end
@implementation XtDropTestDrag
- (NSPasteboard *)draggingPasteboard { return _board; }
- (NSPoint)draggingLocation { return _place; }
@end

/* Drops `path` on such a view, at `x` and half its height, the way macOS does. 1 when the view took it. */
int xt_drop_test(const uint8_t *path, size_t len, float x) {
    @autoreleasepool {
        xt_drop_teach(XtDropTestView.class);
        XtDropTestView *view = [[XtDropTestView alloc] initWithFrame:NSMakeRect(0, 0, 400, 300)];
        XtDropTestDrag *drag = [[XtDropTestDrag alloc] init];
        drag.board = [NSPasteboard pasteboardWithUniqueName];
        drag.place = NSMakePoint(x, 150);
        NSString *text = [[NSString alloc] initWithBytes:path length:len encoding:NSUTF8StringEncoding];
        [drag.board clearContents];
        if (text.length > 0) [drag.board writeObjects:@[ [NSURL fileURLWithPath:text] ]];
        id<NSDraggingDestination> target = (id<NSDraggingDestination>)view;
        int taken = 0;
        if ([target draggingEntered:(id<NSDraggingInfo>)drag] == NSDragOperationCopy) {
            taken = [target performDragOperation:(id<NSDraggingInfo>)drag] ? 1 : 0;
        }
        [drag.board releaseGlobally];
        return taken;
    }
}
