// Is loaded into a program that opens a window, and gives AppKit from within what a person would do, as `mac_desktop.py` says it by
// a line for each: from without it takes a permission that a person gives, and a screen that is on and not locked. What the
// person's Mac has for a keyboard, a layout, a pointer and a pace of its screen is put in the place of its own, so it is the same on each.
#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#import <GameController/GameController.h>
#import <IOSurface/IOSurface.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <dlfcn.h>
#include <execinfo.h>
#include <objc/runtime.h>
#include <signal.h>
#include <sys/ucontext.h>

static NSString *layout = @"com.apple.keylayout.US";
static NSUInteger held;
static NSCursor *shown;
// Where the program last put the pointer, from the upper left corner of the first screen.
static CGPoint warped;

@interface NSView (Hype)
- (void)tick:(id)link;
@end

static TISInputSourceRef layout_of(NSString *name) {
    NSDictionary *with = @{(__bridge id)kTISPropertyInputSourceID: name};
    CFArrayRef found = TISCreateInputSourceList((__bridge CFDictionaryRef)with, true);
    if (!found || CFArrayGetCount(found) == 0) {
        printf("= no layout %s\n", name.UTF8String);
        exit(1);
    }
    TISInputSourceRef source = (TISInputSourceRef)CFRetain(CFArrayGetValueAtIndex(found, 0));
    CFRelease(found);
    return source;
}

static TISInputSourceRef current_layout(void) { return layout_of(layout); }
static TISInputSourceRef latin_layout(void) { return layout_of(@"com.apple.keylayout.US"); }
static UInt8 keyboard(void) { return 40; }
static PhysicalKeyboardLayoutType kind(SInt16 type) { return kKeyboardANSI; }
static CGError warp(CGPoint to) { warped = to; return kCGErrorSuccess; }

#define INSTEAD(new, old) \
    __attribute__((used, section("__DATA,__interpose"))) static const void *of_##old[] = {(void *)new, (void *)old};
INSTEAD(current_layout, TISCopyCurrentKeyboardLayoutInputSource)
INSTEAD(latin_layout, TISCopyCurrentASCIICapableKeyboardLayoutInputSource)
INSTEAD(keyboard, LMGetKbdType)
INSTEAD(kind, KBGetLayoutType)
INSTEAD(warp, CGWarpMouseCursorPosition)

static NSWindow *window(void) {
    for (NSWindow *each in NSApp.windows)
        if ((each.isVisible || each.isMiniaturized) && [each.contentView respondsToSelector:@selector(tick:)]) return each;
    return nil;
}

// AppKit gives keys to the window that has them. In a program that no person went to there is none, and it then drops some, or has the menu take
// what is the window's. There they go to the program's window, or to the sheet before it, in AppKit's order. The window hears first that it has
// them, as from AppKit in a program that is active: a sheet that ends gives them back in no other.
static void (*give_event)(id, SEL, NSEvent *);
// The window that heard last that it has them, and not that it has them no longer.
static NSWindow *keyed;
static void give_keys(NSApplication *self, SEL name, NSEvent *event) {
    BOOL is_key = event.type == NSEventTypeKeyDown || event.type == NSEventTypeKeyUp || event.type == NSEventTypeFlagsChanged;
    NSWindow *of = window();
    if (!is_key || self.keyWindow || !of) {
        give_event(self, name, event);
        return;
    }
    if (of.attachedSheet) of = of.attachedSheet;
    else if (keyed != of) [of becomeKeyWindow];
    BOOL is_shortcut = event.type == NSEventTypeKeyDown && event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagControl);
    if (is_shortcut && ([of performKeyEquivalent:event] || [self.mainMenu performKeyEquivalent:event])) return;
    [of sendEvent:event];
}

