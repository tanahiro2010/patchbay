#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#include <stdio.h>
#include <stdlib.h>

static NSStatusItem *unexpectedStatusItem(id bar, SEL selector, CGFloat length) {
    fputs("Headless Device Switcher requested a menu bar item\n", stderr);
    _Exit(1);
}

__attribute__((constructor)) static void observeStatusItems(void) {
    Method method = class_getInstanceMethod([NSStatusBar class], @selector(statusItemWithLength:));
    if (!method) {
        fputs("Could not observe NSStatusBar status item creation\n", stderr);
        _Exit(1);
    }
    method_setImplementation(method, (IMP)unexpectedStatusItem);
    fputs("Observing NSStatusBar status item creation\n", stderr);
}
