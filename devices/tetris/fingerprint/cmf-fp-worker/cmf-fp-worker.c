// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * cmf-fp-worker: phonewave's fingerprint helper starts this as the sensor's
 * worker ("Worker=cmf-fp" in the tail's fingerprint/sensor.conf). It speaks
 * the helper's UFW1/UFF1 lines and drives the phone's own Goodix HAL
 * (/vendor/lib64/hw/fingerprint.mt6878.so) through titan2's t2-hal loader.
 *
 *   cmf-fp-worker probe|open|list|enroll|verify -
 *   cmf-fp-worker delete - ID
 *
 * The HAL waits for the touch and the lit spot as netlink events from
 * goodix_fp; this worker sends them through its "event" node when the helper
 * says the spot is lit ("capture") and when it may go dark ("finish").
 *
 * This HAL has no pre_enroll/post_enroll: reserved[0] is generateChallenge,
 * which answers through notify (type 7, the challenge at data), and
 * reserved[1] revokeChallenge. The enrollment token is unsigned.
 */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <endian.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>
#include <hardware/hardware.h>
#include <hardware/fingerprint.h>
#include <hardware/hw_auth_token.h>
#include "t2-hal.h"

#define VENDOR_ROOT	"/var/lib/cmf-vendor"
#define HAL_LIB		"/vendor/lib64/hw/fingerprint.mt6878.so"
#define HAL_DATA	"/data/vendor_de/0/fpdata"
#define HAL_COMM	"android.hardwar"	/* part of the TEE client identity */
#define EVENT_NODE	"/sys/class/misc/goodix_fp/event"
/* The sensor's centre on the 1080x2400 panel (config_udfps_sensor_props). */
#define SPOT		"540 2109"
#define GID		0
#define MSG_CHALLENGE	7	/* Goodix: generateChallenge's answer */
#define MAX_ITEMS	5	/* sensor.conf Templates */
/* Denial's one-enrollment broker: it checks the lock PIN with Gatekeeper for
 * our challenge and hands back the signed token. Namespace as in phonewave. */
#define BROKER_DIR	"/run/fingerprint-enroll"
#define BROKER		BROKER_DIR "/enroll.sock"
#define NATIVE_GROUP	941003u
_Static_assert(sizeof(hw_auth_token_t) == 69, "HAT is 69 bytes");

static fingerprint_device_t *dev;
static int out_fd = -1;		/* the helper's pipe; fd 1 goes to stderr */
static int msg_pipe[2];
static FILE *log_fp;		/* our own messages; the loader's go to /dev/null */

/*
 * The HAL registers a binder service on start; there is no service manager
 * here. The loader resolves this symbol from the executable (-rdynamic).
 */
int bionic_AServiceManager_addService(void *binder, const char *name)
{
	(void)binder;
	(void)name;
	return 0;
}

static void say(const char *fmt, ...)
{
	char line[128];
	va_list ap;
	int n;

	va_start(ap, fmt);
	n = vsnprintf(line, sizeof(line) - 1, fmt, ap);
	va_end(ap);
	line[n++] = '\n';
	if (write(out_fd, line, n) != n)
		_exit(1);
}

static int die(const char *what)
{
	fprintf(log_fp ? log_fp : stderr, "cmf-fp-worker: %s\n", what);
	return 1;
}

/* HAL threads hand every message to the main loop. */
static void notify(const fingerprint_msg_t *msg)
{
	if (write(msg_pipe[1], msg, sizeof(*msg)) != sizeof(*msg))
		fprintf(log_fp, "cmf-fp-worker: message lost\n");
}

static void event(const char *what)
{
	int fd = open(EVENT_NODE, O_WRONLY | O_CLOEXEC);

	if (fd < 0 || write(fd, what, strlen(what)) < 0)
		fprintf(log_fp, "cmf-fp-worker: %s: %s: %m\n", EVENT_NODE, what);
	if (fd >= 0)
		close(fd);
}

/*
 * Wait up to ms for a HAL message (returns 1) or, if line is set, a line from
 * the helper (returns 2). 0 on timeout, -1 when the helper is gone.
 */
static int wait_for(int ms, fingerprint_msg_t *msg, char *line, size_t max)
{
	static char buf[256];
	static size_t len;
	struct pollfd p[2] = {
		{ .fd = msg_pipe[0], .events = POLLIN },
		{ .fd = 0, .events = POLLIN },
	};
	uint64_t end = t2_now_ms() + ms;

	for (;;) {
		char *nl = line ? memchr(buf, '\n', len) : NULL;
		int64_t left = end - t2_now_ms();
		ssize_t n;

		if (nl) {
			size_t l = nl - buf;

			snprintf(line, max, "%.*s", (int)l, buf);
			memmove(buf, nl + 1, len - l - 1);
			len -= l + 1;
			return 2;
		}
		if (left <= 0)
			return 0;
		if (poll(p, line ? 2 : 1, left) < 0) {
			if (errno == EINTR)
				continue;
			return -1;
		}
		if (p[0].revents & POLLIN) {
			if (read(msg_pipe[0], msg, sizeof(*msg)) == sizeof(*msg))
				return 1;
			return -1;
		}
		if (line && p[1].revents) {
			n = read(0, buf + len, sizeof(buf) - len);
			if (n <= 0 || (len += n) == sizeof(buf))
				return -1;
		}
	}
}

static int next_line(char *line, size_t max)
{
	fingerprint_msg_t msg;
	int r;

	while ((r = wait_for(600000, &msg, line, max)) == 1)
		fprintf(log_fp, "cmf-fp-worker: idle message %d\n", msg.type);
	return r == 2 ? 0 : -1;
}

/* A touch that gave no usable image: the helper asks for another. */
static bool retry_info(int info)
{
	return info >= FINGERPRINT_ACQUIRED_PARTIAL && info <= FINGERPRINT_ACQUIRED_TOO_FAST;
}

static int do_list(void)
{
	fingerprint_msg_t msg;
	unsigned n = 0;

	if (dev->enumerate(dev))
		return die("enumerate failed");
	while (wait_for(5000, &msg, NULL, 0) == 1) {
		if (msg.type != FINGERPRINT_TEMPLATE_ENUMERATING)
			continue;
		if (msg.data.enumerated.finger.fid && n++ < MAX_ITEMS)
			say("UFF1 item %u", msg.data.enumerated.finger.fid);
		if (!msg.data.enumerated.remaining_templates) {
			say("UFF1 result 0 0");
			return 0;
		}
	}
	return die("no enumeration");
}

static int do_delete(uint32_t fid)
{
	fingerprint_msg_t msg;

	if (dev->remove(dev, GID, fid))
		return die("remove failed");
	while (wait_for(5000, &msg, NULL, 0) == 1) {
		if (msg.type == FINGERPRINT_ERROR)
			return die("remove: HAL error");
		if (msg.type == FINGERPRINT_TEMPLATE_REMOVED &&
		    !msg.data.removed.remaining_templates) {
			say("UFF1 result 0 0");
			return 0;
		}
	}
	return die("no removal");
}

/* The HAL's answer to one capture, as a UFW1 sample. */
struct sample {
	unsigned code, remaining, id;
};

static int capture(bool enroll, struct sample *s)
{
	fingerprint_msg_t msg;
	int r;

	event("down " SPOT);
	event("ui_ready");
	while ((r = wait_for(enroll ? 120000 : 25000, &msg, NULL, 0)) == 1) {
		switch (msg.type) {
		case FINGERPRINT_ACQUIRED:
			if (msg.data.acquired.acquired_info == FINGERPRINT_ACQUIRED_GOOD) {
				say("UFW1 captured");
			} else if (retry_info(msg.data.acquired.acquired_info)) {
				s->code = 3;
				s->id = 0;
				return 0;
			}
			break;
		case FINGERPRINT_TEMPLATE_ENROLLING:
			if (!enroll)
				break;
			s->code = 0;
			s->remaining = msg.data.enroll.samples_remaining;
			s->id = msg.data.enroll.finger.fid;
			return 0;
		case FINGERPRINT_AUTHENTICATED:
			if (enroll)
				break;
			s->id = msg.data.authenticated.finger.fid;
			s->code = s->id ? 0 : 1;
			return 0;
		case FINGERPRINT_ERROR:
			fprintf(log_fp, "cmf-fp-worker: HAL error %d\n", msg.data.error);
			return -1;
		default:
			break;
		}
	}
	return -1;
}

static int do_verify(void)
{
	struct sample s = { 0 };
	char line[32];

	say("UFW1 standby");
	if (next_line(line, sizeof(line)) || strcmp(line, "activate"))
		return die("expected activate");
	if (dev->authenticate(dev, 0, GID))
		return die("authenticate failed");
	say("UFW1 prepared");
	if (next_line(line, sizeof(line)) || strcmp(line, "capture"))
		return die("expected capture");
	if (capture(false, &s))
		return die("no verification");
	say("UFW1 sample %u 0 %u 0", s.code, s.id);
	if (next_line(line, sizeof(line)) || (strcmp(line, "finish") && strcmp(line, "rest")))
		return die("expected finish");
	event("up " SPOT);
	event("ui_gone");
	dev->cancel(dev);
	say("UFW1 cleaned");
	say("UFF1 result %u %u", s.code, s.id);
	return 0;
}

/* Exact-size transfer on a blocking socket, 25 s at most (SO_*TIMEO). */
static int xfer(int fd, void *buf, size_t len, bool out)
{
	for (uint8_t *p = buf; len;) {
		ssize_t n = out ? send(fd, p, len, MSG_NOSIGNAL) : read(fd, p, len);
		if (n < 0 && errno == EINTR)
			continue;
		if (n <= 0)
			return -1;
		p += n;
		len -= n;
	}
	return 0;
}

/* The broker's NXEA1 request and NXER1 reply, then the 69-byte token. */
static int signed_token(uint64_t challenge, hw_auth_token_t *hat)
{
	uint8_t req[24] = "NXEA1", rep[16];
	struct sockaddr_un a = { .sun_family = AF_UNIX, .sun_path = BROKER };
	struct timeval tv = { .tv_sec = 25 };
	struct ucred peer;
	socklen_t n = sizeof(peer);
	struct stat d, k;
	int fd, ret = -1;

	/* only a root-owned, root-only broker gets our challenge */
	if (lstat(BROKER_DIR, &d) || !S_ISDIR(d.st_mode) || d.st_uid || (d.st_mode & 0777) != 0700 ||
	    lstat(BROKER, &k) || !S_ISSOCK(k.st_mode) || k.st_uid || (k.st_mode & 0777) != 0600)
		return die("no enrollment broker: Settings did not prove the PIN"), -1;
	for (int i = 0; i < 8; i++)
		req[8 + i] = challenge >> (8 * i);
	for (int i = 0; i < 4; i++)
		req[16 + i] = NATIVE_GROUP >> (8 * i);
	fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
	if (fd < 0 || setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv)) ||
	    setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv)) ||
	    connect(fd, (struct sockaddr *)&a, sizeof(a)) ||
	    getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &peer, &n) || peer.uid)
		goto out;
	if (xfer(fd, req, sizeof(req), true) || xfer(fd, rep, sizeof(rep), false) ||
	    memcmp(rep, "NXER1\0\0\0", 8))
		goto out;
	if (rep[8] | rep[9] | rep[10] | rep[11]) {
		fprintf(log_fp, "cmf-fp-worker: broker refused (%d): PIN wrong or throttled\n",
			(int)(rep[8] | rep[9] << 8 | rep[10] << 16 | (uint32_t)rep[11] << 24));
		goto out;
	}
	ret = xfer(fd, hat, sizeof(*hat), false);
