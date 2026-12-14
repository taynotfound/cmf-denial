/*
 * cmf-btsco: Bluetooth call audio (HFP, mSBC) for the CMF Phone 1.
 *
 * MT6878's connsys does not send SCO voice over HCI: it puts the air packets
 * into SRAM that mtk-btcvsd-snd exposes as ALSA PCM "BTCVSD" (hw:0,6). The
 * packets are still mSBC encoded, as Android's audio HAL expects. This program
 * decodes and encodes them and offers PipeWire a sink and a source at 16 kHz.
 * WirePlumber's SCO offload mode (bluez5.hw-offload-sco) opens the SCO link
 * and routes the earbuds' nodes here.
 *
 * Capture from hw:0,6: 32-byte packets, 30 bytes of air data and a 16-bit
 * "valid" flag. Playback to hw:0,6: 60-byte packets, one mSBC frame each.
 * An mSBC frame: H2 header (0x01, 0x08/0x38/0xc8/0xf8), 57 bytes SBC, 1 pad.
 */
#include <alsa/asoundlib.h>
#include <pipewire/pipewire.h>
#include <pthread.h>
#include <sbc/sbc.h>
#include <spa/param/audio/format-utils.h>
#include <stdatomic.h>
#include <string.h>
#include <unistd.h>

#define PCM_DEV "hw:0,6"
#define RATE 16000
#define FRAME_SAMPLES 120		/* one mSBC frame, 7.5 ms */
#define AIR 60			/* mSBC frame on air, with header and pad */
#define RX_PKT 32		/* capture packet: 30 data + 2 flag */
#define RING (RATE / 5)		/* 200 ms */
#define PRIME (RATE / 12)	/* 83 ms: the PCM delivers in bursts of ~56 ms */

struct ring {
	pthread_mutex_t lock;
	int16_t buf[RING];
	unsigned r, n;
	int primed;
};

static struct ring rx_ring = { .lock = PTHREAD_MUTEX_INITIALIZER };	/* buds mic */
static struct ring tx_ring = { .lock = PTHREAD_MUTEX_INITIALIZER };	/* to buds */
static atomic_int active;
static int keep_open(void);
static struct pw_stream *sink, *source;
static int sink_on, source_on;

/* shortcut: on overflow the oldest samples go; no drift correction. Enough for calls. */
static void ring_put(struct ring *q, const int16_t *s, unsigned n)
{
	pthread_mutex_lock(&q->lock);
	for (unsigned i = 0; i < n; i++) {
		if (q->n == RING) {
			q->r = (q->r + 1) % RING;
			q->n--;
		}
		q->buf[(q->r + q->n++) % RING] = s[i];
	}
	pthread_mutex_unlock(&q->lock);
}

/*
 * Fills n samples, zeros where the ring runs dry; returns samples taken.
 * After running dry it waits for PRIME samples before giving any again:
 * handing out each burst as it came made a third of the stream zeros.
 */
static unsigned ring_get(struct ring *q, int16_t *s, unsigned n)
{
	unsigned got;

	pthread_mutex_lock(&q->lock);
	if (!q->primed && q->n >= PRIME)
		q->primed = 1;
	got = !q->primed ? 0 : n < q->n ? n : q->n;
	if (q->primed && got < n)
		q->primed = 0;
	for (unsigned i = 0; i < got; i++)
		s[i] = q->buf[(q->r + i) % RING];
	q->r = (q->r + got) % RING;
	q->n -= got;
	pthread_mutex_unlock(&q->lock);
	memset(s + got, 0, (n - got) * sizeof(*s));
	return got;
}

static void ring_clear(struct ring *q)
{
	pthread_mutex_lock(&q->lock);
	q->r = q->n = 0;
	q->primed = 0;
	pthread_mutex_unlock(&q->lock);
}

static int set_band_wb(void)
{
	snd_ctl_t *ctl;
	snd_ctl_elem_value_t *v;
	int err;

	if ((err = snd_ctl_open(&ctl, "hw:0", 0)) < 0)
		return err;
	snd_ctl_elem_value_alloca(&v);
	snd_ctl_elem_value_set_interface(v, SND_CTL_ELEM_IFACE_MIXER);
	snd_ctl_elem_value_set_name(v, "BTCVSD Band");
	snd_ctl_elem_value_set_enumerated(v, 0, 1);	/* WB */
	err = snd_ctl_elem_write(ctl, v);
	snd_ctl_close(ctl);
	return err;
}