static void press(NSWindow *of, unsigned code, int is_down, int is_repeat) {
    static const struct { unsigned code; NSUInteger flags; } holds[] = {
        {0x38, NSEventModifierFlagShift | 2}, {0x3c, NSEventModifierFlagShift | 4}, {0x3b, NSEventModifierFlagControl | 1},
        {0x3e, NSEventModifierFlagControl | 0x2000}, {0x3a, NSEventModifierFlagOption | 0x20},
        {0x3d, NSEventModifierFlagOption | 0x40}, {0x37, NSEventModifierFlagCommand | 8},
        {0x36, NSEventModifierFlagCommand | 0x10}, {0x39, NSEventModifierFlagCapsLock}};
    NSEventType type = is_down ? NSEventTypeKeyDown : NSEventTypeKeyUp;
    static BOOL is_held[sizeof holds / sizeof *holds];
    held = 0;
    for (size_t at = 0; at < sizeof holds / sizeof *holds; at++) {
        if (holds[at].code == code) {
            is_held[at] = is_down;
            type = NSEventTypeFlagsChanged;
        }
        // Of two that are alike each has a bit, and both have one.
        if (is_held[at]) held |= holds[at].flags;
    }
    CGEventRef raw = CGEventCreateKeyboardEvent(NULL, code, is_down);
    CGEventSetFlags(raw, held);
    NSEvent *own = [NSEvent eventWithCGEvent:raw];
    CFRelease(raw);
    BOOL types = type != NSEventTypeFlagsChanged;
    NSEvent *event = [NSEvent keyEventWithType:type location:NSZeroPoint modifierFlags:held timestamp:NSProcessInfo.processInfo.systemUptime
        windowNumber:of.windowNumber context:nil characters:types ? own.characters : @"" 
        charactersIgnoringModifiers:types ? own.charactersIgnoringModifiers : @"" isARepeat:is_repeat keyCode:code];
    [NSApp postEvent:event atStart:NO];
}

// Where the window has the point that is `x` and `y` from the upper left corner of what the program draws.
static NSPoint at(NSWindow *of, double x, double y) { return [of.contentView convertPoint:NSMakePoint(x, y) toView:nil]; }

static void point(NSWindow *of, int type, double x, double y, int button) {
    NSPoint place = at(of, x, y);
    double now = NSProcessInfo.processInfo.systemUptime;
    if (type == NSEventTypeMouseEntered || type == NSEventTypeMouseExited) {
        NSEvent *event = [NSEvent enterExitEventWithType:type location:place modifierFlags:0 timestamp:now windowNumber:of.windowNumber
            context:nil eventNumber:0 trackingNumber:0 userData:NULL];
        type == NSEventTypeMouseEntered ? [of.contentView mouseEntered:event] : [of.contentView mouseExited:event];
        return;
    }
    NSEvent *event = [NSEvent mouseEventWithType:type location:place modifierFlags:held timestamp:now windowNumber:of.windowNumber context:nil
        eventNumber:0 clickCount:1 pressure:1];
    if (button > 1) {
        CGEventRef raw = CGEventCreateCopy(event.CGEvent);
        CGEventSetIntegerValueField(raw, kCGMouseEventButtonNumber, button);
        event = [NSEvent eventWithCGEvent:raw];
        CFRelease(raw);
        type == NSEventTypeOtherMouseDown ? [of.contentView otherMouseDown:event] : [of.contentView otherMouseUp:event];
        return;
    }
    // The title bar and the edges take theirs by the window, and of moves only the view is told that the pointer is in.
    if (type == NSEventTypeMouseMoved) [of.contentView mouseMoved:event];
    else [NSApp postEvent:event atStart:NO];
}

static void scroll(NSWindow *of, int is_fine, int down, int right) {
    CGEventRef raw = CGEventCreateScrollWheelEvent(NULL, is_fine ? kCGScrollEventUnitPixel : kCGScrollEventUnitLine, 2, -down, -right);
    CGEventSetFlags(raw, held);
    [of.contentView scrollWheel:[NSEvent eventWithCGEvent:raw]];
    CFRelease(raw);
}

