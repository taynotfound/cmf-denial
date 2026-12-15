/*
 * tetris-pad: an on-screen game controller for Steam games on Denial on the CMF Phone 1.
 *
 * Games from Steam run on Xwayland, and Denial's phone shell draws no layer-shell surface but its
 * own, so the controller is an X11 window over the X screen: override-redirect, kept on top,
 * transparent, and with an input shape that is only its controls, so touches anywhere else reach
 * the game. Two sticks, a d-pad, A B X Y, bumpers, triggers, Back and Start feed a uinput gamepad
 * with the Xbox 360 pad's buttons, axes and USB ids, which Steam and SDL map without setup. The
 * round button at the top hides the controls down to itself and shows them again. Landscape gets
 * the whole screen, portrait the bottom strip. Drawn with cairo, only when something changes.
 * Size, opacity and the d-pad's place and diagonals come from Denial's Settings (Plugins → Game
 * controller, tetris_pad_settings.dart), read at start from deniald's control socket: deniald
 * 0.7.3 stops writing its settings file after an outside edit, so the file can be stale.
 */
#define _GNU_SOURCE
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/extensions/XInput2.h>
#include <X11/extensions/Xfixes.h>
#include <X11/extensions/shape.h>
#include <cairo-xlib.h>
#include <cairo.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/uinput.h>
#include <math.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/un.h>
#include <unistd.h>

enum kind { BUTTON, TRIGGER, STICK, DPAD, TOGGLE };
enum anchor { LEFT, RIGHT, CENTER };

struct control {
	enum kind kind;
	const char *label;
	int code, code2;     /* key, or the two axes of a stick or d-pad */
	enum anchor anchor;
	double x, y, r;      /* in units of the control area's height, x from the anchor */
	double px, py;       /* the same in portrait, where the area is narrower: the d-pad and right stick go below, clear of the home gesture */
	double cx, cy, cr;   /* laid out, in surface coordinates */
	int touch;           /* the touch holding it, or -1 */
	double vx, vy;       /* stick: -1..1; d-pad: -1, 0 or 1 */
};

static struct control controls[] = {
	/*                                              landscape           portrait  */
	{ STICK, "", ABS_X, ABS_Y, LEFT,                0.30, 0.55, 0.19,   0.30, 0.45 },
	{ DPAD, "", ABS_HAT0X, ABS_HAT0Y, LEFT,         0.72, 0.82, 0.14,   0.30, 0.80 },
	{ STICK, "", ABS_RX, ABS_RY, RIGHT,             0.72, 0.82, 0.14,   0.30, 0.80 },
	{ BUTTON, "A", BTN_A, 0, RIGHT,                 0.30, 0.70, 0.075,  0.30, 0.60 },
	{ BUTTON, "B", BTN_B, 0, RIGHT,                 0.15, 0.55, 0.075,  0.15, 0.45 },
	{ BUTTON, "X", BTN_X, 0, RIGHT,                 0.45, 0.55, 0.075,  0.45, 0.45 },
	{ BUTTON, "Y", BTN_Y, 0, RIGHT,                 0.30, 0.40, 0.075,  0.30, 0.30 },
	{ TRIGGER, "LT", ABS_Z, 0, LEFT,                0.12, 0.13, 0.08,   0.12, 0.13 },
	{ BUTTON, "LB", BTN_TL, 0, LEFT,                0.33, 0.13, 0.08,   0.33, 0.13 },
	{ BUTTON, "RB", BTN_TR, 0, RIGHT,               0.33, 0.13, 0.08,   0.33, 0.13 },
	{ TRIGGER, "RT", ABS_RZ, 0, RIGHT,              0.12, 0.13, 0.08,   0.12, 0.13 },
	{ BUTTON, "Back", BTN_SELECT, 0, CENTER,        -0.17, 0.13, 0.06,  -0.17, 0.13 },
	{ BUTTON, "Start", BTN_START, 0, CENTER,        0.17, 0.13, 0.06,   0.17, 0.13 },
	{ TOGGLE, "", 0, 0, CENTER,                     0.0, 0.13, 0.05,    0.0, 0.13 },
};
#define N_CONTROLS (sizeof(controls) / sizeof(controls[0]))

