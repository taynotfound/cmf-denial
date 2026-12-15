/*
 * tetris-dots: a live dot-grid wallpaper for Denial on the CMF Phone 1.
 *
 * A wlr-layer-shell background surface drawn with GLES2: black, a grid of dots,
 * two orange glows that drift and light the dots they pass, a pulse ring that
 * runs out from the lower glow every RING seconds, and dots that flare. Frames follow
 * the compositor's frame callbacks, capped at FPS, so nothing is drawn while the
 * wallpaper is hidden, paused under an app or the display is off. With
 * fractional-scale-v1 and viewporter the buffer matches the panel's pixels.
 */
#include <EGL/egl.h>
#include <GLES2/gl2.h>
#include <math.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <wayland-client.h>
#include <wayland-egl.h>

#include "fractional-scale-v1-client-protocol.h"
#include "viewporter-client-protocol.h"
#include "wlr-layer-shell-unstable-v1-client-protocol.h"

#define FPS 30
#define PITCH 36.0f /* dot spacing in panel pixels, as in tetris-dots.png */
#define RING 6.0     /* seconds between pulse rings */

static struct wl_compositor *compositor;
static struct zwlr_layer_shell_v1 *layer_shell;
static struct wp_fractional_scale_manager_v1 *fraction_manager;
static struct wp_viewporter *viewporter;
static struct wl_surface *surface;
static struct wp_viewport *viewport;
static struct wl_egl_window *egl_window;
static EGLDisplay egl_display;
static EGLSurface egl_surface = EGL_NO_SURFACE;
static int width, height, scale120 = 120, buffer_w, buffer_h;
static int configured, resized, frame_due = 1, running = 1;
static GLint u_res, u_g1, u_g2, u_k1, u_wave, u_tw, u_pitch, u_ring, u_acc;

static void die(const char *what)
{
	fprintf(stderr, "tetris-dots: %s\n", what);
	exit(1);
}

static void global_add(void *data, struct wl_registry *registry, uint32_t name,
		       const char *interface, uint32_t version)
{
	if (!strcmp(interface, wl_compositor_interface.name))
		compositor = wl_registry_bind(registry, name, &wl_compositor_interface, 4);
	else if (!strcmp(interface, zwlr_layer_shell_v1_interface.name))
		layer_shell = wl_registry_bind(registry, name, &zwlr_layer_shell_v1_interface, 1);
	else if (!strcmp(interface, wp_fractional_scale_manager_v1_interface.name))
		fraction_manager = wl_registry_bind(registry, name,
						    &wp_fractional_scale_manager_v1_interface, 1);
	else if (!strcmp(interface, wp_viewporter_interface.name))
		viewporter = wl_registry_bind(registry, name, &wp_viewporter_interface, 1);
}

static void global_remove(void *data, struct wl_registry *registry, uint32_t name) {}

static const struct wl_registry_listener registry_listener = { global_add, global_remove };

static void layer_configure(void *data, struct zwlr_layer_surface_v1 *layer, uint32_t serial,
			    uint32_t w, uint32_t h)
{
	zwlr_layer_surface_v1_ack_configure(layer, serial);
	if ((int)w != width || (int)h != height)
		resized = 1;
	width = w;
	height = h;
	configured = 1;
}

static void layer_closed(void *data, struct zwlr_layer_surface_v1 *layer)
{
	running = 0;
}

static const struct zwlr_layer_surface_v1_listener layer_listener = { layer_configure, layer_closed };

static void preferred_scale(void *data, struct wp_fractional_scale_v1 *fraction, uint32_t scale)
{
	if ((int)scale != scale120)
		resized = 1;
	scale120 = scale;
}

static const struct wp_fractional_scale_v1_listener fraction_listener = { preferred_scale };

static void frame_done(void *data, struct wl_callback *callback, uint32_t time)
{
	wl_callback_destroy(callback);
	frame_due = 1;
}

static const struct wl_callback_listener frame_listener = { frame_done };

