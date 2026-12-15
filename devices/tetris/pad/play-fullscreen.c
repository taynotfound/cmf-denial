/*
 * play-fullscreen.so: preloaded into labwc by tetris-play, it asks Denial to show labwc's window full screen.
 *
 * Denial draws a phone window below a status-bar strip and maps its touches through that strip. labwc's window
 * (wlroots' Wayland backend) is drawn without the strip while its touches still go through it, so every touch
 * landed 84 px (the status bar) above the finger. A full-screen window has no strip, and a game wants the whole
 * screen anyway. wlroots has no call for this, so the toplevel asks for it the moment wlroots creates it.
 *
 * Closing that window only takes labwc's output away: labwc and Steam would go on unseen, and the next tetris-play
 * would hand its arguments to that Steam. So closing it shuts Steam down, and labwc's autostart ends labwc after it.
 *
 * labwc has cap_sys_nice, so glibc ignores LD_PRELOAD for it: tetris-play starts it through ld.so --preload, which
 * also keeps the library out of the programs labwc starts.
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdlib.h>
#include <string.h>
#include <wayland-client-core.h>

#define XDG_TOPLEVEL_SET_FULLSCREEN 11

/* xdg_toplevel events: configure, close, configure_bounds (version 4), wm_capabilities (version 5). */
static void (*toplevel_events[4])(void);
static void (*wlroots_close)(void *, struct wl_proxy *);

static void close_toplevel(void *data, struct wl_proxy *toplevel)
{
    int started = system("/usr/bin/steam -shutdown >/dev/null 2>&1 &");
    (void)started;
    wlroots_close(data, toplevel);
}

int wl_proxy_add_listener(struct wl_proxy *proxy, void (**implementation)(void), void *data)
{
    static int (*real)(struct wl_proxy *, void (**)(void), void *);
    if (!real)
        real = (int (*)(struct wl_proxy *, void (**)(void), void *))dlsym(RTLD_NEXT, "wl_proxy_add_listener");
    if (strcmp(wl_proxy_get_class(proxy), "xdg_toplevel") != 0)
        return real(proxy, implementation, data);
    /* wlroots makes one toplevel, its output; it listens for as many events as the version it bound. */
    unsigned version = wl_proxy_get_version(proxy), events = version >= 5 ? 4 : version >= 4 ? 3 : 2;
    memcpy(toplevel_events, implementation, events * sizeof(*toplevel_events));
    wlroots_close = (void (*)(void *, struct wl_proxy *))toplevel_events[1];
    toplevel_events[1] = (void (*)(void))close_toplevel;
    int ret = real(proxy, toplevel_events, data);
    /* wlroots adds the toplevel's listener before its first commit, so the first configure is already full screen. */
    if (ret == 0)
        wl_proxy_marshal_flags(proxy, XDG_TOPLEVEL_SET_FULLSCREEN, NULL, version, 0, NULL);
    return ret;
}