// The memory of the picture that the window's layer gave last.
static IOSurfaceRef given;
static id (*next_picture)(id, SEL);

static id keep_picture(id layer, SEL name) {
    // Else its memory is as the GPU packs it.
    ((CAMetalLayer *)layer).framebufferOnly = NO;
    id<CAMetalDrawable> next = next_picture(layer, name);
    if (given) CFRelease(given);
    given = next ? (IOSurfaceRef)CFRetain(next.texture.iosurface) : NULL;
    return next;
}

// Writes the picture itself, as nothing is seen of a window on a screen that is off.
static void presented(const char *path) {
    if (!given) {
        printf("= no picture\n");
        return;
    }
    // The GPU is done with it by then, and the next one waits for this thread.
    usleep(100000);
    IOSurfaceLock(given, kIOSurfaceLockReadOnly, NULL);
    size_t width = IOSurfaceGetWidth(given), height = IOSurfaceGetHeight(given);
    FILE *file = fopen(path, "wb");
    for (size_t y = 0; y < height; y++)
        fwrite((char *)IOSurfaceGetBaseAddress(given) + y * IOSurfaceGetBytesPerRow(given), 4, width, file);
    fclose(file);
    IOSurfaceUnlock(given, kIOSurfaceLockReadOnly, NULL);
    printf("= picture %zu %zu\n", width, height);
}

// Writes what the system shows of the window without its title bar, 4 bytes a pixel of sRGB, of which blue is the first.
static void picture(NSWindow *of, const char *path) {
    CGImageRef (*take)(CGRect, uint32_t, uint32_t, uint32_t) = dlsym(RTLD_DEFAULT, "CGWindowListCreateImage");
    // This window alone, as it is without its shadow, by pixels.
    CGImageRef image = take ? take(CGRectNull, 1 << 3, (uint32_t)of.windowNumber, 1 | 1 << 3) : NULL;
    if (!image) {
        printf("= no picture\n");
        return;
    }
    NSSize size = [of.contentView convertSizeToBacking:of.contentView.bounds.size];
    size_t width = size.width, height = size.height, whole = CGImageGetHeight(image);
    unsigned char *rows = calloc(height, width * 4);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef into = CGBitmapContextCreate(rows, width, height, 8, width * 4, space, kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Little);
    CGContextSetInterpolationQuality(into, kCGInterpolationNone);
    // The bar is what the image has more.
    CGContextDrawImage(into, CGRectMake(0, 0, CGImageGetWidth(image), whole), image);
    FILE *file = fopen(path, "wb");
    fwrite(rows, 4 * width, height, file);
    fclose(file);
    CGContextRelease(into);
    CGColorSpaceRelease(space);
    CGImageRelease(image);
    free(rows);
    printf("= picture %zu %zu\n", width, height);
}

// What is dragged over the window, as the system tells a view of it.
@interface HandDrag : NSObject
@property(readonly) NSPasteboard *draggingPasteboard;
@property NSPoint draggingLocation;
@property NSDragOperation draggingSourceOperationMask;
@end

@implementation HandDrag
- (instancetype)init {
    if ((self = [super init])) _draggingPasteboard = [NSPasteboard pasteboardWithUniqueName];
    return self;
}
@end

static HandDrag *dragged;

static void fill_board(NSArray<NSString *> *word) {
    if (!dragged) dragged = [HandDrag new];
    [dragged.draggingPasteboard clearContents];
    if ([word[1] isEqual:@"text"]) {
        [dragged.draggingPasteboard setString:@"/a" forType:NSPasteboardTypeString];
        return;
    }
    NSMutableArray<NSURL *> *urls = [NSMutableArray new];
    for (NSUInteger nth = 2; nth < word.count; nth++) [urls addObject:[NSURL fileURLWithPath:word[nth].stringByRemovingPercentEncoding isDirectory:NO]];
    [dragged.draggingPasteboard writeObjects:urls];
}

