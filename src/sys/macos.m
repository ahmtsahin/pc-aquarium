//! macOS system bridge: desktop wallpaper layer, menu bar icon,
//! display refresh counter, network connections, and process metrics.

#import <Cocoa/Cocoa.h>
#import <CoreGraphics/CoreGraphics.h>
#import <CoreVideo/CoreVideo.h>
#include <libproc.h>
#include <mach/mach.h>
#include <mach/mach_time.h>
#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/proc_info.h>
#include <sys/resource.h>
#include <time.h>
#include <unistd.h>

#ifndef PROC_PIDPATHINFO_MAXSIZE
#define PROC_PIDPATHINFO_MAXSIZE 4096
#endif

typedef struct {
    int32_t x;
    int32_t y;
    int32_t w;
    int32_t h;
    uint32_t display_id;
    uint8_t primary;
} PaScreen;

typedef struct {
    int32_t x;
    int32_t y;
    int32_t w;
    int32_t h;
} PaRect;

void pa_local_time(uint16_t out[6]) {
    time_t now = time(NULL);
    struct tm lt;
    memset(&lt, 0, sizeof(lt));
    if (localtime_r(&now, &lt) == NULL) {
        out[0] = 2026;
        out[1] = 1;
        out[2] = 1;
        out[3] = 13;
        out[4] = 0;
        out[5] = 0;
        return;
    }
    out[0] = (uint16_t)(lt.tm_year + 1900);
    out[1] = (uint16_t)(lt.tm_mon + 1);
    out[2] = (uint16_t)lt.tm_mday;
    out[3] = (uint16_t)lt.tm_hour;
    out[4] = (uint16_t)lt.tm_min;
    out[5] = (uint16_t)lt.tm_sec;
}

int64_t pa_qpc_ns(void) {
    static mach_timebase_info_data_t tb = {0, 0};
    if (tb.denom == 0) {
        mach_timebase_info(&tb);
        if (tb.denom == 0) {
            tb.numer = 1;
            tb.denom = 1;
        }
    }
    uint64_t t = mach_absolute_time();
    return (int64_t)(((__uint128_t)t * tb.numer) / tb.denom);
}

static int64_t host_time_to_ns(uint64_t host_time) {
    static mach_timebase_info_data_t tb = {0, 0};
    if (tb.denom == 0) {
        mach_timebase_info(&tb);
        if (tb.denom == 0) {
            tb.numer = 1;
            tb.denom = 1;
        }
    }
    return (int64_t)(((__uint128_t)host_time * tb.numer) / tb.denom);
}

void pa_self_memory_mb(float *resident_mb, float *footprint_mb) {
    float res = 0.0f;
    float foot = 0.0f;
    struct mach_task_basic_info info;
    mach_msg_type_number_t count = MACH_TASK_BASIC_INFO_COUNT;
    if (task_info(mach_task_self(), MACH_TASK_BASIC_INFO, (task_info_t)&info, &count) == KERN_SUCCESS) {
        res = (float)info.resident_size / 1048576.0f;
    }
    struct rusage_info_v4 ru;
    memset(&ru, 0, sizeof(ru));
    if (proc_pid_rusage(getpid(), RUSAGE_INFO_V4, (rusage_info_t *)&ru) == 0) {
        foot = (float)ru.ri_phys_footprint / 1048576.0f;
    }
    *resident_mb = res;
    *footprint_mb = foot > 0.0f ? foot : res;
}

void pa_system_lang(char *buf, int32_t cap) {
    if (!buf || cap <= 0) {
        return;
    }
    buf[0] = '\0';
    @autoreleasepool {
        NSArray<NSString *> *langs = [NSLocale preferredLanguages];
        NSString *first = langs.firstObject;
        if (first.length > 0) {
            const char *utf8 = first.UTF8String;
            if (utf8) {
                strlcpy(buf, utf8, (size_t)cap);
            }
        }
    }
}

typedef struct {
    uint32_t pid;
    uint64_t start_abstime;
    uint64_t cpu_time_ns;
    uint64_t footprint;
} PaProcStat;