out:
	if (fd >= 0)
		close(fd);
	if (ret)
		memset(hat, 0, sizeof(*hat));
	return ret;
}

static int do_enroll(void)
{
	uint64_t (*generate)(fingerprint_device_t *) = dev->reserved[0];
	int (*revoke)(fingerprint_device_t *, uint64_t) = dev->reserved[1];
	struct sample s = { .remaining = 0 };
	unsigned done = 0, total = 0;
	fingerprint_msg_t msg;
	hw_auth_token_t hat;
	uint64_t challenge;
	char line[32];

	if (!generate || !revoke || generate(dev))
		return die("generateChallenge failed");
	for (;;) {
		if (wait_for(3000, &msg, NULL, 0) != 1)
			return die("no challenge");
		if (msg.type == MSG_CHALLENGE)
			break;
	}
	memcpy(&challenge, &msg.data, sizeof(challenge));
	if (signed_token(challenge, &hat))
		return die("no signed token for the enrollment");
	if (dev->enroll(dev, &hat, GID, 600))
		return die("enroll refused");
	say("UFW1 prepared");
	for (;;) {
		if (next_line(line, sizeof(line)) || strcmp(line, "capture"))
			return die("expected capture");
		if (capture(true, &s))
			return die("no enrollment sample");
		if (s.code == 0) {
			done++;
			total = done + s.remaining;
		}
		say("UFW1 sample %u %u %u %u", s.code, s.remaining, s.id, total > 101 ? 101 : total);
		if (next_line(line, sizeof(line)) || strcmp(line, "finish"))
			return die("expected finish");
		event("up " SPOT);
		event("ui_gone");
		if (s.code == 0 && s.remaining == 0)
			break;
		say("UFW1 idle");
	}
	revoke(dev, challenge);
	say("UFW1 cleaned");
	say("UFF1 result 0 %u", s.id);
	return 0;
}