/* Options: Denial keeps them in its settings document under "plugins", by id. */
static double opt_size = 1.0, opt_opacity = 1.0;
static int opt_dpad_on_top, opt_diagonals = 1;

/* The value after id in the document, or NULL. The ids are unique, so a search finds them, in
 * the file and in the socket's answer, which carries the document as an escaped string. */
static const char *setting(const char *doc, const char *id)
{
	const char *p = strstr(doc, id);
	if (!p)
		return NULL;
	p += strlen(id);
	while (*p && strchr("\\\" \t\n:", *p))
		p++;
	return p;
}

/* The live settings document from deniald (settings.document.get), or NULL. */
static char *ask_deniald(void)
{
	struct sockaddr_un addr = { .sun_family = AF_UNIX };
	const char *sock = getenv("DENIAL_SOCKET"), *run = getenv("XDG_RUNTIME_DIR");
	if (sock)
		snprintf(addr.sun_path, sizeof(addr.sun_path), "%s", sock);
	else if (run)
		snprintf(addr.sun_path, sizeof(addr.sun_path), "%s/denial/control.sock", run);
	else
		return NULL;
	int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
	if (fd < 0)
		return NULL;
	struct timeval wait = { .tv_sec = 2 };
	setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &wait, sizeof(wait));
	static const char ask[] = "{\"version\":1,\"id\":1,\"method\":\"settings.document.get\"}\n";
	char *answer = NULL;
	size_t len = 0;
	if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) == 0 &&
	    write(fd, ask, sizeof(ask) - 1) == (ssize_t)(sizeof(ask) - 1)) {
		for (;;) {
			char *more = realloc(answer, len + 65537);
			if (!more)
				break;
			answer = more;
			ssize_t n = read(fd, answer + len, 65536);
			if (n <= 0)
				break;
			len += n;
			answer[len] = 0;
			if (answer[len - 1] == '\n')
				break;
		}
	}
	close(fd);
	if (answer && (!len || !strstr(answer, "\"ok\":true"))) {
		free(answer);
		answer = NULL;
	}
	return answer;
}

static double percent(const char *v, double lo, double hi, double fallback)
{
	char *end;
	double x = v ? strtod(v, &end) : 0;
	return v && end != v && x >= lo && x <= hi ? x / 100 : fallback;
}

static void read_settings(void)
{
	char *doc = ask_deniald();
	if (!doc) {
		char path[512];
		const char *home = getenv("HOME");
		snprintf(path, sizeof(path), "%s/.config/denial/settings.json", home ? home : "");
		FILE *f = fopen(path, "r");
		size_t n = 0;
		if (f && getdelim(&doc, &n, '\0', f) <= 0) {
			free(doc);
			doc = NULL;
		}
		if (f)
			fclose(f);
	}
	if (doc) {
		const char *v;
		opt_size = percent(setting(doc, "tetris_pad.size"), 70, 130, 1.0);
		opt_opacity = percent(setting(doc, "tetris_pad.opacity"), 30, 100, 1.0);
		if ((v = setting(doc, "tetris_pad.dpadOnTop")))
			opt_dpad_on_top = strncmp(v, "true", 4) == 0;
		if ((v = setting(doc, "tetris_pad.diagonals")))
			opt_diagonals = strncmp(v, "false", 5) != 0;
	}
	free(doc);
	if (opt_dpad_on_top) {
		/* The d-pad and the left stick trade places; each keeps its size. */
		struct control *stick = &controls[0], *dpad = &controls[1];
		double t[4] = { stick->x, stick->y, stick->px, stick->py };
		stick->x = dpad->x, stick->y = dpad->y, stick->px = dpad->px, stick->py = dpad->py;
		dpad->x = t[0], dpad->y = t[1], dpad->px = t[2], dpad->py = t[3];
	}
}

static Display *dpy;
static Window win;
static cairo_surface_t *target;
static int width, height, dirty = 1, hidden;
static int uinput = -1, pending_events;

static void die(const char *what)
{
	fprintf(stderr, "tetris-pad: %s: %s\n", what, strerror(errno));
	exit(1);
}

/* uinput */