// Collects per-process CPU time and physical memory footprint in a single rusage syscall
// per process, avoiding expensive sysctl(KERN_PROCARGS2) lookups on every sample tick.
int32_t pa_sample_procs(PaProcStat *out, int32_t max_count) {
    if (!out || max_count <= 0) {
        return 0;
    }
    static mach_timebase_info_data_t tb = {0, 0};
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        mach_timebase_info(&tb);
        if (tb.denom == 0) {
            tb.numer = 1;
            tb.denom = 1;
        }
    });

    int est = proc_listallpids(NULL, 0);
    if (est <= 0) {
        return 0;
    }
    int cap_pids = est + 128;
    pid_t *pids = (pid_t *)malloc((size_t)cap_pids * sizeof(pid_t));
    if (!pids) {
        return 0;
    }
    int count = proc_listallpids(pids, cap_pids * (int)sizeof(pid_t));
    if (count > cap_pids) {
        count = cap_pids;
    }

    int32_t written = 0;
    for (int i = 0; i < count && written < max_count; i++) {
        pid_t pid = pids[i];
        if (pid <= 0) {
            continue;
        }
        struct rusage_info_v4 ru;
        if (proc_pid_rusage(pid, RUSAGE_INFO_V4, (rusage_info_t *)&ru) != 0) {
            continue;
        }
        uint64_t ticks = ru.ri_user_time + ru.ri_system_time;
        uint64_t cpu_ns = (uint64_t)(((__uint128_t)ticks * tb.numer) / tb.denom);
        out[written].pid = (uint32_t)pid;
        out[written].start_abstime = ru.ri_proc_start_abstime;
        out[written].cpu_time_ns = cpu_ns;
        out[written].footprint = ru.ri_phys_footprint;
        written++;
    }
    free(pids);
    return written;
}

// Resolves a process path or name on first sight of a (pid, start_abstime) pair.
int32_t pa_proc_label(int32_t pid, char *buf, int32_t cap) {
    if (!buf || cap <= 0 || pid <= 0) {
        return 0;
    }
    buf[0] = '\0';
    char path[PROC_PIDPATHINFO_MAXSIZE];
    int plen = proc_pidpath(pid, path, (uint32_t)sizeof(path));
    if (plen > 0) {
        size_t copied = strlcpy(buf, path, (size_t)cap);
        return (int32_t)(copied < (size_t)cap ? copied : (size_t)(cap - 1));
    }
    struct proc_bsdinfo bsd;
    if (proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &bsd, (int)sizeof(bsd)) == (int)sizeof(bsd)) {
        const char *name = bsd.pbi_name[0] ? bsd.pbi_name : bsd.pbi_comm;
        if (name[0]) {
            size_t copied = strlcpy(buf, name, (size_t)cap);
            return (int32_t)(copied < (size_t)cap ? copied : (size_t)(cap - 1));
        }
    }
    int nlen = proc_name(pid, buf, (uint32_t)cap);
    if (nlen > 0) {
        buf[cap - 1] = '\0';
        return (int32_t)strlen(buf);
    }
    return 0;
}

typedef void (*PaTcpCb)(
    void *ctx,
    uint32_t pid,
    uint8_t is_v6,
    const uint8_t *local_port,
    const uint8_t *remote_ip,
    const uint8_t *remote_port
);

void pa_tcp_connections(void *ctx, PaTcpCb cb) {
    if (!cb) {
        return;
    }
    int est = proc_listallpids(NULL, 0);
    if (est <= 0) {
        return;
    }
    int cap_pids = est + 64;
    pid_t *pids = (pid_t *)malloc((size_t)cap_pids * sizeof(pid_t));
    if (!pids) {
        return;
    }
    int count = proc_listallpids(pids, cap_pids * (int)sizeof(pid_t));
    if (count > cap_pids) {
        count = cap_pids;
    }

    int fd_buf_cap = 0;
    struct proc_fdinfo *fds = NULL;

    for (int i = 0; i < count; i++) {
        pid_t pid = pids[i];
        if (pid <= 0) {
            continue;
        }
        int needed = proc_pidinfo(pid, PROC_PIDLISTFDS, 0, NULL, 0);
        if (needed <= 0) {
            continue;
        }
        if (needed > fd_buf_cap) {
            int next_cap = needed + 64 * (int)PROC_PIDLISTFD_SIZE;
            struct proc_fdinfo *grown = (struct proc_fdinfo *)realloc(fds, (size_t)next_cap);
            if (!grown) {
                continue;
            }
            fds = grown;
            fd_buf_cap = next_cap;
        }
        int got = proc_pidinfo(pid, PROC_PIDLISTFDS, 0, fds, fd_buf_cap);
        if (got <= 0) {
            continue;
        }
        int nfds = got / (int)PROC_PIDLISTFD_SIZE;
        for (int j = 0; j < nfds; j++) {
            if (fds[j].proc_fdtype != PROX_FDTYPE_SOCKET) {
                continue;
            }
            struct socket_fdinfo si;
            int r = proc_pidfdinfo(pid, fds[j].proc_fd, PROC_PIDFDSOCKETINFO, &si, (int)sizeof(si));
            if (r != (int)sizeof(si)) {
                continue;
            }
            int fam = si.psi.soi_family;
            if ((fam != AF_INET && fam != AF_INET6) || si.psi.soi_kind != SOCKINFO_TCP) {
                continue;
            }
            if (si.psi.soi_proto.pri_tcp.tcpsi_state != TSI_S_ESTABLISHED) {
                continue;
            }
            uint16_t lp = (uint16_t)si.psi.soi_proto.pri_tcp.tcpsi_ini.insi_lport;
            uint16_t fp = (uint16_t)si.psi.soi_proto.pri_tcp.tcpsi_ini.insi_fport;
            if (fam == AF_INET) {
                const uint8_t *ip = (const uint8_t *)&si.psi.soi_proto.pri_tcp.tcpsi_ini.insi_faddr.ina_46.i46a_addr4;
                cb(ctx, (uint32_t)pid, 0, (const uint8_t *)&lp, ip, (const uint8_t *)&fp);
            } else {
                const uint8_t *ip = (const uint8_t *)&si.psi.soi_proto.pri_tcp.tcpsi_ini.insi_faddr.ina_6;
                cb(ctx, (uint32_t)pid, 1, (const uint8_t *)&lp, ip, (const uint8_t *)&fp);
            }
        }
    }
    free(fds);
    free(pids);
}