int main(int argc, char **argv)
{
	struct hw_device_t *hw;
	const char *op = argc > 1 ? argv[1] : "";
	char *fd_env = getenv("CMF_FP_OUT");
	long fid = 0;

	t2_prog = "cmf-fp-worker";

	if (argc < 3 || argc > 4 || (!strcmp(op, "delete")) != (argc == 4))
		return die("usage: cmf-fp-worker OP - [ID]");
	if (argc == 4 && ((fid = strtol(argv[3], NULL, 10)) <= 0 || fid > UINT32_MAX))
		return die("invalid id");

	/*
	 * The helper reads every line on stdout; the HAL and the loader print
	 * there too. Keep the pipe on its own fd, across the re-exec below.
	 */
	if (!fd_env) {
		char buf[16];

		out_fd = fcntl(1, F_DUPFD, 3);
		if (out_fd < 0 || dup2(2, 1) < 0)
			return die("stdout");
		snprintf(buf, sizeof(buf), "%d", out_fd);
		setenv("CMF_FP_OUT", buf, 1);
		/* glibc's unwinder before the vendor's libc++ */
		setenv("LD_PRELOAD", "/usr/lib/libgcc_s.so.1", 1);
	} else {
		out_fd = atoi(fd_env);
	}
	/* libdl_bio reads its environment in a constructor: start over with it. */
	if (t2_vendor_reexec(VENDOR_ROOT, 0, argv))
		return die("vendor environment");
	prctl(PR_SET_NAME, HAL_COMM, 0, 0, 0);
	log_fp = fdopen(fcntl(2, F_DUPFD_CLOEXEC, 3), "w");
	if (!log_fp)
		return 1;
	setvbuf(log_fp, NULL, _IOLBF, 0);
	if (!getenv("CMF_FP_DEBUG")) {
		int null = open("/dev/null", O_WRONLY | O_CLOEXEC);

		if (null < 0 || dup2(null, 1) < 0 || dup2(null, 2) < 0)
			return die("/dev/null");
		close(null);
	}
	setvbuf(stdout, NULL, _IOLBF, 0);
	if (pipe2(msg_pipe, O_CLOEXEC))
		return die("pipe");

	if (!t2_open_hal(HAL_LIB, FINGERPRINT_HARDWARE_MODULE_ID, &hw))
		return die("cannot open the HAL");
	dev = (fingerprint_device_t *)hw;
	if (dev->set_notify(dev, notify))
		return die("set_notify failed");
	t2_mkdirs(HAL_DATA, 0700);
	if (dev->set_active_group(dev, GID, HAL_DATA))
		return die("set_active_group failed");
	event("screen_on");

	/*
	 * Leave without dev->common.close: the HAL's close crashes in its own
	 * threads (seen with t2-fp). The kernel ends the TEE session with us.
	 */
	if (!strcmp(op, "probe") || !strcmp(op, "open")) {
		say("UFF1 result 0 0");
		_exit(0);
	}
	if (!strcmp(op, "list"))
		_exit(do_list());
	if (!strcmp(op, "delete"))
		_exit(do_delete(fid));
	if (!strcmp(op, "enroll"))
		_exit(do_enroll());
	if (!strcmp(op, "verify"))
		_exit(do_verify());
	return die("unsupported operation");
}