static void drag(NSView *view, NSString *how, NSPoint place, NSUInteger allowed) {
    dragged.draggingLocation = place;
    dragged.draggingSourceOperationMask = allowed;
    id<NSDraggingInfo> info = (id)dragged;
    if (![view.registeredDraggedTypes containsObject:NSPasteboardTypeFileURL]) printf("= the view takes no files\n");
    else if ([how isEqual:@"enter"]) printf("= drag %lu\n", (unsigned long)[view draggingEntered:info]);
    else if ([how isEqual:@"move"]) printf("= drag %lu\n", (unsigned long)[view draggingUpdated:info]);
    else if ([how isEqual:@"leave"]) [view draggingExited:info];
    else printf("= drag %d\n", [view performDragOperation:info]);
}

static void tell_menu(NSMenu *menu, NSString *before) {
    for (NSMenuItem *item in menu.itemArray) {
        if (item.separatorItem) printf("= %s-\n", before.UTF8String);
        else if (item.submenu) {
            printf("= %s%s\n", before.UTF8String, item.submenu.title.UTF8String);
            tell_menu(item.submenu, [before stringByAppendingString:@" "]);
        } else
            printf("= %s%s '%s' %lx %d %d\n", before.UTF8String, item.title.UTF8String, item.keyEquivalent.UTF8String,
                (unsigned long)item.keyEquivalentModifierMask, item.state == NSControlStateValueOn, item.isEnabled);
    }
}

static BOOL choose(NSMenu *menu, NSString *title) {
    for (NSMenuItem *item in menu.itemArray) {
        if (item.submenu && choose(item.submenu, title)) return YES;
        if (!item.submenu && [item.title isEqual:title]) {
            [menu performActionForItemAtIndex:[menu indexOfItem:item]];
            return YES;
        }
    }
    return NO;
}

// Another process shows the panel, and `URLs` is a copy of what is chosen there until it says how the panel ended, which
// `endSheet` does not wait for. As a panel for a folder comes, the copy names one above its own for some milliseconds. One that
// goes on so for all `tries` is accepted as it is, and the test tells which folder that gave.
static void accept_sheet(NSWindow *of, NSSavePanel *panel, int tries) {
    if (of.attachedSheet != panel) return;
    BOOL is_for_folder = [panel isKindOfClass:NSOpenPanel.class] && ((NSOpenPanel *)panel).canChooseDirectories;
    if (!is_for_folder || tries == 0 || [((NSOpenPanel *)panel).URLs.firstObject.path isEqual:panel.directoryURL.path]) {
        [of endSheet:panel returnCode:NSModalResponseOK];
        return;
    }
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{ accept_sheet(of, panel, tries - 1); });
}

// The dialog for files that is before the window.
static void sheet(NSWindow *of, NSString *does) {
    NSSavePanel *panel = (NSSavePanel *)of.attachedSheet;
    if (![panel isKindOfClass:NSSavePanel.class]) printf("= no sheet\n");
    else if ([does isEqual:@"ok"]) accept_sheet(of, panel, 200);
    else if ([does isEqual:@"cancel"]) [panel cancel:nil];
    else {
        printf("= sheet '%s' '%s' %s", panel.message.UTF8String, [panel isKindOfClass:NSOpenPanel.class] ? "" : panel.nameFieldStringValue.UTF8String,
            panel.directoryURL.path.UTF8String);
        for (UTType *type in panel.allowedContentTypes) printf(" .%s", type.preferredFilenameExtension.UTF8String);
        if ([panel isKindOfClass:NSOpenPanel.class]) {
            NSOpenPanel *open = (NSOpenPanel *)panel;
            printf(" %d%d%d", open.canChooseFiles, open.canChooseDirectories, open.allowsMultipleSelection);
        }
        printf("\n");
    }
}

static GCController *controller;