int32_t pa_list_screens(PaScreen *out, int32_t max_count) {
    if (!out || max_count <= 0) {
        return 0;
    }
    uint32_t active_cap = (uint32_t)max_count;
    CGDirectDisplayID *ids = (CGDirectDisplayID *)malloc((size_t)active_cap * sizeof(CGDirectDisplayID));
    if (!ids) {
        return 0;
    }
    uint32_t count = 0;
    CGError err = CGGetActiveDisplayList(active_cap, ids, &count);
    if (err != kCGErrorSuccess) {
        free(ids);
        return 0;
    }
    int32_t written = 0;
    for (uint32_t i = 0; i < count && written < max_count; i++) {
        CGDirectDisplayID did = ids[i];
        CGRect b = CGDisplayBounds(did);
        if (b.size.width <= 0 || b.size.height <= 0) {
            continue;
        }
        out[written].x = (int32_t)llround(b.origin.x);
        out[written].y = (int32_t)llround(b.origin.y);
        out[written].w = (int32_t)llround(b.size.width);
        out[written].h = (int32_t)llround(b.size.height);
        out[written].display_id = (uint32_t)did;
        out[written].primary = CGDisplayIsMain(did) ? 1 : 0;
        written++;
    }
    free(ids);
    return written;
}

void pa_set_activation_policy(uint8_t regular) {
    @autoreleasepool {
        if (!NSApp) {
            return;
        }
        [NSApp setActivationPolicy:regular ? NSApplicationActivationPolicyRegular : NSApplicationActivationPolicyAccessory];
        if (regular) {
            [NSApp activateIgnoringOtherApps:YES];
        }
    }
}

int32_t pa_window_number(void *ns_view) {
    if (!ns_view) {
        return 0;
    }
    @autoreleasepool {
        NSView *view = (__bridge NSView *)ns_view;
        NSWindow *win = [view window];
        return win ? (int32_t)[win windowNumber] : 0;
    }
}

