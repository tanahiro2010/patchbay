ObjC.import('CoreGraphics');

function run(args) {
    const pid = Number(args[0]);
    const options = $.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements;
    const info = $.CGWindowListCopyWindowInfo(options, $.kCGNullWindowID);
    const windows = ObjC.deepUnwrap(ObjC.castRefToObject(info));
    const pickers = windows.filter(
        window => window.kCGWindowOwnerPID === pid && window.kCGWindowBounds.Height >= 100,
    );
    if (pickers.length !== 1) {
        throw new Error('Expected one on-screen Device Switcher picker');
    }
    return String(pickers[0].kCGWindowNumber);
}
