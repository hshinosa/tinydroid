// libcamera2ndk as open-source code uses it, on a thread that Java knows nothing of: pictures into AImageReaders (as the camera of OpenCV does), into the windows of a TextureView and of a SurfaceView, and a photo.
typedef unsigned char u8; typedef unsigned u32; typedef long i64;
void *dlopen(const char *, int), *dlsym(void *, const char *);
int strcmp(const char *, const char *), pthread_create(void *, void *, void *(*)(void *), void *), pthread_join(long, void **), usleep(u32), gettid(void), abs(int);
int sem_init(void *, int, unsigned), sem_post(void *);
#define F(ret, name, ...) ret (*name)(__VA_ARGS__) = dlsym(m, #name); if (!name) return (void *)(10000l + __LINE__)
#define OK(x) do { if (!(x)) return (void *)(long)__LINE__; } while (0)
/// Until something is so, at most ten seconds
#define UNTIL(x) do { int n_ = 0; while (!(x)) { if (n_++ > 2000) return (void *)(long)__LINE__; usleep(5000); } } while (0)
typedef struct { int n; const char **id; } ids;
typedef struct { u32 tag; u8 type; u32 n; union { const u8 *b; const int *i; const i64 *l; const float *f; } d; } entry;
typedef struct { void *x; void (*free)(void *, const char *), (*taken)(void *, const char *); } avail;
typedef struct { avail a; void (*rights)(void *); void (*part)(void *, const char *, const char *), (*nopart)(void *, const char *, const char *); void *more[4]; } avail_ex;
typedef struct { void *x; void (*gone)(void *, void *), (*error)(void *, void *, int); } device_cb;
typedef struct { void *x; void (*closed)(void *, void *), (*ready)(void *, void *), (*active)(void *, void *); } session_cb;
typedef struct { i64 frame; int why, seq; _Bool image; } failure;
typedef struct { void *x; void (*started)(void *, void *, const void *, i64), (*partial)(void *, void *, void *, const void *), (*done)(void *, void *, void *, const void *), (*failed)(void *, void *, void *, failure *), (*all)(void *, void *, int, i64), (*none)(void *, void *, int), (*lost)(void *, void *, void *, void *, i64); } capture_cb;
typedef struct { void *x; void (*started)(void *, void *, const void *, i64), (*partial)(void *, void *, void *, const void *), (*done)(void *, void *, void *, const void *, unsigned long, const char **, const void **), (*failed)(void *, void *, void *, void *), (*all)(void *, void *, int, i64), (*none)(void *, void *, int), (*lost)(void *, void *, void *, void *, i64); } logical_cb;

// what was heard so far, and on which threads
static volatile int thread, others, active, ready, closed, gone, error, started, done, failed, flushed, all, none, last_all, last_none, bad, freed, taken, jpegs, heard, logical;
static volatile i64 begun, stamp, end; static void *volatile whose, *volatile which; static int ae, turn;
static void *context;
static int (*Entry)(const void *, u32, entry *); static int (*User)(const void *, void **);
static void here(void *x) { int t = gettid(); if (!thread) thread = t; if (thread != t) others++; if (x != &context) bad++; }
static void on_free(void *x, const char *id) { if (x != &context || id[1]) bad++; freed |= 1 << (id[0] - '0'); }
static void on_taken(void *x, const char *id) { if (x != &context || id[1]) bad++; taken |= 1 << (id[0] - '0'); }
static void on_rights(void *x) { }
static void on_gone(void *x, void *d) { here(x); which = d; gone++; }
static void on_error(void *x, void *d, int e) { here(x); which = d; error = e; }
static void on_closed(void *x, void *s) { if (x != &context) bad++; whose = s; closed++; }
static void on_ready(void *x, void *s) { here(x); whose = s; ready++; }
static void on_active(void *x, void *s) { here(x); whose = s; active++; }
static void on_start(void *x, void *s, const void *r, i64 at) { here(x); void *u = 0; if (User(r, &u) != 0 || u != &turn || s != whose) bad++; begun = at; started++; }
static void on_done(void *x, void *s, void *r, const void *m) {
    here(x); entry e; if (Entry(m, 0xe0010, &e) != 0 || e.type != 3 || e.n != 1 || *e.d.l != begun) bad++; stamp = begun;
    if (Entry(m, 0x1001f, &e) != 0 || e.type != 0) bad++; else ae = *e.d.b; if (Entry(m, 0x70003, &e) != 0 || e.type != 1) bad++; else turn = *e.d.i; done++;
}
static void on_failed(void *x, void *s, void *r, failure *f) { here(x); failed++; if (f->why == 0 && !f->image) flushed++; }
static void on_all(void *x, void *s, int n, i64 frame) { here(x); last_all = n; end = frame; all++; }
static void on_none(void *x, void *s, int n) { here(x); last_none = n; none++; }
static void on_parts(void *x, void *s, void *r, const void *m, unsigned long n, const char **id, const void **p) { if (n) bad++; else logical++; on_done(x, s, r, m); }
static void on_image(void *x, void *r) { if (x != &context) bad++; heard++; }