int32_t pa_attach_wallpaper(void *ns_view, int32_t x, int32_t y, int32_t w, int32_t h) {
    if (!ns_view) {
        return 0;
    }
    @autoreleasepool {
        NSView *view = (__bridge NSView *)ns_view;
        NSWindow *win = [view window];
        if (!win) {
            return 0;
        }
        double mainH = CGDisplayBounds(CGMainDisplayID()).size.height;
        NSRect frame = NSMakeRect((CGFloat)x, mainH - (CGFloat)y - (CGFloat)h, (CGFloat)w, (CGFloat)h);
        if (NSApp) {
            [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        }
        [win setStyleMask:NSWindowStyleMaskBorderless];
        [win setHasShadow:NO];
        [win setOpaque:YES];
        [win setLevel:CGWindowLevelForKey(kCGDesktopWindowLevelKey)];
        [win setCollectionBehavior:NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorStationary | NSWindowCollectionBehaviorIgnoresCycle];
        [win setIgnoresMouseEvents:YES];
        [win setSharingType:NSWindowSharingReadOnly];
        [win setFrame:frame display:YES];
        [win orderFrontRegardless];
        return (int32_t)[win windowNumber];
    }
}

void pa_detach_wallpaper(void *ns_view) {
    if (!ns_view) {
        return;
    }
    @autoreleasepool {
        NSView *view = (__bridge NSView *)ns_view;
        NSWindow *win = [view window];
        if (win) {
            [win orderOut:nil];
        }
    }
}

static uint8_t rect_covers_screen(double wx, double wy, double ww, double wh, PaRect s) {
    if (s.w <= 0 || s.h <= 0 || ww <= 0 || wh <= 0) {
        return 0;
    }
    double x0 = wx > (double)s.x ? wx : (double)s.x;
    double y0 = wy > (double)s.y ? wy : (double)s.y;
    double x1 = (wx + ww) < (double)(s.x + s.w) ? (wx + ww) : (double)(s.x + s.w);
    double y1 = (wy + wh) < (double)(s.y + s.h) ? (wy + wh) : (double)(s.y + s.h);
    double iw = x1 - x0;
    double ih = y1 - y0;
    if (iw <= 0.0 || ih <= 0.0) {
        return 0;
    }
    return (iw * ih) >= 0.9 * (double)s.w * (double)s.h ? 1 : 0;
}

void pa_covered_screens(int32_t own_wid, const PaRect *screens, int32_t count, uint8_t *out_covered) {
    if (!screens || !out_covered || count <= 0) {
        return;
    }
    for (int32_t i = 0; i < count; i++) {
        out_covered[i] = 0;
    }
    @autoreleasepool {
        pid_t self_pid = getpid();
        CGWindowListOption opts = own_wid != 0 ? kCGWindowListOptionOnScreenAboveWindow : kCGWindowListOptionOnScreenOnly;
        CFArrayRef list = CGWindowListCopyWindowInfo(opts, (CGWindowID)own_wid);
        if (!list) {
            return;
        }
        CFIndex n = CFArrayGetCount(list);
        for (CFIndex i = 0; i < n; i++) {
            NSDictionary *w = (__bridge NSDictionary *)CFArrayGetValueAtIndex(list, i);
            int32_t wid = [w[(id)kCGWindowNumber] intValue];
            int32_t owner_pid = [w[(id)kCGWindowOwnerPID] intValue];
            if ((own_wid != 0 && wid == own_wid) || owner_pid == (int32_t)self_pid) {
                continue;
            }
            double alpha = [w[(id)kCGWindowAlpha] doubleValue];
            if (alpha <= 0.01) {
                continue;
            }
            int layer = [w[(id)kCGWindowLayer] intValue];
            if (layer < 0 || layer >= 20) {
                continue;
            }
            NSString *owner = w[(id)kCGWindowOwnerName] ?: @"";
            if ([owner isEqualToString:@"Dock"] ||
                [owner isEqualToString:@"Window Server"] ||
                [owner isEqualToString:@"WindowManager"] ||
                [owner isEqualToString:@"loginwindow"] ||
                [owner isEqualToString:@"Control Center"] ||
                [owner isEqualToString:@"SystemUIServer"]) {
                continue;
            }
            NSDictionary *b = w[(id)kCGWindowBounds];
            double wx = [b[@"X"] doubleValue];
            double wy = [b[@"Y"] doubleValue];
            double ww = [b[@"Width"] doubleValue];
            double wh = [b[@"Height"] doubleValue];
            for (int32_t s = 0; s < count; s++) {
                if (!out_covered[s] && rect_covers_screen(wx, wy, ww, wh, screens[s])) {
                    out_covered[s] = 1;
                }
            }
        }
        CFRelease(list);
    }
}

typedef struct {
    CGRect rect;
    uint8_t ours; // one of the aquarium's own desktop windows
} PaWindow;

typedef struct {
    int64_t updated_ns;
    int32_t own_wid;
    PaWindow *windows; // front to back
    int32_t count;
    int32_t cap;
    uint8_t prev_down;
} PaWindowCache;

static void pa_refresh_occluders(PaWindowCache *cache, int32_t own_wid, int64_t now_ns) {
    cache->updated_ns = now_ns;
    cache->own_wid = own_wid;
    cache->count = 0;
    pid_t self_pid = getpid();
    CGWindowListOption opts = own_wid != 0 ? kCGWindowListOptionOnScreenAboveWindow : kCGWindowListOptionOnScreenOnly;
    CFArrayRef list = CGWindowListCopyWindowInfo(opts, (CGWindowID)own_wid);
    if (!list) {
        return;
    }
    CFIndex n = CFArrayGetCount(list);
    for (CFIndex i = 0; i < n; i++) {
        NSDictionary *w = (__bridge NSDictionary *)CFArrayGetValueAtIndex(list, i);
        int32_t wid = [w[(id)kCGWindowNumber] intValue];
        int32_t owner_pid = [w[(id)kCGWindowOwnerPID] intValue];
        if (own_wid != 0 && wid == own_wid) {
            break;
        }
        double alpha = [w[(id)kCGWindowAlpha] doubleValue];
        if (alpha <= 0.01) {
            continue;
        }
        NSDictionary *b = w[(id)kCGWindowBounds];
        CGRect r = CGRectMake(
            [b[@"X"] doubleValue],
            [b[@"Y"] doubleValue],
            [b[@"Width"] doubleValue],
            [b[@"Height"] doubleValue]
        );
        int layer = [w[(id)kCGWindowLayer] intValue];
        // Only our desktop windows are the aquarium. The menu of the menu bar icon is ours too, but
        // it lies over the desktop like any other window: a click on an item must not feed the fish.
        uint8_t ours = owner_pid == (int32_t)self_pid && layer < 0;
        NSString *owner = w[(id)kCGWindowOwnerName] ?: @"";
        if (layer < 0) {
            // Desktop icons (Finder) and WindowManager backdrop do not block desktop clicks;
            // Notification Center widgets still intercept clicks within their bounds.
            if ([owner isEqualToString:@"Finder"] ||
                [owner isEqualToString:@"Window Server"] ||
                [owner isEqualToString:@"WindowManager"] ||
                [owner isEqualToString:@"loginwindow"]) {
                continue;
            }
        }
        if ([owner isEqualToString:@"Dock"] && r.size.width > 500.0 && r.size.height > 500.0) {
            continue;
        }
        if (cache->count >= cache->cap) {
            int32_t next_cap = cache->cap > 0 ? cache->cap * 2 : 64;
            PaWindow *grown = (PaWindow *)realloc(cache->windows, (size_t)next_cap * sizeof(PaWindow));
            if (!grown) {
                break;
            }
            cache->windows = grown;
            cache->cap = next_cap;
        }
        cache->windows[cache->count].rect = r;
        cache->windows[cache->count].ours = ours;
        cache->count++;
    }
    CFRelease(list);
}

static uint8_t pa_point_visible_on_desktop(CGPoint gpt, int32_t own_wid) {
    // Cache WindowServer occlusion bounds for 120 ms (always refreshing on click press)
    // so cursor tracking stays smooth at 30 FPS without 30 XPC window-list copies/sec.
    static PaWindowCache cache = {0};
    uint8_t down =
        CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonLeft) ||
        CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonCenter);
    int64_t now_ns = pa_qpc_ns();
    if (cache.updated_ns == 0 ||
        cache.own_wid != own_wid ||
        (down && !cache.prev_down) ||
        (now_ns - cache.updated_ns) >= 120000000LL) {
        pa_refresh_occluders(&cache, own_wid, now_ns);
    }
    cache.prev_down = down ? 1 : 0;

    // The frontmost window under the cursor decides. When it is one of ours the desktop is in the
    // open there; whatever comes after it in the list (the system wallpaper, for one) is below us.
    for (int32_t i = 0; i < cache.count; i++) {
        if (CGRectContainsPoint(cache.windows[i].rect, gpt)) {
            return cache.windows[i].ours;
        }
    }
    return 1;
}