static const char *vertex_src =
	"attribute vec2 pos;\n"
	"void main() { gl_Position = vec4(pos, 0.0, 1.0); }\n";

static const char *fragment_src =
	"precision highp float;\n"
	"uniform vec2 res, g1, g2;\n"
	"uniform float k1, wave, tw, pitch, ring;\n"
	"uniform vec3 acc;\n"
	"float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }\n"
	"void main() {\n"
	"  vec2 p = gl_FragCoord.xy;\n"
	"  vec2 cell = floor(p / pitch);\n"
	"  vec2 c = (cell + 0.5) * pitch;\n"
	"  vec2 v = c / res.y;\n"
	"  vec2 d1 = v - g1, d2 = v - g2;\n"
	"  float g = clamp(k1 * exp(-dot(d1, d1) / 0.10) + 0.45 * exp(-dot(d2, d2) / 0.025), 0.0, 1.0);\n"
	"  float h = hash(cell);\n"
	"  float twk = 0.5 + 0.5 * sin(tw * (0.1 + 0.1 * floor(h * 4.0)) + h * 6.2832);\n"
	"  float spark = step(0.6, h) * pow(twk, 24.0);\n"
	"  float wv = 0.5 + 0.5 * sin(v.y * 9.0 - v.x * 3.0 - wave);\n"
	"  float rd = (length(d1) - ring) / 0.07;\n"
	"  float rg = exp(-rd * rd) * (1.0 - smoothstep(0.4, 1.6, ring));\n"
	"  float lit = clamp(g * (0.7 + 0.3 * wv) + 0.95 * rg + 0.9 * spark, 0.0, 1.0);\n"
	"  float r = (1.6 + 1.1 * lit + 0.5 * twk * lit) * pitch / 36.0;\n"
	"  float a = 1.0 - smoothstep(r - 0.9, r + 0.9, length(p - c));\n"
	"  vec3 bg = mix(vec3(0.031, 0.031, 0.035), acc * 0.27, g * 0.9);\n"
	"  vec3 dt = mix(vec3(0.18, 0.18, 0.196), acc, clamp(lit * 1.25, 0.0, 1.0));\n"
	"  dt *= 0.85 + 0.35 * twk * (0.25 + lit);\n"
	"  vec3 col = mix(bg, dt, a) + (hash(p) - 0.5) / 255.0;\n"
	"  gl_FragColor = vec4(col, 1.0);\n"
	"}\n";

static GLuint shader(GLenum type, const char *src)
{
	GLuint s = glCreateShader(type);
	GLint ok;
	char log[512];

	glShaderSource(s, 1, &src, NULL);
	glCompileShader(s);
	glGetShaderiv(s, GL_COMPILE_STATUS, &ok);
	if (!ok) {
		glGetShaderInfoLog(s, sizeof(log), NULL, log);
		fprintf(stderr, "tetris-dots: shader: %s\n", log);
		exit(1);
	}
	return s;
}

static void gl_setup(void)
{
	static const GLfloat quad[] = { -1, -1, 1, -1, -1, 1, 1, 1 };
	GLuint prog = glCreateProgram();
	GLint ok;

	glAttachShader(prog, shader(GL_VERTEX_SHADER, vertex_src));
	glAttachShader(prog, shader(GL_FRAGMENT_SHADER, fragment_src));
	glBindAttribLocation(prog, 0, "pos");
	glLinkProgram(prog);
	glGetProgramiv(prog, GL_LINK_STATUS, &ok);
	if (!ok)
		die("cannot link the shader");
	glUseProgram(prog);
	u_res = glGetUniformLocation(prog, "res");
	u_g1 = glGetUniformLocation(prog, "g1");
	u_g2 = glGetUniformLocation(prog, "g2");
	u_k1 = glGetUniformLocation(prog, "k1");
	u_wave = glGetUniformLocation(prog, "wave");
	u_tw = glGetUniformLocation(prog, "tw");
	u_pitch = glGetUniformLocation(prog, "pitch");
	u_ring = glGetUniformLocation(prog, "ring");
u_acc = glGetUniformLocation(prog, "acc");
	glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, 0, quad);
	glEnableVertexAttribArray(0);
}