static const char *id; static void *tex, *view; static volatile int go;
static void *manager(void *m) { F(void *, ACameraManager_create, void); return ACameraManager_create(); }
/// Without permission there are cameras to be seen, but none to be opened
static void *denied(void *x) {
    void *m = dlopen("libcamera2ndk.so", 2); OK(m); void *g = manager(m); OK(g); F(int, ACameraManager_getCameraIdList, void *, ids **); F(void, ACameraManager_deleteCameraIdList, ids *); F(int, ACameraManager_openCamera, void *, const char *, device_cb *, void **); F(void, ACameraManager_delete, void *);
    ids *l = 0; OK(ACameraManager_getCameraIdList(g, &l) == 0 && l->n == 2 && !strcmp(l->id[0], "0") && !strcmp(l->id[1], "1")); ACameraManager_deleteCameraIdList(l);
    device_cb cb = { &context, on_gone, on_error }; void *d = 0; OK(ACameraManager_openCamera(g, "0", &cb, &d) == -10013 && !d); OK(ACameraManager_openCamera(g, "7", &cb, &d) == -10001); OK(ACameraManager_openCamera(g, "0", 0, &d) == -10001); ACameraManager_delete(g); return 0;
}
/// The colour at a place of a picture with three planes: r, g, b, or w for grey
typedef struct { u8 *p[3]; int row[3], step[3], len[3]; } planes;
static char colour(planes *p, int x, int y) { int u = p->p[1][y / 2 * p->row[1] + x / 2 * p->step[1]], v = p->p[2][y / 2 * p->row[2] + x / 2 * p->step[2]]; return abs(u - 128) < 6 && abs(v - 128) < 6 ? 'w' : v > 240 && abs(u - 85) < 8 ? 'r' : u > 240 && abs(v - 107) < 8 ? 'b' : abs(u - 44) < 8 && abs(v - 21) < 8 ? 'g' : '?'; }