static void emit(int type, int code, int value)
{
	struct input_event ev = { .type = type, .code = code, .value = value };
	if (write(uinput, &ev, sizeof(ev)) != sizeof(ev))
		fprintf(stderr, "tetris-pad: write: %s\n", strerror(errno));
	pending_events = 1;
}

static void abs_axis(int code, int min, int max, int fuzz, int flat)
{
	struct uinput_abs_setup a = { .code = code,
		.absinfo = { .minimum = min, .maximum = max, .fuzz = fuzz, .flat = flat } };
	if (ioctl(uinput, UI_SET_ABSBIT, code) < 0 || ioctl(uinput, UI_ABS_SETUP, &a) < 0)
		die("uinput axis");
}

static void open_gamepad(void)
{
	static const int keys[] = { BTN_A, BTN_B, BTN_X, BTN_Y, BTN_TL, BTN_TR, BTN_SELECT,
				    BTN_START, BTN_MODE, BTN_THUMBL, BTN_THUMBR };
	uinput = open("/dev/uinput", O_WRONLY | O_NONBLOCK | O_CLOEXEC);
	if (uinput < 0)
		die("/dev/uinput");
	if (ioctl(uinput, UI_SET_EVBIT, EV_KEY) < 0 || ioctl(uinput, UI_SET_EVBIT, EV_ABS) < 0 ||
	    ioctl(uinput, UI_SET_EVBIT, EV_SYN) < 0)
		die("uinput events");
	for (size_t i = 0; i < sizeof(keys) / sizeof(keys[0]); i++)
		if (ioctl(uinput, UI_SET_KEYBIT, keys[i]) < 0)
			die("uinput key");
	abs_axis(ABS_X, -32768, 32767, 16, 128);
	abs_axis(ABS_Y, -32768, 32767, 16, 128);
	abs_axis(ABS_RX, -32768, 32767, 16, 128);
	abs_axis(ABS_RY, -32768, 32767, 16, 128);
	abs_axis(ABS_Z, 0, 255, 0, 0);
	abs_axis(ABS_RZ, 0, 255, 0, 0);
	abs_axis(ABS_HAT0X, -1, 1, 0, 0);
	abs_axis(ABS_HAT0Y, -1, 1, 0, 0);
	/* The Xbox 360 pad's USB ids: SDL and Steam know its layout. */
	struct uinput_setup setup = { .id = { BUS_USB, 0x045e, 0x028e, 0x0114 } };
	snprintf(setup.name, sizeof(setup.name), "Xbox 360 Controller (tetris-pad)");
	if (ioctl(uinput, UI_DEV_SETUP, &setup) < 0 || ioctl(uinput, UI_DEV_CREATE) < 0)
		die("uinput create");
}

static void send_control(struct control *c)
{
	int down = c->touch >= 0;
	switch (c->kind) {
	case BUTTON:
		emit(EV_KEY, c->code, down);
		break;
	case TRIGGER:
		emit(EV_ABS, c->code, down ? 255 : 0);
		break;
	case STICK:
		emit(EV_ABS, c->code, (int)lround(c->vx * 32767));
		emit(EV_ABS, c->code2, (int)lround(c->vy * 32767));
		break;
	case DPAD:
		emit(EV_ABS, c->code, (int)c->vx);
		emit(EV_ABS, c->code2, (int)c->vy);
		break;
	case TOGGLE:
		break;
	}
}

/* Layout and touch */

static void layout(void)
{
	/* The control area: the whole surface in landscape, a strip at the bottom in portrait. */
	double area_h = width > height ? height : width / 1.5;
	double top = height - area_h;
	for (size_t i = 0; i < N_CONTROLS; i++) {
		struct control *c = &controls[i];
		double ux = width > height ? c->x : c->px, uy = width > height ? c->y : c->py;
		double x = c->anchor == LEFT ? ux * area_h
			 : c->anchor == RIGHT ? width - ux * area_h
			 : width / 2.0 + ux * area_h;
		c->cx = x;
		c->cy = top + uy * area_h;
		c->cr = c->r * area_h * opt_size;
	}
}

static int visible(const struct control *c)
{
	return !hidden || c->kind == TOGGLE;
}