static void egl_setup(struct wl_display *display)
{
	static const EGLint config_attribs[] = {
		EGL_SURFACE_TYPE, EGL_WINDOW_BIT, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT,
		EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_NONE,
	};
	static const EGLint context_attribs[] = { EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE };
	EGLConfig config;
	EGLint n;
	EGLContext context;

	egl_display = eglGetDisplay((EGLNativeDisplayType)display);
	if (egl_display == EGL_NO_DISPLAY || !eglInitialize(egl_display, NULL, NULL))
		die("no EGL display");
	eglBindAPI(EGL_OPENGL_ES_API);
	if (!eglChooseConfig(egl_display, config_attribs, &config, 1, &n) || n < 1)
		die("no EGL config");
	egl_window = wl_egl_window_create(surface, buffer_w, buffer_h);
	egl_surface = eglCreateWindowSurface(egl_display, config, (EGLNativeWindowType)egl_window, NULL);
	context = eglCreateContext(egl_display, config, EGL_NO_CONTEXT, context_attribs);
	if (egl_surface == EGL_NO_SURFACE || context == EGL_NO_CONTEXT ||
	    !eglMakeCurrent(egl_display, egl_surface, egl_surface, context))
		die("cannot make the EGL context current");
	/* Pacing comes from our own frame callbacks; never block in swap. */
	eglSwapInterval(egl_display, 0);
	gl_setup();
}

/* The accent: Denial's customAccentColor (Style (CMF) → Accent colour keeps it in step with the
 * wallpaper), read again when settings.json changes; the dots fade over to a new one. */
static float acc[3] = { 1.0f, 0.416f, 0.102f }, acc_to[3] = { 1.0f, 0.416f, 0.102f };

static void read_accent(void)
{
	static time_t seen;
	char path[512], buf[65536];
	struct stat st;
	const char *home = getenv("HOME"), *k;
	FILE *f;
	size_t n;

	snprintf(path, sizeof path, "%s/.config/denial/settings.json", home ? home : "");
	if (stat(path, &st) || st.st_mtime == seen)
		return;
	seen = st.st_mtime;
	if (!(f = fopen(path, "r")))
		return;
	n = fread(buf, 1, sizeof buf - 1, f);
	fclose(f);
	buf[n] = 0;
	/* Home clock (CMF) > Wallpaper: anything but the live dots takes this surface away, so Denial
	 * draws its own wallpaper. tetris-dots.path starts us again when the file changes. */
	if ((k = strstr(buf, "\"tetris_home.wallpaper\"")) && (k = strchr(k, ':'))) {
		while (*++k == ' ')
			;
		if (strncmp(k, "\"dots\"", 6))
			exit(0);
	}
	if ((k = strstr(buf, "\"customAccentColor\"")) && (k = strchr(k, ':'))) {
		unsigned long argb = strtoul(k + 1, NULL, 10);
		acc_to[0] = ((argb >> 16) & 255) / 255.0f;
		acc_to[1] = ((argb >> 8) & 255) / 255.0f;
		acc_to[2] = (argb & 255) / 255.0f;
	}
}

static double now(void)
{
	struct timespec ts;

	clock_gettime(CLOCK_MONOTONIC, &ts);
	return ts.tv_sec + ts.tv_nsec / 1e9;
}

