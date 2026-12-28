// Recording from native code: OpenSL ES into buffers, AAudio with a callback and without. The microphone of the tests has a tone of 440 Hz.
typedef unsigned u32;
typedef struct { unsigned count; int r[3]; } sem;
struct time { long s, ns; };
typedef u32 (**tab)();
int sem_init(sem *, int, unsigned), sem_post(sem *), sem_timedwait(sem *, const struct time *), clock_gettime(int, struct time *);
void *dlopen(const char *, int), *dlsym(void *, const char *);

static sem done;
static int wait() { struct time till; clock_gettime(0, &till); till.s += 5; return sem_timedwait(&done, &till); }
/// Does it cross zero as often as that tone does, and is it as loud?
static int tone(const short *v, int n, int step, int rate) { int k = 0, top = 0; for (int i = 1; i < n; i++) { if (v[(i - 1) * step] < 0 && v[i * step] >= 0) k++; if (v[i * step] > top) top = v[i * step]; } int want = 440 * n / rate; return k >= want - 2 && k <= want + 2 && top > 7300 && top < 8300; }

static short room[8][1600]; static int full;
static void filled(tab *q, void *context) { full++; if (full + 3 < 8) (*q)[0](q, room[full + 3], (u32)sizeof room[0]); if (full == 8) sem_post(&done); }
static int opensl(int allowed) {
    void *lib = dlopen("libOpenSLES.so", 2); if (!lib) return 100;
    u32 (*create)() = dlsym(lib, "slCreateEngine"); tab *o = 0, *e = 0, *r = 0, *rec = 0, *q = 0; u32 n = 0;
    if (create(&o, 0, 0, 0, 0, 0) != 0 || (*o)[0](o, 0) != 0 || (*o)[3](o, *(void **)dlsym(lib, "SL_IID_ENGINE"), &e) != 0) return 101;
    struct { u32 kind, dev, id; void *of; } mic = { 3, 1, 0xffffffff, 0 }; void *src[2] = { &mic, 0 };
    struct { u32 kind, n; } to = { 0x800007bd, 4 }; u32 pcm[7] = { 2, 1, 16000000, 16, 16, 4, 2 }; void *sink[2] = { &to, pcm };
    void *ids[1] = { *(void **)dlsym(lib, "SL_IID_ANDROIDSIMPLEBUFFERQUEUE") }; u32 need[1] = { 1 };
    n = (*e)[3](e, &r, src, sink, 1, ids, need);
    if (!allowed) return n != 0 || (*r)[0](r, 0) != 0 ? 0 : 1;
    if (n != 0 || !r || (*r)[0](r, 0) != 0) return 2;
    if ((*r)[3](r, *(void **)dlsym(lib, "SL_IID_RECORD"), &rec) != 0 || (*r)[3](r, ids[0], &q) != 0) return 3;
    sem_init(&done, 0, 0); full = 0; (*q)[3](q, filled, 0); for (int i = 0; i < 4; i++) if ((*q)[0](q, room[i], (u32)sizeof room[0]) != 0) return 4;
    if ((*rec)[0](rec, 3) != 0 || (*rec)[1](rec, &n) != 0 || n != 3) return 5;
    if (wait() != 0) return 6;
    if ((*rec)[3](rec, &n) != 0 || n < 790) return 7;
    if ((*rec)[0](rec, 1) != 0 || (*rec)[1](rec, &n) != 0 || n != 1) return 8;
    (*r)[6](r); (*o)[6](o);
    return tone(room[0], 8 * 1600, 1, 16000) ? 0 : 9;
}

static short got[48000]; static int have;
static int data(void *stream, void *user, void *d, int frames) { const float *v = d; for (int i = 0; i < frames && have < 9600; i++) got[have++] = v[i * 2] * 32767; if (have == 9600) { have++; sem_post(&done); return 1; } return have > 9600; }
static int aaudio(int allowed) {
    void *lib = dlopen("libaaudio.so", 2); if (!lib) return 200;
#define F(name) int (*name)() = dlsym(lib, "AAudio" #name); if (!name) return 201;
    F(_createStreamBuilder) F(StreamBuilder_setDirection) F(StreamBuilder_setSampleRate) F(StreamBuilder_setChannelCount) F(StreamBuilder_setFormat) F(StreamBuilder_openStream) F(StreamBuilder_delete) F(Stream_requestStart) F(Stream_requestStop) F(Stream_close) F(Stream_getSampleRate) F(Stream_getDirection) F(Stream_getState)
    int (*Stream_read)(void *, void *, int, long) = dlsym(lib, "AAudioStream_read"); void (*StreamBuilder_setDataCallback)(void *, void *, void *) = dlsym(lib, "AAudioStreamBuilder_setDataCallback"); long (*Stream_getFramesRead)(void *) = dlsym(lib, "AAudioStream_getFramesRead");
    void *b = 0, *s = 0;
    if (_createStreamBuilder(&b) != 0) return 202;
    StreamBuilder_setDirection(b, 1); StreamBuilder_setChannelCount(b, 1); StreamBuilder_setSampleRate(b, 44100); StreamBuilder_setFormat(b, 1);
    int r = StreamBuilder_openStream(b, &s);
    if (!allowed) { StreamBuilder_delete(b); return r != 0 ? 0 : 203; }
    if (r != 0 || Stream_getSampleRate(s) != 44100 || Stream_getDirection(s) != 1) return 204;
    if (Stream_requestStart(s) != 0) return 205;
    int n = 0; for (int k = 0; k < 20 && n < 22050; k++) { r = Stream_read(s, got + n, 22050 - n, 200000000L); if (r < 0) return 206; n += r; }
    if (n != 22050 || Stream_getFramesRead(s) != n || !tone(got, n, 1, 44100)) return 207;
    if (Stream_requestStop(s) != 0 || Stream_close(s) != 0) return 208;
    // as many as there are, given to a function
    StreamBuilder_setChannelCount(b, 2); StreamBuilder_setSampleRate(b, 48000); StreamBuilder_setFormat(b, 2); StreamBuilder_setDataCallback(b, data, 0); have = 0; sem_init(&done, 0, 0);
    if (StreamBuilder_openStream(b, &s) != 0 || Stream_requestStart(s) != 0 || wait() != 0 || !tone(got, 9600, 1, 48000)) return 209;
    r = Stream_close(s); StreamBuilder_delete(b); return r != 0 ? 210 : 0;
}
int Java_id_tinydroid_suite_Rekam_rekam(void **env, void *c, int allowed) { int r = opensl(allowed); return r != 0 ? r : aaudio(allowed); }