uint8_t pa_cursor_on_desktop(void *ns_view, int32_t own_wid, double *out_px_x, double *out_px_y) {
    if (!ns_view || !out_px_x || !out_px_y) {
        return 0;
    }
    @autoreleasepool {
        NSView *view = (__bridge NSView *)ns_view;
        NSWindow *win = [view window];
        if (!win) {
            return 0;
        }
        CGEventRef ev = CGEventCreate(NULL);
        if (!ev) {
            return 0;
        }
        CGPoint gpt = CGEventGetLocation(ev);
        CFRelease(ev);

        double mainH = CGDisplayBounds(CGMainDisplayID()).size.height;
        NSRect frame = [win frame];
        double cgWinX = frame.origin.x;
        double cgWinY = mainH - (frame.origin.y + frame.size.height);
        if (gpt.x < cgWinX || gpt.y < cgWinY || gpt.x >= cgWinX + frame.size.width || gpt.y >= cgWinY + frame.size.height) {
            return 0;
        }
        if (!pa_point_visible_on_desktop(gpt, own_wid)) {
            return 0;
        }
        double scale = [win backingScaleFactor];
        if (scale <= 0.0) {
            scale = 1.0;
        }
        *out_px_x = (gpt.x - cgWinX) * scale;
        *out_px_y = (gpt.y - cgWinY) * scale;
        return 1;
    }
}