static void set_stick(struct control *c, double x, double y)
{
	double dx = (x - c->cx) / c->cr, dy = (y - c->cy) / c->cr, len = hypot(dx, dy);
	if (len > 1) {
		dx /= len;
		dy /= len;
	}
	if (c->kind == DPAD) {
		/* Eight directions; the middle third of the pad is neutral. */
		double a = atan2(dy, dx);
		int on = len > 0.33;
		/* Without diagonals, the axis the finger is further along. */
		int across = opt_diagonals ? fabs(cos(a)) > 0.38 : fabs(cos(a)) >= fabs(sin(a));
		int along = opt_diagonals ? fabs(sin(a)) > 0.38 : !across;
		dx = on && across ? (cos(a) > 0 ? 1 : -1) : 0;
		dy = on && along ? (sin(a) > 0 ? 1 : -1) : 0;
	}
	if (dx != c->vx || dy != c->vy) {
		c->vx = dx;
		c->vy = dy;
		send_control(c);
		dirty = 1;
	}
}

/* A finger (an XI2 touch id) or the mouse (id -1) on the controls. */
static void press(int id, double x, double y)
{
	for (size_t i = 0; i < N_CONTROLS; i++) {
		struct control *c = &controls[i];
		double grab = c->kind == STICK || c->kind == DPAD ? 1.3 : 1.25;
		if (!visible(c) || c->touch >= 0 || hypot(x - c->cx, y - c->cy) > c->cr * grab)
			continue;
		if (c->kind == TOGGLE) {
			hidden = !hidden;
			dirty = 1;
			return;
		}
		c->touch = id;
		if (c->kind == STICK || c->kind == DPAD)
			set_stick(c, x, y);
		else
			send_control(c);
		dirty = 1;
		return;
	}
}

static void move(int id, double x, double y)
{
	for (size_t i = 0; i < N_CONTROLS; i++) {
		struct control *c = &controls[i];
		if (c->touch == id && (c->kind == STICK || c->kind == DPAD))
			set_stick(c, x, y);
	}
}

static void lift(int id)
{
	for (size_t i = 0; i < N_CONTROLS; i++) {
		struct control *c = &controls[i];
		if (c->touch != id)
			continue;
		c->touch = -1;
		c->vx = c->vy = 0;
		send_control(c);
		dirty = 1;
	}
}

static void sync_events(void)
{
	if (pending_events) {
		emit(EV_SYN, SYN_REPORT, 0);
		pending_events = 0;
	}
}

static void release_all(void)
{
	for (size_t i = 0; i < N_CONTROLS; i++)
		if (controls[i].touch >= 0)
			lift(controls[i].touch);
	sync_events();
}

/* Drawing */

static void circle(cairo_t *cr, const struct control *c, int lit)
{
	cairo_new_path(cr); /* no line from the last label or arm */
	cairo_arc(cr, c->cx, c->cy, c->cr, 0, 2 * M_PI);
	if (lit)
		cairo_set_source_rgba(cr, 1.0, 0.42, 0.0, 0.75); /* the accent orange */
	else
		cairo_set_source_rgba(cr, 0.05, 0.05, 0.06, 0.35);
	cairo_fill_preserve(cr);
	cairo_set_source_rgba(cr, 1, 1, 1, lit ? 0.9 : 0.45);
	cairo_set_line_width(cr, 2.0);
	cairo_stroke(cr);
}