static void draw(struct wl_display *display, double t)
{
	float aspect = (float)buffer_w / buffer_h;
	struct wl_callback *callback;

	if (resized) {
		buffer_w = (width * scale120 + 60) / 120;
		buffer_h = (height * scale120 + 60) / 120;
		if (!egl_window)
			egl_setup(display);
		else
			wl_egl_window_resize(egl_window, buffer_w, buffer_h, 0, 0);
		if (viewport)
			wp_viewport_set_destination(viewport, width, height);
		glViewport(0, 0, buffer_w, buffer_h);
		aspect = (float)buffer_w / buffer_h;
		resized = 0;
	}
	glUniform2f(u_res, buffer_w, buffer_h);
	glUniform2f(u_g1, 0.10f * aspect + 0.12f * sin(t * 0.13), 0.14f + 0.08f * sin(t * 0.09 + 0.7));
	glUniform2f(u_g2, 0.85f * aspect + 0.10f * cos(t * 0.11), 0.62f + 0.14f * sin(t * 0.07 + 2.1));
	glUniform1f(u_k1, 0.85f + 0.15f * sin(t * 0.4));
	glUniform1f(u_wave, fmod(t * 1.2, 2 * M_PI));
	glUniform1f(u_ring, fmod(t, RING) / RING * 1.8f);
	/* Twinkle rates are multiples of 0.1 rad/s: wrap where all of them do. */
	glUniform1f(u_tw, fmod(t, 24 * M_PI * 10));
	glUniform1f(u_pitch, PITCH * buffer_w / 1080.0f);
	{
		static double checked;
		if (t - checked > 2.0 || checked == 0) {
			checked = t;
			read_accent();
		}
		for (int i = 0; i < 3; i++)
			acc[i] += (acc_to[i] - acc[i]) * 0.04f;
		glUniform3f(u_acc, acc[0], acc[1], acc[2]);
	}
	glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
	callback = wl_surface_frame(surface);
	wl_callback_add_listener(callback, &frame_listener, NULL);
	frame_due = 0;
	eglSwapBuffers(egl_display, egl_surface);
}

int main(void)
{
	struct wl_display *display = wl_display_connect(NULL);
	struct zwlr_layer_surface_v1 *layer;
	struct wp_fractional_scale_v1 *fraction;
	double start, next = 0;

	read_accent(); /* exits at once when the home wallpaper is not the dots */
	if (!display)
		die("no Wayland display");
	wl_registry_add_listener(wl_display_get_registry(display), &registry_listener, NULL);
	wl_display_roundtrip(display);
	if (!compositor || !layer_shell)
		die("the compositor has no wlr-layer-shell");

	surface = wl_compositor_create_surface(compositor);
	if (fraction_manager && viewporter) {
		fraction = wp_fractional_scale_manager_v1_get_fractional_scale(fraction_manager, surface);
		wp_fractional_scale_v1_add_listener(fraction, &fraction_listener, NULL);
		viewport = wp_viewporter_get_viewport(viewporter, surface);
	}
	layer = zwlr_layer_shell_v1_get_layer_surface(layer_shell, surface, NULL,
						      ZWLR_LAYER_SHELL_V1_LAYER_BACKGROUND, "wallpaper");
	zwlr_layer_surface_v1_add_listener(layer, &layer_listener, NULL);
	zwlr_layer_surface_v1_set_anchor(layer, ZWLR_LAYER_SURFACE_V1_ANCHOR_TOP |
					 ZWLR_LAYER_SURFACE_V1_ANCHOR_BOTTOM |
					 ZWLR_LAYER_SURFACE_V1_ANCHOR_LEFT |
					 ZWLR_LAYER_SURFACE_V1_ANCHOR_RIGHT);
	zwlr_layer_surface_v1_set_exclusive_zone(layer, -1);
	wl_surface_commit(surface);
	while (running && !configured)
		if (wl_display_dispatch(display) < 0)
			die("lost the display");
	resized = 1;
	start = now();

	while (running) {
		struct pollfd pfd = { wl_display_get_fd(display), POLLIN, 0 };
		int timeout = -1;

		if (frame_due) {
			double t = now();

			if (t >= next) {
				draw(display, t - start);
				next = t + 1.0 / FPS;
			} else {
				timeout = (int)((next - t) * 1000) + 1;
			}
		}
		while (wl_display_prepare_read(display) != 0)
			wl_display_dispatch_pending(display);
		wl_display_flush(display);
		if (poll(&pfd, 1, timeout) > 0)
			wl_display_read_events(display);
		else
			wl_display_cancel_read(display);
		if (wl_display_dispatch_pending(display) < 0)
			die("lost the display");
	}
	return 0;
}