uint8_t pa_cursor_on_desktop_span(const PaRect *parts, int32_t count, PaRect span_rect, double scale, double *out_px_x, double *out_px_y) {
    if (!parts || count <= 0 || !out_px_x || !out_px_y || scale <= 0.0) {
        return 0;
    }
    @autoreleasepool {
        CGEventRef ev = CGEventCreate(NULL);
        if (!ev) {
            return 0;
        }
        CGPoint gpt = CGEventGetLocation(ev);
        CFRelease(ev);

        uint8_t inside = 0;
        for (int32_t i = 0; i < count; i++) {
            PaRect p = parts[i];
            if (gpt.x >= (double)p.x && gpt.y >= (double)p.y && gpt.x < (double)(p.x + p.w) && gpt.y < (double)(p.y + p.h)) {
                inside = 1;
                break;
            }
        }
        if (!inside || !pa_point_visible_on_desktop(gpt, 0)) {
            return 0;
        }
        *out_px_x = (gpt.x - (double)span_rect.x) * scale;
        *out_px_y = (gpt.y - (double)span_rect.y) * scale;
        return 1;
    }
}

void pa_mouse_buttons(uint8_t *out_left, uint8_t *out_middle, uint8_t *out_option) {
    if (out_left) {
        *out_left = CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonLeft) ? 1 : 0;
    }
    if (out_middle) {
        *out_middle = CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonCenter) ? 1 : 0;
    }
    if (out_option) {
        CGEventFlags f = CGEventSourceFlagsState(kCGEventSourceStateCombinedSessionState);
        *out_option = (f & kCGEventFlagMaskAlternate) != 0 ? 1 : 0;
    }
}

uint8_t pa_vsync_timing(double *out_hz, int64_t *out_period_ns) {
    CVDisplayLinkRef dl = NULL;
    if (CVDisplayLinkCreateWithCGDisplay(CGMainDisplayID(), &dl) != kCVReturnSuccess || !dl) {
        if (CVDisplayLinkCreateWithActiveCGDisplays(&dl) != kCVReturnSuccess || !dl) {
            return 0;
        }
    }
    CVTime t = CVDisplayLinkGetNominalOutputVideoRefreshPeriod(dl);
    CVDisplayLinkRelease(dl);
    if ((t.flags & kCVTimeIsIndefinite) != 0 || t.timeValue <= 0 || t.timeScale <= 0) {
        return 0;
    }
    double hz = (double)t.timeScale / (double)t.timeValue;
    if (hz < 20.0 || hz > 1000.0) {
        return 0;
    }
    if (out_hz) {
        *out_hz = hz;
    }
    if (out_period_ns) {
        *out_period_ns = (int64_t)llround(1000000000.0 / hz);
    }
    return 1;
}

typedef void (*PaVsyncCb)(void *ctx, int64_t vblank_ns, int64_t period_ns, double hz);

typedef struct {
    CVDisplayLinkRef dl;
    PaVsyncCb cb;
    void *ctx;
    uint8_t running;
} PaDisplayLink;

static CVReturn pa_dl_output(
    CVDisplayLinkRef displayLink,
    const CVTimeStamp *inNow,
    const CVTimeStamp *inOutputTime,
    CVOptionFlags flagsIn,
    CVOptionFlags *flagsOut,
    void *ctx
) {
    (void)flagsIn;
    (void)flagsOut;
    (void)inOutputTime;
    PaDisplayLink *st = (PaDisplayLink *)ctx;
    if (!st || !st->cb) {
        return kCVReturnSuccess;
    }
    double hz = 60.0;
    int64_t period_ns = 16666667;
    CVTime nom = CVDisplayLinkGetNominalOutputVideoRefreshPeriod(displayLink);
    if ((nom.flags & kCVTimeIsIndefinite) == 0 && nom.timeValue > 0 && nom.timeScale > 0) {
        hz = (double)nom.timeScale / (double)nom.timeValue;
        period_ns = (int64_t)llround(1000000000.0 / hz);
    }
    int64_t vblank_ns = inNow ? host_time_to_ns(inNow->hostTime) : pa_qpc_ns();
    st->cb(st->ctx, vblank_ns, period_ns, hz);
    return kCVReturnSuccess;
}