static snd_pcm_t *open_pcm(snd_pcm_stream_t dir)
{
	snd_pcm_t *pcm;
	int err;

	if ((err = snd_pcm_open(&pcm, PCM_DEV, dir, 0)) < 0) {
		fprintf(stderr, "cmf-btsco: open %s: %s\n", PCM_DEV, snd_strerror(err));
		return NULL;
	}
	/* 240 frames = 480 bytes: 15 capture packets, 8 playback packets */
	err = snd_pcm_set_params(pcm, SND_PCM_FORMAT_S16_LE, SND_PCM_ACCESS_RW_INTERLEAVED,
				 1, RATE, 0, 60000);
	if (err < 0) {
		fprintf(stderr, "cmf-btsco: params: %s\n", snd_strerror(err));
		snd_pcm_close(pcm);
		return NULL;
	}
	/*
	 * Start at the first frame: the driver's copy waits for the BT interrupt,
	 * which only comes once the stream runs, and its playback ring (18 packets)
	 * is smaller than the default start threshold (the whole ALSA buffer).
	 */
	snd_pcm_sw_params_t *sw;
	snd_pcm_sw_params_alloca(&sw);
	if (snd_pcm_sw_params_current(pcm, sw) < 0 ||
	    snd_pcm_sw_params_set_start_threshold(pcm, sw, 1) < 0 ||
	    snd_pcm_sw_params(pcm, sw) < 0) {
		fprintf(stderr, "cmf-btsco: sw params failed\n");
		snd_pcm_close(pcm);
		return NULL;
	}
	return pcm;
}

static int is_h2(const uint8_t *p)
{
	return p[0] == 0x01 && (p[1] == 0x08 || p[1] == 0x38 || p[1] == 0xc8 || p[1] == 0xf8) &&
	       p[2] == 0xad;
}

static void *rx_thread(void *arg)
{
	uint8_t raw[480], acc[2 * AIR + 480];
	unsigned alen = 0;
	int16_t pcm[FRAME_SAMPLES];
	sbc_t sbc;

	(void)arg;
	for (;;) {
		snd_pcm_t *p;

		while (!atomic_load(&active))
			usleep(50000);
		if (!(p = open_pcm(SND_PCM_STREAM_CAPTURE))) {
			sleep(1);
			continue;
		}
		sbc_init_msbc(&sbc, 0);
		alen = 0;
		unsigned frames = 0;
		fprintf(stderr, "cmf-btsco: call audio open\n");
		while (keep_open()) {
			snd_pcm_sframes_t n = snd_pcm_readi(p, raw, sizeof(raw) / 2);
			int valid = 1;

			if (n < 0) {
				/* no SCO link yet: the driver times out; try again */
				if (snd_pcm_recover(p, n, 1) < 0)
					break;
				continue;
			}
			for (unsigned i = 0; i + RX_PKT <= (unsigned)n * 2; i += RX_PKT) {
				memcpy(acc + alen, raw + i, RX_PKT - 2);
				alen += RX_PKT - 2;
				valid &= raw[i + RX_PKT - 2] | raw[i + RX_PKT - 1] ? 1 : 0;
			}
			while (alen >= AIR) {
				size_t written = 0;

				if (!is_h2(acc)) {
					memmove(acc, acc + 1, --alen);
					continue;
				}
				if (!valid ||
				    sbc_decode(&sbc, acc + 2, AIR - 3, pcm, sizeof(pcm), &written) < 0 ||
				    written != sizeof(pcm))
					memset(pcm, 0, sizeof(pcm));
				if (frames++ == 0)
					fprintf(stderr, "cmf-btsco: first mSBC frame from the earbuds\n");
				ring_put(&rx_ring, pcm, FRAME_SAMPLES);
				memmove(acc, acc + AIR, alen -= AIR);
			}
		}
		sbc_finish(&sbc);
		snd_pcm_close(p);
		ring_clear(&rx_ring);
		fprintf(stderr, "cmf-btsco: call audio closed, %u frames\n", frames);
	}
	return NULL;
}

static void *tx_thread(void *arg)
{
	static const uint8_t h2[4] = { 0x08, 0x38, 0xc8, 0xf8 };
	uint8_t out[8 * AIR];
	int16_t pcm[FRAME_SAMPLES];
	unsigned seq = 0;
	sbc_t sbc;

	(void)arg;
	for (;;) {
		snd_pcm_t *p;

		while (!atomic_load(&active))
			usleep(50000);
		if (set_band_wb() < 0)
			fprintf(stderr, "cmf-btsco: cannot set BTCVSD Band\n");
		if (!(p = open_pcm(SND_PCM_STREAM_PLAYBACK))) {
			sleep(1);
			continue;
		}
		sbc_init_msbc(&sbc, 0);
		while (keep_open()) {
			snd_pcm_sframes_t n;

			for (unsigned f = 0; f < 8; f++) {
				uint8_t *a = out + f * AIR;
				ssize_t enc = 0;

				ring_get(&tx_ring, pcm, FRAME_SAMPLES);
				a[0] = 0x01;
				a[1] = h2[seq++ % 4];
				if (sbc_encode(&sbc, pcm, sizeof(pcm), a + 2, AIR - 3, &enc) < 0)
					memset(a + 2, 0, AIR - 3);
				a[AIR - 1] = 0;
			}
			n = snd_pcm_writei(p, out, sizeof(out) / 2);
			if (n < 0 && snd_pcm_recover(p, n, 1) < 0)
				break;
		}
		sbc_finish(&sbc);
		snd_pcm_drop(p);
		snd_pcm_close(p);
		ring_clear(&tx_ring);
	}
	return NULL;
}