static void label(cairo_t *cr, const struct control *c, const char *text, double x, double y)
{
	cairo_text_extents_t e;
	cairo_select_font_face(cr, "sans-serif", CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
	cairo_set_font_size(cr, c->cr * (strlen(text) > 2 ? 0.5 : 0.8));
	cairo_text_extents(cr, text, &e);
	cairo_move_to(cr, x - e.width / 2 - e.x_bearing, y - e.height / 2 - e.y_bearing);
	cairo_set_source_rgba(cr, 1, 1, 1, 0.85);
	cairo_show_text(cr, text);
}

static void draw_control(cairo_t *cr, const struct control *c)
{
	int lit = c->touch >= 0;
	if (c->kind == TOGGLE) {
		circle(cr, c, 0);
		/* Shown: a cross to hide them. Hidden: a small pad to bring them back. */
		cairo_set_source_rgba(cr, 1, 1, 1, 0.85);
		cairo_set_line_width(cr, 2.5);
		double k = c->cr * 0.38;
		if (!hidden) {
			cairo_move_to(cr, c->cx - k, c->cy - k);
			cairo_line_to(cr, c->cx + k, c->cy + k);
			cairo_move_to(cr, c->cx + k, c->cy - k);
			cairo_line_to(cr, c->cx - k, c->cy + k);
		} else {
			cairo_rectangle(cr, c->cx - k * 1.3, c->cy - k * 0.7, k * 2.6, k * 1.4);
		}
		cairo_stroke(cr);
		return;
	}
	if (c->kind == STICK) {
		circle(cr, c, 0);
		struct control knob = *c;
		knob.cx += c->vx * c->cr * 0.55;
		knob.cy += c->vy * c->cr * 0.55;
		knob.cr = c->cr * 0.45;
		circle(cr, &knob, lit);
		return;
	}
	if (c->kind == DPAD) {
		circle(cr, c, 0);
		static const int dirs[4][2] = { { 0, -1 }, { 1, 0 }, { 0, 1 }, { -1, 0 } };
		for (int i = 0; i < 4; i++) {
			struct control arm = *c;
			arm.cx += dirs[i][0] * c->cr * 0.6;
			arm.cy += dirs[i][1] * c->cr * 0.6;
			arm.cr = c->cr * 0.3;
			int on = (dirs[i][0] && dirs[i][0] == c->vx) || (dirs[i][1] && dirs[i][1] == c->vy);
			circle(cr, &arm, on);
		}
		return;
	}
	circle(cr, c, lit);
	label(cr, c, c->label, c->cx, c->cy);
}

static void redraw(void)
{
	/* Drawn off screen, then copied in one go: no half-drawn frame. */
	cairo_surface_t *img = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, width, height);
	cairo_t *cr = cairo_create(img);
	XRectangle *rects = calloc(N_CONTROLS, sizeof(*rects));
	int n = 0;
	for (size_t i = 0; i < N_CONTROLS; i++) {
		const struct control *c = &controls[i];
		if (!visible(c))
			continue;
		draw_control(cr, c);
		double g = c->cr * 1.3;
		rects[n++] = (XRectangle){ (short)(c->cx - g), (short)(c->cy - g),
					   (unsigned short)(2 * g + 1), (unsigned short)(2 * g + 1) };
	}
	cairo_destroy(cr);
	cr = cairo_create(target);
	cairo_set_operator(cr, CAIRO_OPERATOR_SOURCE);
	cairo_set_source_surface(cr, img, 0, 0);
	cairo_paint_with_alpha(cr, opt_opacity);
	cairo_destroy(cr);
	cairo_surface_destroy(img);
	cairo_surface_flush(target);

	XserverRegion region = XFixesCreateRegion(dpy, rects, n);
	XFixesSetWindowShapeRegion(dpy, win, ShapeInput, 0, 0, region);
	XFixesDestroyRegion(dpy, region);
	free(rects);
	XFlush(dpy);
	dirty = 0;
}

static void resize(int w, int h)
{
	if (w == width && h == height)
		return;
	release_all(); /* turned: the controls move under the fingers */
	width = w;
	height = h;
	layout();
	XMoveResizeWindow(dpy, win, 0, 0, width, height);
	cairo_xlib_surface_set_size(target, width, height);
	dirty = 1;
}

