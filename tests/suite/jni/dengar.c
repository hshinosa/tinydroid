// needs: libm.so
// A tone from native code, as games play one: AAudio with a function that fills buffers, OpenSL ES with a queue of them. Dengar.java records what the device plays.
typedef unsigned u32;
typedef u32 (**tab)();
void *dlopen(const char *, int), *dlsym(void *, const char *);
double sin(double);
static float wave[480]; static int at; static short room[2][441]; static void *stream; static tab *engine, *mix, *player;
static int fill(void *s, void *user, float *d, int n) { for (int i = 0; i < n; i++) d[i] = wave[at++ % 480]; return 0; }
static void more(tab *q, void *b) { (*q)[0](q, b, (u32)sizeof room[0]); }
/** Hundreds of Hz. `kind`: what it is for, an AAUDIO_USAGE_*, 0 to say nothing; `policy`: who may record it, an AAUDIO_ALLOW_CAPTURE_*, 0 to say nothing. 0, or what went wrong */
int Java_id_tinydroid_suite_Dengar_aaudio(void **env, void *c, int hz, int kind, int policy) {
    void *l = dlopen("libaaudio.so", 2); if (!l) return 1; void *b = 0;
#define F(ret, name, ...) ret (*name)(__VA_ARGS__) = dlsym(l, "AAudio" #name); if (!name) return 2;
    F(int, _createStreamBuilder, void **) F(void, StreamBuilder_setUsage, void *, int) F(void, StreamBuilder_setAllowedCapturePolicy, void *, int) F(void, StreamBuilder_setChannelCount, void *, int) F(void, StreamBuilder_setFormat, void *, int) F(void, StreamBuilder_setSampleRate, void *, int) F(void, StreamBuilder_setDataCallback, void *, void *, void *) F(int, StreamBuilder_openStream, void *, void **) F(int, StreamBuilder_delete, void *) F(int, Stream_requestStart, void *) F(int, Stream_getUsage, void *) F(int, Stream_getAllowedCapturePolicy, void *)
    for (int i = 0; i < 480; i++) wave[i] = 2500 / 32768.f * (float)sin(i * hz * 6.283185307179586 / 48000); at = 0;
    if (_createStreamBuilder(&b) != 0) return 3;
    StreamBuilder_setChannelCount(b, 1); StreamBuilder_setFormat(b, 2); StreamBuilder_setSampleRate(b, 48000); StreamBuilder_setDataCallback(b, fill, 0); if (kind) StreamBuilder_setUsage(b, kind); if (policy) StreamBuilder_setAllowedCapturePolicy(b, policy);
    int r = StreamBuilder_openStream(b, &stream); StreamBuilder_delete(b); if (r != 0) return 4;
    if (Stream_getUsage(stream) != (kind ? kind : 1) || Stream_getAllowedCapturePolicy(stream) != (policy ? policy : 1)) return 5;
    return Stream_requestStart(stream) != 0 ? 6 : 0;
}
/** `kind`: an SL_ANDROID_STREAM_*, below 0 to say nothing */
int Java_id_tinydroid_suite_Dengar_opensl(void **env, void *c, int hz, int kind) {
    void *l = dlopen("libOpenSLES.so", 2); if (!l) return 1; u32 (*create)() = dlsym(l, "slCreateEngine"); tab *e = 0, *p = 0, *q = 0, *k = 0;
#define I(name) *(void **)dlsym(l, "SL_IID_" #name)
    if (create(&engine, 0, 0, 0, 0, 0) != 0 || (*engine)[0](engine, 0) != 0 || (*engine)[3](engine, I(ENGINE), &e) != 0) return 2;
    if ((*e)[7](e, &mix, 0, 0, 0) != 0 || (*mix)[0](mix, 0) != 0) return 3;
    struct { u32 kind, n; } from = { 0x800007bd, 2 }; u32 pcm[7] = { 2, 1, 44100000, 16, 16, 4, 2 }; void *src[2] = { &from, pcm }; struct { u32 kind; void *mix; } to = { 4, mix }; void *sink[2] = { &to, 0 };
    void *ids[2] = { I(ANDROIDSIMPLEBUFFERQUEUE), I(ANDROIDCONFIGURATION) }; u32 need[2] = { 1, 1 };
    if ((*e)[2](e, &player, src, sink, 2, ids, need) != 0) return 4;
    if (kind >= 0 && ((*player)[3](player, ids[1], &k) != 0 || (*k)[0](k, "androidPlaybackStreamType", &kind, (u32)sizeof kind) != 0)) return 5;
    if ((*player)[0](player, 0) != 0 || (*player)[3](player, I(PLAY), &p) != 0 || (*player)[3](player, ids[0], &q) != 0) return 6;
    for (int i = 0; i < 882; i++) room[i / 441][i % 441] = (short)(2500 * sin(i * hz * 6.283185307179586 / 44100));
    (*q)[3](q, more, room[0]); (*q)[0](q, room[0], (u32)sizeof room[0]); (*q)[0](q, room[0], (u32)sizeof room[0]);
    return (*p)[0](p, 3) != 0 ? 7 : 0;
}
void Java_id_tinydroid_suite_Dengar_quiet(void **env, void *c) {
    if (stream) { void *l = dlopen("libaaudio.so", 2); int (*close)(void *) = dlsym(l, "AAudioStream_close"); close(stream); stream = 0; }
    if (player) { (*player)[6](player); (*mix)[6](mix); (*engine)[6](engine); player = 0; }
}