void *pa_display_link_create(PaVsyncCb cb, void *ctx) {
    CVDisplayLinkRef dl = NULL;
    if (CVDisplayLinkCreateWithCGDisplay(CGMainDisplayID(), &dl) != kCVReturnSuccess || !dl) {
        if (CVDisplayLinkCreateWithActiveCGDisplays(&dl) != kCVReturnSuccess || !dl) {
            return NULL;
        }
    }
    PaDisplayLink *st = (PaDisplayLink *)calloc(1, sizeof(PaDisplayLink));
    if (!st) {
        CVDisplayLinkRelease(dl);
        return NULL;
    }
    st->dl = dl;
    st->cb = cb;
    st->ctx = ctx;
    st->running = 0;
    if (CVDisplayLinkSetOutputCallback(dl, pa_dl_output, st) != kCVReturnSuccess) {
        CVDisplayLinkRelease(dl);
        free(st);
        return NULL;
    }
    return st;
}

void pa_display_link_set_running(void *ptr, uint8_t running) {
    PaDisplayLink *st = (PaDisplayLink *)ptr;
    if (!st || !st->dl) {
        return;
    }
    if (running && !st->running) {
        if (CVDisplayLinkStart(st->dl) == kCVReturnSuccess) {
            st->running = 1;
        }
    } else if (!running && st->running) {
        CVDisplayLinkStop(st->dl);
        st->running = 0;
    }
}

void pa_display_link_destroy(void *ptr) {
    PaDisplayLink *st = (PaDisplayLink *)ptr;
    if (!st) {
        return;
    }
    if (st->dl) {
        CVDisplayLinkStop(st->dl);
        CVDisplayLinkRelease(st->dl);
    }
    free(st);
}

// ---------------------------------------------------------------------------
// Menu bar icon (NSStatusBar + NSMenu)
// ---------------------------------------------------------------------------

typedef void (*PaTrayFillCb)(void *ctx, void *menu_builder);
typedef void (*PaTrayCmdCb)(void *ctx, int32_t item_id);
typedef void (*PaTrayDisplayCb)(void *ctx);

@interface PaTrayController : NSObject <NSMenuDelegate>
@property (nonatomic, strong) NSStatusItem *statusItem;
@property (nonatomic, strong) NSMenu *menu;
@property (nonatomic, assign) void *ctx;
@property (nonatomic, assign) PaTrayFillCb fillCb;
@property (nonatomic, assign) PaTrayCmdCb cmdCb;
@property (nonatomic, assign) PaTrayDisplayCb displayCb;
@end

typedef struct {
    __unsafe_unretained NSMenu *root;
    __unsafe_unretained PaTrayController *ctrl;
} PaMenuBuilder;

@implementation PaTrayController

- (void)menuNeedsUpdate:(NSMenu *)menu {
    [menu removeAllItems];
    if (self.fillCb && self.ctx) {
        PaMenuBuilder builder = { menu, self };
        self.fillCb(self.ctx, &builder);
    }
}

- (void)onMenuItem:(NSMenuItem *)sender {
    if (self.cmdCb && self.ctx) {
        self.cmdCb(self.ctx, (int32_t)sender.tag);
    }
}

- (void)onScreenParamsChanged:(NSNotification *)note {
    (void)note;
    if (self.displayCb && self.ctx) {
        self.displayCb(self.ctx);
    }
}

@end

void *pa_menu_add_submenu(void *builder_ptr, const char *title) {
    PaMenuBuilder *b = (PaMenuBuilder *)builder_ptr;
    if (!b || !title) {
        return NULL;
    }
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:[NSString stringWithUTF8String:title] action:nil keyEquivalent:@""];
    NSMenu *sub = [[NSMenu alloc] initWithTitle:[NSString stringWithUTF8String:title]];
    [item setSubmenu:sub];
    [b->root addItem:item];
    return (__bridge void *)sub;
}

void pa_menu_add_item(void *builder_ptr, void *submenu_ptr, const char *title, int32_t tag, uint8_t checked) {
    PaMenuBuilder *b = (PaMenuBuilder *)builder_ptr;
    if (!b || !title) {
        return;
    }
    NSMenu *target_menu = submenu_ptr ? (__bridge NSMenu *)submenu_ptr : b->root;
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:[NSString stringWithUTF8String:title]
                                                  action:@selector(onMenuItem:)
                                           keyEquivalent:@""];
    [item setTarget:b->ctrl];
    [item setTag:(NSInteger)tag];
    [item setState:checked ? NSControlStateValueOn : NSControlStateValueOff];
    [target_menu addItem:item];
}