static void open_window(void)
{
	dpy = XOpenDisplay(NULL);
	if (!dpy)
		die("X display");
	int ev, err, op;
	if (!XQueryExtension(dpy, "XInputExtension", &op, &ev, &err) ||
	    !XFixesQueryExtension(dpy, &ev, &err)) {
		errno = ENOTSUP;
		die("X server without XInput or XFixes");
	}
	int major = 2, minor = 2;
	if (XIQueryVersion(dpy, &major, &minor) != Success) {
		errno = ENOTSUP;
		die("XInput 2.2");
	}
	Window root = DefaultRootWindow(dpy);
	XWindowAttributes ra;
	XGetWindowAttributes(dpy, root, &ra);
	XVisualInfo vi;
	if (!XMatchVisualInfo(dpy, DefaultScreen(dpy), 32, TrueColor, &vi)) {
		errno = ENOTSUP;
		die("no 32-bit visual");
	}
	XSetWindowAttributes a = {
		.override_redirect = True,
		.colormap = XCreateColormap(dpy, root, vi.visual, AllocNone),
		.background_pixel = 0,
		.border_pixel = 0,
		.event_mask = ExposureMask | StructureNotifyMask,
	};
	width = ra.width;
	height = ra.height;
	layout();
	win = XCreateWindow(dpy, root, 0, 0, width, height, 0, 32, InputOutput, vi.visual,
			    CWOverrideRedirect | CWColormap | CWBackPixel | CWBorderPixel | CWEventMask,
			    &a);
	XStoreName(dpy, win, "tetris-pad");
	XClassHint hint = { "tetris-pad", "tetris-pad" };
	XSetClassHint(dpy, win, &hint);

	unsigned char bits[XIMaskLen(XI_LASTEVENT)] = { 0 };
	XIEventMask mask = { XIAllMasterDevices, sizeof(bits), bits };
	XISetMask(bits, XI_TouchBegin);
	XISetMask(bits, XI_TouchUpdate);
	XISetMask(bits, XI_TouchEnd);
	XISetMask(bits, XI_ButtonPress);
	XISetMask(bits, XI_ButtonRelease);
	XISetMask(bits, XI_Motion);
	XISelectEvents(dpy, win, &mask, 1);
	/* The screen's size, for turning, and new windows, to stay above them. */
	XSelectInput(dpy, root, StructureNotifyMask | SubstructureNotifyMask);

	target = cairo_xlib_surface_create(dpy, win, vi.visual, width, height);
	XMapRaised(dpy, win);
	XFlush(dpy);
}

static void handle(XEvent *e, int xi_opcode)
{
	if (e->type == GenericEvent && e->xcookie.extension == xi_opcode &&
	    XGetEventData(dpy, &e->xcookie)) {
		XIDeviceEvent *d = e->xcookie.data;
		int pointer = d->evtype == XI_ButtonPress || d->evtype == XI_ButtonRelease ||
			      d->evtype == XI_Motion;
		/* A touch's emulated pointer events come as well: the touch events are the ones to use. */
		if (pointer && (d->flags & XIPointerEmulated)) {
			XFreeEventData(dpy, &e->xcookie);
			return;
		}
		int id = pointer ? -2 : (int)d->detail;
		switch (d->evtype) {
		case XI_TouchBegin:
		case XI_ButtonPress:
			press(id, d->event_x, d->event_y);
			break;
		case XI_TouchUpdate:
		case XI_Motion:
			move(id, d->event_x, d->event_y);
			break;
		case XI_TouchEnd:
		case XI_ButtonRelease:
			lift(id);
			break;
		}
		sync_events();
		XFreeEventData(dpy, &e->xcookie);
		return;
	}
	switch (e->type) {
	case Expose:
		dirty = 1;
		break;
	case ConfigureNotify:
		if (e->xconfigure.window == DefaultRootWindow(dpy))
			resize(e->xconfigure.width, e->xconfigure.height);
		else if (e->xconfigure.window != win)
			XRaiseWindow(dpy, win); /* another window came up or moved over us */
		break;
	case MapNotify:
		if (e->xmap.window != win)
			XRaiseWindow(dpy, win);
		break;
	}
}

int main(void)
{
	for (size_t i = 0; i < N_CONTROLS; i++)
		controls[i].touch = -1;
	read_settings();
	open_gamepad();
	open_window();
	int xi_opcode, ev, err;
	XQueryExtension(dpy, "XInputExtension", &xi_opcode, &ev, &err);

	struct pollfd p = { ConnectionNumber(dpy), POLLIN, 0 };
	for (;;) {
		while (XPending(dpy)) {
			XEvent e;
			XNextEvent(dpy, &e);
			handle(&e, xi_opcode);
		}
		if (dirty)
			redraw();
		/* Once a second, back on top in case a window got above without telling us. */
		if (poll(&p, 1, 1000) == 0) {
			XRaiseWindow(dpy, win);
			XFlush(dpy);
		}
		if (p.revents & (POLLHUP | POLLERR))
			break;
	}
	release_all();
	ioctl(uinput, UI_DEV_DESTROY);
	return 0;
}