static void play_pad(NSArray<NSString *> *word) {
    NSString *does = word[1];
    if ([does isEqual:@"make"]) {
        controller = [GCController controllerWithExtendedGamepad];
        printf("= pad '%s'\n", controller.vendorName.UTF8String ?: "");
        return;
    }
    if ([does isEqual:@"come"] || [does isEqual:@"go"]) {
        NSNotificationName name = [does isEqual:@"come"] ? GCControllerDidConnectNotification : GCControllerDidDisconnectNotification;
        [NSNotificationCenter.defaultCenter postNotificationName:name object:controller];
        return;
    }
    GCExtendedGamepad *gamepad = controller.extendedGamepad;
    id part = [gamepad valueForKeyPath:does];
    // A button and an axis have it alike.
    [(GCControllerAxisInput *)part setValue:word[2].floatValue];
    // Of one that no hardware moves nobody may be told, and to be told twice is no news.
    if (gamepad.valueChangedHandler) gamepad.valueChangedHandler(gamepad, part);
}

static NSRange range(int location, int length) { return NSMakeRange(location < 0 ? NSNotFound : location, length); }

// How often a window that is to be minimized is passed over yet, as AppKit does for a moment after it was fullscreen.
static int pass_over_count;
static void (*own_miniaturize)(id, SEL, id);

static void miniaturize(NSWindow *self, SEL name, id sender) {
    if (pass_over_count > 0) pass_over_count--;
    else own_miniaturize(self, name, sender);
}

static void pass_over(int count) {
    pass_over_count = count;
    if (!own_miniaturize) own_miniaturize = (void (*)(id, SEL, id))method_setImplementation(class_getInstanceMethod(NSWindow.class, @selector(miniaturize:)), (IMP)miniaturize);
}

static BOOL is_edge;
static void (*send_event)(id, SEL, NSEvent *);

// Stands in for AppKit, which holds an edge in a loop of its own as this does, but on a lit screen takes only a real pointer for that.
static void hold_edge(NSWindow *self, SEL name, NSEvent *event) {
    if (!is_edge || event.type != NSEventTypeLeftMouseDown) {
        send_event(self, name, event);
        return;
    }
    is_edge = NO;
    NSEventMask mask = NSEventMaskLeftMouseDragged | NSEventMaskLeftMouseUp;
    while ((event = [NSApp nextEventMatchingMask:mask untilDate:NSDate.distantFuture inMode:NSEventTrackingRunLoopMode dequeue:YES]).type
        != NSEventTypeLeftMouseUp) {
        NSPoint corner = [self.contentView convertPoint:event.locationInWindow fromView:nil];
        [self setContentSize:NSMakeSize(corner.x, corner.y)];
    }
}

// Of the ticks of the screen since they were last told: how many, and the least time between two of the pictures they are for.
static void (*own_tick)(id, SEL, CADisplayLink *);
static NSUInteger tick_count;
static CFTimeInterval tick_last, tick_gap, tick_duration;

static void count_tick(id self, SEL name, CADisplayLink *link) {
    if (tick_count++) tick_gap = MIN(tick_gap, link.timestamp - tick_last);
    tick_last = link.timestamp;
    tick_duration = link.duration;
    own_tick(self, name, link);
}

static void tell_pace(NSView *view) {
    if (!own_tick) {
        Method tick = class_getInstanceMethod(object_getClass(view), @selector(tick:));
        own_tick = (void (*)(id, SEL, CADisplayLink *))method_setImplementation(tick, (IMP)count_tick);
    }
    printf("= pace %lu %f %f\n", (unsigned long)tick_count, tick_gap, tick_duration);
    tick_count = 0;
    tick_gap = INFINITY;
}