static void *shoot(void *x) {
    void *m = dlopen("libmediandk.so", 2); OK(m);
    F(int, AImageReader_new, int, int, int, int, void **); F(void, AImageReader_delete, void *); F(int, AImageReader_getWindow, void *, void **); F(int, AImageReader_setImageListener, void *, void *); F(int, AImageReader_acquireLatestImage, void *, void **); F(int, AImageReader_acquireNextImage, void *, void **);
    F(void, AImage_delete, void *); F(int, AImage_getFormat, void *, int *); F(int, AImage_getWidth, void *, int *); F(int, AImage_getHeight, void *, int *); F(int, AImage_getTimestamp, void *, i64 *); F(int, AImage_getNumberOfPlanes, void *, int *); F(int, AImage_getCropRect, void *, int *); F(int, AImage_getHardwareBuffer, void *, void **);
    F(int, AImage_getPlanePixelStride, void *, int, int *); F(int, AImage_getPlaneRowStride, void *, int, int *); F(int, AImage_getPlaneData, void *, int, u8 **, int *);
    m = dlopen("libcamera2ndk.so", 2); OK(m); void *g = manager(m); OK(g);
    F(int, ACameraManager_getCameraCharacteristics, void *, const char *, void **); F(int, ACameraManager_openCamera, void *, const char *, device_cb *, void **); F(void, ACameraManager_delete, void *); F(int, ACameraManager_registerAvailabilityCallback, void *, avail *); F(int, ACameraManager_unregisterAvailabilityCallback, void *, avail *); F(int, ACameraManager_registerExtendedAvailabilityCallback, void *, avail_ex *); F(int, ACameraManager_unregisterExtendedAvailabilityCallback, void *, avail_ex *);
    F(int, ACameraMetadata_getConstEntry, const void *, u32, entry *); F(int, ACameraMetadata_getAllTags, const void *, int *, const u32 **); F(void *, ACameraMetadata_copy, const void *); F(void, ACameraMetadata_free, void *); F(_Bool, ACameraMetadata_isLogicalMultiCamera, const void *, unsigned long *, const char ***);
    F(int, ACameraDevice_close, void *); F(const char *, ACameraDevice_getId, void *); F(int, ACameraDevice_createCaptureRequest, void *, int, void **); F(int, ACameraDevice_createCaptureRequest_withPhysicalIds, void *, int, ids *, void **); F(int, ACameraDevice_createCaptureSession, void *, void *, session_cb *, void **); F(int, ACameraDevice_createCaptureSessionWithSessionParameters, void *, void *, void *, session_cb *, void **); F(int, ACameraDevice_isSessionConfigurationSupported, void *, void *);
    F(int, ACaptureSessionOutputContainer_create, void **); F(void, ACaptureSessionOutputContainer_free, void *); F(int, ACaptureSessionOutputContainer_add, void *, void *); F(int, ACaptureSessionOutputContainer_remove, void *, void *); F(int, ACaptureSessionOutput_create, void *, void **); F(int, ACaptureSessionSharedOutput_create, void *, void **); F(int, ACaptureSessionSharedOutput_add, void *, void *); F(int, ACaptureSessionSharedOutput_remove, void *, void *); F(int, ACaptureSessionPhysicalOutput_create, void *, const char *, void **); F(void, ACaptureSessionOutput_free, void *);
    F(int, ACameraOutputTarget_create, void *, void **); F(void, ACameraOutputTarget_free, void *); F(int, ACaptureRequest_addTarget, void *, void *); F(int, ACaptureRequest_removeTarget, void *, void *); F(int, ACaptureRequest_getConstEntry, void *, u32, entry *); F(int, ACaptureRequest_getAllTags, void *, int *, const u32 **); F(int, ACaptureRequest_setEntry_u8, void *, u32, u32, const u8 *); F(int, ACaptureRequest_setEntry_i32, void *, u32, u32, const int *); F(int, ACaptureRequest_setEntry_physicalCamera_i32, void *, const char *, u32, u32, const int *); F(int, ACaptureRequest_setEntry_float, void *, u32, u32, const float *); F(int, ACaptureRequest_setUserContext, void *, void *); F(int, ACaptureRequest_getUserContext, const void *, void **); F(void *, ACaptureRequest_copy, void *); F(void, ACaptureRequest_free, void *);
    F(void, ACameraCaptureSession_close, void *); F(int, ACameraCaptureSession_getDevice, void *, void **); F(int, ACameraCaptureSession_capture, void *, capture_cb *, int, void **, int *); F(int, ACameraCaptureSession_setRepeatingRequest, void *, capture_cb *, int, void **, int *); F(int, ACameraCaptureSession_logicalCamera_capture, void *, logical_cb *, int, void **, int *); F(int, ACameraCaptureSession_stopRepeating, void *); F(int, ACameraCaptureSession_abortCaptures, void *); F(int, ACameraCaptureSession_updateSharedOutput, void *, void *);
    Entry = ACameraMetadata_getConstEntry; User = ACaptureRequest_getUserContext; thread = others = active = ready = closed = gone = error = started = done = failed = flushed = all = none = bad = freed = taken = heard = logical = 0; int front = id[0] == '1', n = 0, k = 0;

    // what it can do
    void *c = 0; entry e; const u32 *tags = 0; OK(ACameraManager_getCameraCharacteristics(g, "9", &c) == -10001); OK(ACameraManager_getCameraCharacteristics(g, id, &c) == 0 && c); void *c2 = ACameraMetadata_copy(c); ACameraMetadata_free(c); c = c2;
    OK(ACameraMetadata_getConstEntry(c, 0x80005, &e) == 0 && e.tag == 0x80005 && e.type == 0 && e.n == 1 && *e.d.b == !front); OK(ACameraMetadata_getConstEntry(c, 0xe000e, &e) == 0 && e.type == 1 && *e.d.i == (front ? 270 : 90)); OK(ACameraMetadata_getConstEntry(c, 0xf0003, &e) == -10004);
    OK(ACameraMetadata_getConstEntry(c, 0xd000a, &e) == 0 && e.type == 1 && e.n % 4 == 0); int yuv = 0, jpeg = 0, opaque = 0; for (u32 i = 0; i < e.n; i += 4) { OK(e.d.i[i + 3] == 0); if (e.d.i[i + 1] == 640 && e.d.i[i + 2] == 480) { yuv += e.d.i[i] == 35; jpeg += e.d.i[i] == 256; opaque += e.d.i[i] == 34; } } OK(yuv == 1 && jpeg == 1 && opaque == 1);
    OK(ACameraMetadata_getConstEntry(c, 0xd000b, &e) == 0 && e.type == 3); jpeg = 0; for (u32 i = 0; i < e.n; i += 4) jpeg += e.d.l[i] == 256 && e.d.l[i + 1] == 640 && e.d.l[i + 2] == 480 && e.d.l[i + 3] == 33333333; OK(jpeg == 1);
    OK(ACameraMetadata_getAllTags(c, &n, &tags) == 0 && n > 40); for (int i = 0; i < n; i++) { k += tags[i] == 0x80005; OK(ACameraMetadata_getConstEntry(c, tags[i], &e) == 0 && e.n > 0); } OK(k == 1); unsigned long parts = 0; const char **names = 0; OK(!ACameraMetadata_isLogicalMultiCamera(c, &parts, &names)); ACameraMetadata_free(c);

    // both cameras are free until this one is opened
    avail a = { &context, on_free, on_taken }, wrong = { &context, on_free, 0 }; OK(ACameraManager_registerAvailabilityCallback(g, &wrong) == -10001); OK(ACameraManager_registerAvailabilityCallback(g, &a) == 0); UNTIL(freed == 3); OK(!taken);
    device_cb dcb = { &context, on_gone, on_error }; void *d = 0; OK(ACameraManager_openCamera(g, id, &dcb, &d) == 0 && d); OK(!strcmp(ACameraDevice_getId(d), id)); UNTIL(taken == 1 << front); OK(ACameraManager_unregisterAvailabilityCallback(g, &a) == 0); freed = 0;
    avail_ex ax = { a, on_rights }; OK(ACameraManager_registerExtendedAvailabilityCallback(g, &ax) == 0); UNTIL(freed == 1 << !front); OK(ACameraManager_unregisterExtendedAvailabilityCallback(g, &ax) == 0);

    // as OpenCV begins: a reader for YUV with a listener, its window as an output and as a target
    void *r = 0, *j = 0, *w = 0, *jw = 0, *box = 0, *out = 0, *jout = 0, *t = 0, *jt = 0, *q = 0, *jq = 0, *s = 0; struct { void *x; void *f; } il = { &context, on_image };
    OK(AImageReader_new(640, 480, 35, 4, &r) == 0 && AImageReader_setImageListener(r, &il) == 0 && AImageReader_getWindow(r, &w) == 0); OK(AImageReader_new(1280, 720, 256, 2, &j) == 0 && AImageReader_getWindow(j, &jw) == 0);
    OK(ACaptureSessionOutputContainer_create(&box) == 0 && ACaptureSessionOutput_create(w, &out) == 0 && ACaptureSessionOutputContainer_add(box, out) == 0 && ACaptureSessionOutput_create(jw, &jout) == 0 && ACaptureSessionOutputContainer_add(box, jout) == 0); OK(ACaptureSessionOutput_create(0, &out) == -10001); OK(ACaptureSessionSharedOutput_add(out, jw) == -10008);
    OK(ACameraDevice_createCaptureRequest(d, 1, &q) == 0 && q); OK(ACameraDevice_createCaptureRequest(d, 9, &jq) == -10001); OK(ACameraDevice_createCaptureRequest(d, 6, &jq) == -10001); ids nobody = { 0, 0 }; OK(ACameraDevice_createCaptureRequest_withPhysicalIds(d, 2, &nobody, &jq) == 0); const char *some[] = { "5" }; ids one = { 1, some }; void *no = 0; OK(ACameraDevice_createCaptureRequest_withPhysicalIds(d, 2, &one, &no) == -10001 && !no);
    OK(ACameraOutputTarget_create(w, &t) == 0 && ACaptureRequest_addTarget(q, t) == 0 && ACaptureRequest_addTarget(q, t) == 0); OK(ACameraOutputTarget_create(jw, &jt) == 0 && ACaptureRequest_addTarget(jq, jt) == 0); OK(ACaptureRequest_setUserContext(q, &turn) == 0 && ACaptureRequest_setUserContext(jq, &turn) == 0);
    // what a request may say, and what not
    int deg = front ? 270 : 90, fps[2] = { 15, 30 }, set = 0; u8 quality = 90, af = 0; float near = 1; OK(ACaptureRequest_setEntry_i32(jq, 0x70003, 1, &deg) == 0 && ACaptureRequest_setEntry_u8(jq, 0x70004, 1, &quality) == 0); OK(ACaptureRequest_getConstEntry(jq, 0x70003, &e) == 0 && e.type == 1 && *e.d.i == deg);
    OK(ACaptureRequest_setEntry_u8(q, 0x70003, 1, &quality) == -10001); OK(ACaptureRequest_setEntry_i32(q, 0xe000e, 1, &deg) == -10001); OK(ACaptureRequest_setEntry_i32(q, 0x10005, 2, fps) == 0 && ACaptureRequest_setEntry_u8(q, 0x10007, 1, &af) == 0 && ACaptureRequest_setEntry_float(q, 0x1002f, 1, &near) == 0); OK(ACaptureRequest_setEntry_physicalCamera_i32(q, "5", 0x70003, 1, &deg) == -10001);
    OK(ACaptureRequest_getAllTags(q, &n, &tags) == 0 && n > 10); for (int i = 0; i < n; i++) set |= tags[i] == 0x10005; OK(set); OK(ACaptureRequest_setEntry_float(q, 0x1002f, 0, 0) == 0 && ACaptureRequest_getConstEntry(q, 0x1002f, &e) == -10004);

    session_cb scb = { &context, on_closed, on_ready, on_active }; capture_cb cb = { &context, on_start, 0, on_done, on_failed, on_all, on_none, 0 }; int seq = -7, seq2 = -7;
    OK(ACameraDevice_createCaptureSession(d, box, 0, &s) == -10001); OK(ACameraDevice_isSessionConfigurationSupported(d, box) == 0); OK(ACameraDevice_createCaptureSession(d, box, &scb, &s) == 0 && s); void *back = 0; OK(ACameraCaptureSession_getDevice(s, &back) == 0 && back == d); OK(ACameraCaptureSession_capture(s, &cb, 0, &q, 0) == -10001);
    OK(ACameraCaptureSession_setRepeatingRequest(s, &cb, 1, &q, &seq) == 0 && seq >= 0); UNTIL(done >= 3); OK(active == 1 && !ready && whose == s && ae == 2);
    // the pictures are there with the times that the results have, and lie as the sensor sees them
    int seen = 0; i64 before = 0;
    for (int i = 0; i < 2000 && seen < 5; i++) {
        void *p = 0; int v = 0, h = 0, f = 0, crop[4] = { 1, 1, 1, 1 }; i64 at = 0; void *hard = 0; int got = seen & 1 ? AImageReader_acquireLatestImage(r, &p) : AImageReader_acquireNextImage(r, &p); if (got == -30001) { OK(!p); usleep(5000); continue; } OK(got == 0 && p);
        OK(AImage_getWidth(p, &v) == 0 && AImage_getHeight(p, &h) == 0 && AImage_getFormat(p, &f) == 0 && v == 640 && h == 480 && f == 35); OK(AImage_getCropRect(p, crop) == 0 && !crop[0] && !crop[1] && crop[2] == 640 && crop[3] == 480); OK(AImage_getTimestamp(p, &at) == 0 && at > before && at <= begun); before = at; OK(AImage_getNumberOfPlanes(p, &n) == 0 && n == 3);
        planes z; for (int k = 0; k < 3; k++) OK(AImage_getPlaneData(p, k, &z.p[k], &z.len[k]) == 0 && AImage_getPlaneRowStride(p, k, &z.row[k]) == 0 && AImage_getPlanePixelStride(p, k, &z.step[k]) == 0 && z.len[k] >= z.row[k] * (k ? 239 : 479)); OK(z.step[0] == 1 && z.step[1] == z.step[2] && AImage_getPlaneData(p, 3, &z.p[0], &z.len[0]) == -10004);
        const char *want = front ? "brwg" : "gwrb"; for (int k = 0; k < 4; k++) OK(colour(&z, k & 1 ? 500 : 100, k & 2 ? 400 : 100) == want[k]); OK(AImage_getHardwareBuffer(p, &hard) == 0 && hard); AImage_delete(p); seen++;
    }
    OK(seen == 5 && heard > 0);
    // a photo while the preview goes on, as ndk-samples does: it has its own number, and ends by itself
    k = all; OK(ACameraCaptureSession_capture(s, &cb, 1, &jq, &seq2) == 0 && seq2 > seq); void *p = 0; UNTIL(AImageReader_acquireLatestImage(j, &p) == 0); u8 *b = 0; int len = 0; OK(AImage_getFormat(p, &n) == 0 && n == 256 && AImage_getNumberOfPlanes(p, &n) == 0 && n == 1); OK(AImage_getPlaneData(p, 0, &b, &len) == 0 && len > 1000 && b[0] == 0xff && b[1] == 0xd8 && b[len - 2] == 0xff && b[len - 1] == 0xd9); AImage_delete(p);
    UNTIL(all == k + 1); OK(last_all == seq2 && end > 0);
    // others may hear in the way that cameras of several cameras need
    logical_cb lcb = { &context, on_start, 0, on_parts, 0, on_all, on_none, 0 }; OK(ACameraCaptureSession_logicalCamera_capture(s, &lcb, 1, &q, &seq2) == 0); UNTIL(logical == 1); while (AImageReader_acquireNextImage(r, &p) == 0) AImage_delete(p);
    // it stops, and rests; a request for a window that is not there is refused
    k = all; OK(ACameraCaptureSession_stopRepeating(s) == 0); UNTIL(all > k && ready == 1); OK(last_all == seq && ACameraCaptureSession_stopRepeating(s) == 0);
    void *copy = ACaptureRequest_copy(q); OK(copy); OK(ACaptureRequest_removeTarget(copy, t) == 0 && ACameraCaptureSession_capture(s, &cb, 1, &copy, 0) == -10001); void *far = 0, *fw = 0, *ft = 0; OK(AImageReader_new(320, 240, 34, 2, &far) == 0 && AImageReader_getWindow(far, &fw) == 0 && ACameraOutputTarget_create(fw, &ft) == 0 && ACaptureRequest_addTarget(copy, ft) == 0 && ACameraCaptureSession_capture(s, &cb, 1, &copy, 0) == -10001);
    // what is thrown away says so
    void *many[20]; for (int i = 0; i < 20; i++) many[i] = q; while (AImageReader_acquireNextImage(r, &p) == 0) AImage_delete(p); int was = done; k = all; OK(ACameraCaptureSession_capture(s, &cb, 20, many, &seq2) == 0); OK(ACameraCaptureSession_abortCaptures(s) == 0); UNTIL(all == k + 1 && ready >= 2); OK(done - was + failed == 20 && failed > 10 && flushed == failed && last_all == seq2); while (AImageReader_acquireNextImage(r, &p) == 0) AImage_delete(p);

    // another session: the windows of two views share an output, and a reader without planes. The one before can do nothing any more, and says goodbye when it is closed
    void *box2 = 0, *sh = 0, *fo = 0, *s2 = 0, *vq = 0, *tt = 0, *vt = 0; OK(ACaptureSessionOutputContainer_create(&box2) == 0 && ACaptureSessionSharedOutput_create(tex, &sh) == 0 && ACaptureSessionSharedOutput_add(sh, tex) == -10001 && ACaptureSessionSharedOutput_add(sh, view) == 0 && ACaptureSessionSharedOutput_remove(sh, view) == 0 && ACaptureSessionSharedOutput_remove(sh, view) == -10001 && ACaptureSessionSharedOutput_add(sh, view) == 0);
    OK(ACaptureSessionOutput_create(fw, &fo) == 0 && ACaptureSessionOutputContainer_add(box2, sh) == 0 && ACaptureSessionOutputContainer_add(box2, jout) == 0 && ACaptureSessionOutputContainer_remove(box2, jout) == 0 && ACaptureSessionOutputContainer_add(box2, fo) == 0); OK(ACameraDevice_createCaptureRequest(d, 3, &vq) == 0 && ACameraOutputTarget_create(tex, &tt) == 0 && ACameraOutputTarget_create(view, &vt) == 0); OK(ACaptureRequest_addTarget(vq, tt) == 0 && ACaptureRequest_addTarget(vq, vt) == 0 && ACaptureRequest_addTarget(vq, ft) == 0 && ACaptureRequest_setUserContext(vq, &turn) == 0);
    OK(ACameraDevice_createCaptureSessionWithSessionParameters(d, box2, vq, &scb, &s2) == 0 && s2 != s); seq2 = 5; OK(ACameraCaptureSession_capture(s, &cb, 1, &q, &seq2) == -10007 && seq2 == -1 && ACameraCaptureSession_getDevice(s, &back) == -10007 && ACameraCaptureSession_stopRepeating(s) == -10007); OK(!closed); ACameraCaptureSession_close(s); UNTIL(closed == 1);
    active = ready = 0; whose = s2;
    OK(ACameraCaptureSession_updateSharedOutput(s2, fo) == -10008); OK(ACameraCaptureSession_updateSharedOutput(s2, sh) == 0);
    OK(ACameraCaptureSession_setRepeatingRequest(s2, &cb, 1, &vq, &seq) == 0);
    UNTIL(AImageReader_acquireNextImage(far, &p) == 0);
    OK(AImage_getFormat(p, &n) == 0 && n == 34 && AImage_getHardwareBuffer(p, &back) == 0 && back); u8 *hidden = 0;
    OK(AImage_getPlaneData(p, 0, &hidden, &n) != 0); AImage_delete(p);
    go = 2; while (go == 2) { while (AImageReader_acquireNextImage(far, &p) == 0) AImage_delete(p); usleep(5000); }
    // everything goes in the order in which a phone's code lets it go; after this nobody says anything
    k = closed; OK(ACameraCaptureSession_stopRepeating(s2) == 0); ACameraCaptureSession_close(s2); OK(ACameraDevice_close(d) == 0); OK(closed == k + 1); was = started; OK(!others && !bad && !error && !gone); usleep(100000); OK(started == was);
    ACaptureRequest_free(q); ACaptureRequest_free(jq); ACaptureRequest_free(vq); ACaptureRequest_free(copy); ACameraOutputTarget_free(t); ACameraOutputTarget_free(jt); ACameraOutputTarget_free(ft); ACameraOutputTarget_free(tt); ACameraOutputTarget_free(vt);

    // a size that no camera has; one that the computer does not lend (host/src/senses.rs)
    void *odd = 0, *ow = 0, *oo = 0; thread = closed = 0; OK(ACameraManager_openCamera(g, id, &dcb, &d) == 0); OK(ACaptureSessionOutputContainer_remove(box, out) == 0 && ACaptureSessionOutputContainer_remove(box, jout) == 0); OK(AImageReader_new(642, 480, 35, 2, &odd) == 0 && AImageReader_getWindow(odd, &ow) == 0 && ACaptureSessionOutput_create(ow, &oo) == 0 && ACaptureSessionOutputContainer_add(box, oo) == 0);
    s = 0; OK(ACameraDevice_isSessionConfigurationSupported(d, box) == -10009); OK(ACameraDevice_createCaptureSession(d, box, &scb, &s) == -10009 && !s); ACaptureSessionOutputContainer_remove(box, oo); ACaptureSessionOutput_free(oo); AImageReader_delete(odd);
    OK(ACaptureSessionPhysicalOutput_create(w, "5", &oo) == 0 && ACaptureSessionOutputContainer_add(box, oo) == 0 && ACameraDevice_createCaptureSession(d, box, &scb, &s) == -10009); ACaptureSessionOutputContainer_remove(box, oo); ACaptureSessionOutput_free(oo);
    OK(AImageReader_new(960, 540, 35, 2, &odd) == 0 && AImageReader_getWindow(odd, &ow) == 0 && ACaptureSessionOutput_create(ow, &oo) == 0 && ACaptureSessionOutputContainer_add(box, oo) == 0 && ACameraDevice_createCaptureSession(d, box, &scb, &s) == 0 && ACameraDevice_createCaptureRequest(d, 1, &q) == 0 && ACameraOutputTarget_create(ow, &t) == 0 && ACaptureRequest_addTarget(q, t) == 0);
    capture_cb quiet = { &context }; OK(ACameraCaptureSession_setRepeatingRequest(s, &quiet, 1, &q, 0) == 0); UNTIL(error); OK(error == 3 && which == d);
    OK(ACameraCaptureSession_capture(s, 0, 1, &q, 0) == -10012);
    OK(ACameraDevice_createCaptureRequest(d, 1, &jq) == -10012); ACameraDevice_close(d);
    OK(!closed); ACameraCaptureSession_close(s); OK(closed == 1);
    ACaptureRequest_free(q); ACameraOutputTarget_free(t); ACaptureSessionOutput_free(oo); ACaptureSessionOutput_free(out); ACaptureSessionOutput_free(jout); ACaptureSessionOutput_free(sh); ACaptureSessionOutput_free(fo); ACaptureSessionOutputContainer_free(box); ACaptureSessionOutputContainer_free(box2); AImageReader_delete(odd); AImageReader_delete(far); AImageReader_delete(r); AImageReader_delete(j);

    // somebody else opens a camera: this one is gone, and whoever goes on hears why nothing comes
    ACameraManager_openCamera(g, id, &dcb, &d); go = 3; UNTIL(gone == 1); OK(which == d && ACameraDevice_createCaptureRequest(d, 1, &q) == -10002 && ACameraDevice_close(d) == 0); ACameraManager_delete(g); OK(!bad); return 0;
}
void *ANativeWindow_fromSurface(void *, void *); void ANativeWindow_release(void *);
static long worker; static char name[2];
/** 0, or the line that is wrong */
int Java_id_tinydroid_suite_Kamera_denied(void **env, void *cls) { void *r = (void *)1; if (pthread_create(&worker, 0, denied, 0)) return -1; pthread_join(worker, &r); return (int)(long)r; }
static void *run(void *x) { void *r = shoot(x); go = r ? -(int)(long)r : 4; return r; }
/** It begins, and `step` says how far it is (below 0: the line that is wrong): 2 while both views show what the camera sees, 3 when it waits for somebody to take the camera away */
int Java_id_tinydroid_suite_Kamera_begin(void **env, void *cls, int which, void *a, void *b) { name[0] = '0' + which; id = name; go = 0; void *m = dlopen("libandroid.so", 2); void *(*from)(void *, void *) = dlsym(m, "ANativeWindow_fromSurface"); tex = from(env, a); view = from(env, b); return pthread_create(&worker, 0, run, 0); }
int Java_id_tinydroid_suite_Kamera_step(void **env, void *cls, int next) { if (next) go = next; return go; }
int Java_id_tinydroid_suite_Kamera_end(void **env, void *cls) { void *r = (void *)1; pthread_join(worker, &r); void *m = dlopen("libandroid.so", 2); void (*give)(void *) = dlsym(m, "ANativeWindow_release"); give(tex); give(view); return (int)(long)r; }