static void on_sink_process(void *data)
{
	struct pw_buffer *b = pw_stream_dequeue_buffer(sink);

	(void)data;
	if (!b)
		return;
	struct spa_data *d = &b->buffer->datas[0];
	if (d->data && d->chunk)
		ring_put(&tx_ring, SPA_PTROFF(d->data, d->chunk->offset, int16_t),
			 d->chunk->size / sizeof(int16_t));
	pw_stream_queue_buffer(sink, b);
}

static void on_source_process(void *data)
{
	struct pw_buffer *b = pw_stream_dequeue_buffer(source);

	(void)data;
	if (!b)
		return;
	struct spa_data *d = &b->buffer->datas[0];
	unsigned n = d->maxsize / sizeof(int16_t);

	if (b->requested && b->requested < n)
		n = b->requested;
	if (d->data) {
		ring_get(&rx_ring, d->data, n);
		d->chunk->offset = 0;
		d->chunk->stride = sizeof(int16_t);
		d->chunk->size = n * sizeof(int16_t);
	}
	pw_stream_queue_buffer(source, b);
}

static void update_active(void)
{
	atomic_store(&active, sink_on || source_on);
}

/* active, or was within the last second: rides over brief pauses in the graph */
static int keep_open(void)
{
	static struct timespec last;
	struct timespec now;

	clock_gettime(CLOCK_MONOTONIC, &now);
	if (atomic_load(&active)) {
		last = now;
		return 1;
	}
	return now.tv_sec - last.tv_sec < 1 ||
	       (now.tv_sec - last.tv_sec == 1 && now.tv_nsec < last.tv_nsec);
}

static void on_sink_state(void *data, enum pw_stream_state old, enum pw_stream_state state,
			  const char *error)
{
	(void)data, (void)old, (void)error;
	sink_on = state == PW_STREAM_STATE_STREAMING;
	update_active();
}

static void on_source_state(void *data, enum pw_stream_state old, enum pw_stream_state state,
			    const char *error)
{
	(void)data, (void)old, (void)error;
	source_on = state == PW_STREAM_STATE_STREAMING;
	update_active();
}

static const struct pw_stream_events sink_events = {
	PW_VERSION_STREAM_EVENTS,
	.state_changed = on_sink_state,
	.process = on_sink_process,
};

static const struct pw_stream_events source_events = {
	PW_VERSION_STREAM_EVENTS,
	.state_changed = on_source_state,
	.process = on_source_process,
};

static struct pw_stream *make_stream(struct pw_loop *loop, const char *name, const char *desc,
				     const char *class, enum spa_direction dir,
				     const struct pw_stream_events *ev)
{
	uint8_t buf[256];
	struct spa_pod_builder b = SPA_POD_BUILDER_INIT(buf, sizeof(buf));
	const struct spa_pod *params[1];
	struct pw_stream *s;

	s = pw_stream_new_simple(loop, name,
				 pw_properties_new(PW_KEY_MEDIA_TYPE, "Audio",
						   PW_KEY_MEDIA_CLASS, class,
						   PW_KEY_NODE_NAME, name,
						   PW_KEY_NODE_DESCRIPTION, desc,
						   PW_KEY_PRIORITY_SESSION, "1",
						   "node.pause-on-idle", "true",
						   NULL),
				 ev, NULL);
	params[0] = spa_format_audio_raw_build(&b, SPA_PARAM_EnumFormat,
			&SPA_AUDIO_INFO_RAW_INIT(.format = SPA_AUDIO_FORMAT_S16_LE,
						 .rate = RATE, .channels = 1,
						 .position = { SPA_AUDIO_CHANNEL_MONO }));
	pw_stream_connect(s, dir, PW_ID_ANY,
			  PW_STREAM_FLAG_MAP_BUFFERS | PW_STREAM_FLAG_RT_PROCESS, params, 1);
	return s;
}

int main(int argc, char **argv)
{
	struct pw_main_loop *ml;
	pthread_t t;

	pw_init(&argc, &argv);
	ml = pw_main_loop_new(NULL);
	sink = make_stream(pw_main_loop_get_loop(ml), "cmf-btsco.sink",
			   "Bluetooth call link (out)", "Audio/Sink", PW_DIRECTION_INPUT,
			   &sink_events);
	source = make_stream(pw_main_loop_get_loop(ml), "cmf-btsco.source",
			     "Bluetooth call link (in)", "Audio/Source", PW_DIRECTION_OUTPUT,
			     &source_events);
	pthread_create(&t, NULL, rx_thread, NULL);
	pthread_create(&t, NULL, tx_thread, NULL);
	pw_main_loop_run(ml);
	return 0;
}