static void obey(NSString *line) {
    NSArray<NSString *> *word = [line componentsSeparatedByString:@" "];
    NSString *does = word[0];
    double (^n)(NSUInteger) = ^(NSUInteger nth) { return nth < word.count ? word[nth].doubleValue : 0; };
    NSWindow *of = window();
    NSView<NSTextInputClient> *view = of.contentView;
    if ([does isEqual:@"layout"]) layout = word[1];
    else if ([does isEqual:@"key"]) press(of, n(1), n(2), n(3));
    else if ([does isEqual:@"point"]) point(of, n(1), n(2), n(3), n(4));
    else if ([does isEqual:@"edge"]) is_edge = YES;
    else if ([does isEqual:@"scroll"]) scroll(of, n(1), n(2), n(3));
    else if ([does isEqual:@"focus"]) n(1) ? [of becomeKeyWindow] : [of resignKeyWindow];
    else if ([does isEqual:@"resize"]) [of setContentSize:NSMakeSize(n(1), n(2))];
    else if ([does isEqual:@"close"]) [of performClose:nil];
    // As its button does, which the system turns off while a sheet is there.
    else if ([does isEqual:@"leave"]) [of.delegate windowShouldClose:of];
    else if ([does isEqual:@"sheet"]) sheet(of, word[1]);
    else if ([does isEqual:@"pass_over"]) pass_over(n(1));
    else if ([does isEqual:@"quit"]) [NSApp terminate:nil];
    else if ([does isEqual:@"screens"])
        [NSNotificationCenter.defaultCenter postNotificationName:NSApplicationDidChangeScreenParametersNotification object:NSApp];
    else if ([does isEqual:@"insert"]) [view insertText:word[1] replacementRange:range(n(2), n(3))];
    else if ([does isEqual:@"mark"])
        [view setMarkedText:word[1] selectedRange:range(n(2), n(3)) replacementRange:range(-1, 0)];
    else if ([does isEqual:@"board"]) fill_board(word);
    else if ([does isEqual:@"drag"]) drag(view, word[1], at(of, n(2), n(3)), n(4));
    else if ([does isEqual:@"pace"]) tell_pace(view);
    else if ([does isEqual:@"menus"]) {
        for (NSUInteger nth = 1; nth < NSApp.mainMenu.itemArray.count; nth++) {
            NSMenu *menu = NSApp.mainMenu.itemArray[nth].submenu;
            printf("= %s\n", menu.title.UTF8String);
            tell_menu(menu, @" ");
        }
    } else if ([does isEqual:@"choose"]) {
        if (!choose(NSApp.mainMenu, word[1])) printf("= there is no such choice\n");
    } else if ([does isEqual:@"pad"]) play_pad(word);
    else if ([does isEqual:@"unmark"]) [view unmarkText];
    else if ([does isEqual:@"text"]) {
        NSRange selected = view.selectedRange, marked = view.markedRange;
        NSAttributedString *text = [view attributedSubstringForProposedRange:selected actualRange:NULL];
        NSRect rect = [of convertRectFromScreen:[view firstRectForCharacterRange:selected actualRange:NULL]];
        rect = [view convertRect:rect fromView:nil];
        printf("= text %s %s '%s' %g %g %g %g %d\n", NSStringFromRange(selected).UTF8String,
            marked.location == NSNotFound ? "none" : NSStringFromRange(marked).UTF8String, text.string.UTF8String ?: "", rect.origin.x,
            rect.origin.y, rect.size.width, rect.size.height, view.inputContext != nil);
    } else if ([does isEqual:@"cursor"]) {
        shown = nil;
        [view resetCursorRects];
        printf("= cursor %s %g\n", shown == NSCursor.IBeamCursor ? "text" : shown == NSCursor.arrowCursor ? "arrow" : "another",
            shown.image.size.width);
    } else if ([does isEqual:@"warped"]) {
        NSPoint place = NSMakePoint(warped.x, NSScreen.screens[0].frame.size.height - warped.y);
        place = [view convertPoint:[of convertPointFromScreen:place] fromView:nil];
        printf("= warped %g %g\n", place.x, place.y);
    } else if ([does isEqual:@"state"])
        printf("= state %g %g %d %d %d '%s'\n", of.contentView.bounds.size.width, of.contentView.bounds.size.height, of.isZoomed,
            of.isMiniaturized, (of.styleMask & NSWindowStyleMaskFullScreen) != 0, of.title.UTF8String);
    else if ([does isEqual:@"picture"]) getenv("HAND_TICKS") ? presented(word[1].UTF8String) : picture(of, word[1].UTF8String);
    else printf("= what is '%s'?\n", line.UTF8String);
    printf("= done\n");
    fflush(stdout);
}