void pa_menu_add_sep(void *builder_ptr) {
    PaMenuBuilder *b = (PaMenuBuilder *)builder_ptr;
    if (!b) {
        return;
    }
    [b->root addItem:[NSMenuItem separatorItem]];
}

void *pa_tray_create(
    const uint8_t *icon_rgba,
    int32_t icon_size,
    void *ctx,
    PaTrayFillCb fill_cb,
    PaTrayCmdCb cmd_cb,
    PaTrayDisplayCb display_cb
) {
    @autoreleasepool {
        if (!NSApp) {
            return NULL;
        }
        PaTrayController *ctrl = [[PaTrayController alloc] init];
        ctrl.ctx = ctx;
        ctrl.fillCb = fill_cb;
        ctrl.cmdCb = cmd_cb;
        ctrl.displayCb = display_cb;

        NSStatusItem *item = [[NSStatusBar systemStatusBar] statusItemWithLength:NSSquareStatusItemLength];
        if (!item) {
            return NULL;
        }
        if (icon_rgba && icon_size > 0) {
            NSBitmapImageRep *rep = [[NSBitmapImageRep alloc]
                initWithBitmapDataPlanes:NULL
                              pixelsWide:icon_size
                              pixelsHigh:icon_size
                           bitsPerSample:8
                         samplesPerPixel:4
                                hasAlpha:YES
                                isPlanar:NO
                          colorSpaceName:NSCalibratedRGBColorSpace
                            bitmapFormat:0
                             bytesPerRow:icon_size * 4
                            bitsPerPixel:32];
            uint8_t *dst = [rep bitmapData];
            if (dst) {
                int32_t pixels = icon_size * icon_size;
                for (int32_t i = 0; i < pixels; i++) {
                    uint8_t r = icon_rgba[i * 4 + 0];
                    uint8_t g = icon_rgba[i * 4 + 1];
                    uint8_t b = icon_rgba[i * 4 + 2];
                    uint8_t a = icon_rgba[i * 4 + 3];
                    dst[i * 4 + 0] = (uint8_t)(((uint16_t)r * a + 127) / 255);
                    dst[i * 4 + 1] = (uint8_t)(((uint16_t)g * a + 127) / 255);
                    dst[i * 4 + 2] = (uint8_t)(((uint16_t)b * a + 127) / 255);
                    dst[i * 4 + 3] = a;
                }
                NSImage *img = [[NSImage alloc] initWithSize:NSMakeSize(18.0, 18.0)];
                [img addRepresentation:rep];
                [img setTemplate:NO];
                item.button.image = img;
            }
        }
        item.button.toolTip = @"PC Aquarium";

        NSMenu *menu = [[NSMenu alloc] initWithTitle:@"PC Aquarium"];
        menu.delegate = ctrl;
        item.menu = menu;

        ctrl.statusItem = item;
        ctrl.menu = menu;

        [[NSNotificationCenter defaultCenter] addObserver:ctrl
                                                 selector:@selector(onScreenParamsChanged:)
                                                     name:NSApplicationDidChangeScreenParametersNotification
                                                   object:nil];

        return (void *)CFBridgingRetain(ctrl);
    }
}

void pa_tray_destroy(void *ptr) {
    if (!ptr) {
        return;
    }
    @autoreleasepool {
        PaTrayController *ctrl = CFBridgingRelease(ptr);
        [[NSNotificationCenter defaultCenter] removeObserver:ctrl];
        ctrl.ctx = NULL;
        ctrl.fillCb = NULL;
        ctrl.cmdCb = NULL;
        ctrl.displayCb = NULL;
        ctrl.menu.delegate = nil;
        if (ctrl.statusItem) {
            [[NSStatusBar systemStatusBar] removeStatusItem:ctrl.statusItem];
            ctrl.statusItem = nil;
        }
    }
}

void pa_message_box(const char *text, uint8_t is_error) {
    if (!text) {
        return;
    }
    @autoreleasepool {
        if (![NSThread isMainThread]) {
            return;
        }
        [NSApplication sharedApplication];
        NSAlert *alert = [[NSAlert alloc] init];
        [alert setMessageText:@"PC Aquarium"];
        [alert setInformativeText:[NSString stringWithUTF8String:text]];
        [alert setAlertStyle:is_error ? NSAlertStyleCritical : NSAlertStyleInformational];
        [alert runModal];
    }
}