static void keep_cursor(id self, SEL name, NSRect rect, NSCursor *cursor) { shown = cursor; }

// Tells where the program was, as the system writes down no crash of a program that a runner's machine ran, and has the signal end it.
static void tell_fault(int number, siginfo_t *info, void *context) {
    dprintf(STDOUT_FILENO, "signal %d at %p\n", number, info->si_addr);
    // The first that `backtrace` finds is who called the function that the signal came in.
    ucontext_t *was = context;
    void *calls[64] = {(void *)__darwin_arm_thread_state64_get_pc(was->uc_mcontext->__ss), (void *)__darwin_arm_thread_state64_get_lr(was->uc_mcontext->__ss)};
    backtrace_symbols_fd(calls, 2 + backtrace(calls + 2, 62), STDOUT_FILENO);
    raise(number);
}

// The program puts none in the place of one that is there.
static void hear_faults(void) {
    static char room[1 << 16];
    stack_t stack = {.ss_sp = room, .ss_size = sizeof room};
    sigaltstack(&stack, NULL);
    struct sigaction act = {.sa_sigaction = tell_fault, .sa_flags = SA_SIGINFO | SA_ONSTACK | SA_RESETHAND};
    int faults[] = {SIGSEGV, SIGBUS, SIGILL, SIGTRAP, SIGABRT};
    for (size_t nth = 0; nth < sizeof faults / sizeof *faults; nth++) sigaction(faults[nth], &act, NULL);
}

__attribute__((constructor)) static void start(void) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    hear_faults();
    method_setImplementation(class_getInstanceMethod(NSView.class, @selector(addCursorRect:cursor:)), (IMP)keep_cursor);
    Method next = class_getInstanceMethod(CAMetalLayer.class, @selector(nextDrawable));
    next_picture = (id (*)(id, SEL))method_setImplementation(next, (IMP)keep_picture);
    Method take = class_getInstanceMethod(NSWindow.class, @selector(sendEvent:));
    send_event = (void (*)(id, SEL, NSEvent *))method_setImplementation(take, (IMP)hold_edge);
    Method give = class_getInstanceMethod(NSApplication.class, @selector(sendEvent:));
    give_event = (void (*)(id, SEL, NSEvent *))method_setImplementation(give, (IMP)give_keys);
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserverForName:NSWindowDidBecomeKeyNotification object:nil queue:nil usingBlock:^(NSNotification *note) { keyed = note.object; }];
    [center addObserverForName:NSWindowDidResignKeyNotification object:nil queue:nil usingBlock:^(NSNotification *note) {
        if (keyed == note.object) keyed = nil;
    }];
    // A screen that is off takes no picture and says so to nobody.
    if (getenv("HAND_TICKS"))
        [NSTimer scheduledTimerWithTimeInterval:1.0 / 60 repeats:YES block:^(NSTimer *timer) { [window().contentView tick:nil]; }];
    [NSThread detachNewThreadWithBlock:^{
        char line[4096];
        while (fgets(line, sizeof line, stdin)) {
            line[strcspn(line, "\n")] = 0;
            NSString *text = @(line);
            CFRunLoopPerformBlock(CFRunLoopGetMain(), kCFRunLoopCommonModes, ^{ obey(text); });
            CFRunLoopWakeUp(CFRunLoopGetMain());
        }
    }];
}
