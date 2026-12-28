// The sensors of the device for native code (android/sensor.h). No NDK needed.
typedef unsigned long u64; typedef long i64;
void *dlopen(const char *, int), *dlsym(void *, const char *); int strcmp(const char *, const char *);
#define OK(x) do { n++; if (!(x)) return -n; } while (0)
#define F(r, name, ...) r (*name)(__VA_ARGS__) = (r (*)(__VA_ARGS__))dlsym(l, #name); OK(name != 0)
struct Event { int version, sensor, type, zero; i64 time; union { float f[16]; struct { float x, y, z; signed char status; } v; }; unsigned flags; int more[3]; };
static int called; static int hear(int fd, int events, void *data) { called += *(int *)data; return 0; }
int Java_id_tinydroid_suite_Arah_sensors(void *env, void *cls) {
    int n = 0, seven = 7; void *l = dlopen("libandroid.so", 2);
    F(void *, ALooper_prepare, int); F(int, ALooper_pollAll, int, int *, int *, void **); F(void *, ASensorManager_getInstanceForPackage, const char *); F(int, ASensorManager_getSensorList, void *, void ***); F(void *, ASensorManager_getDefaultSensor, void *, int); F(void *, ASensorManager_getDefaultSensorEx, void *, int, _Bool);
    F(void *, ASensorManager_createEventQueue, void *, void *, int, void *, void *); F(int, ASensorManager_destroyEventQueue, void *, void *); F(int, ASensorEventQueue_enableSensor, void *, void *); F(int, ASensorEventQueue_disableSensor, void *, void *); F(int, ASensorEventQueue_setEventRate, void *, void *, int); F(int, ASensorEventQueue_hasEvents, void *); F(i64, ASensorEventQueue_getEvents, void *, struct Event *, u64);
    F(const char *, ASensor_getName, void *); F(const char *, ASensor_getStringType, void *); F(int, ASensor_getType, void *); F(int, ASensor_getMinDelay, void *); F(float, ASensor_getResolution, void *); F(int, ASensor_getReportingMode, void *);
    void *loop = ALooper_prepare(0), *m = ASensorManager_getInstanceForPackage("id.tinydroid.suite"), **all, *data; int k = ASensorManager_getSensorList(m, &all), found = 0, id, ev;
    void *a = ASensorManager_getDefaultSensor(m, 1), *g = ASensorManager_getDefaultSensor(m, 4); OK(a && g && !ASensorManager_getDefaultSensor(m, 5) && !ASensorManager_getDefaultSensorEx(m, 1, 1)); for (int i = 0; i < k; i++) found += all[i] == a; OK(found == 1);
    OK(ASensor_getType(a) == 1 && !strcmp(ASensor_getStringType(a), "android.sensor.accelerometer") && ASensor_getName(a)[0] && ASensor_getMinDelay(a) == 5000 && ASensor_getResolution(a) > 0 && ASensor_getResolution(a) < 0.1f && ASensor_getReportingMode(a) == 0);
    // by a number of the looper
    OK(sizeof(struct Event) == 104); struct Event e[8]; void *q = ASensorManager_createEventQueue(m, loop, 3, 0, &seven); OK(q && ASensorEventQueue_hasEvents(q) == 0 && ASensorEventQueue_getEvents(q, e, 8) == 0); OK(ALooper_pollAll(30, 0, 0, 0) == -3);
    OK(ASensorEventQueue_enableSensor(q, a) == 0 && ASensorEventQueue_setEventRate(q, a, 10000) == 0 && ASensorEventQueue_enableSensor(q, g) == 0 && ASensorEventQueue_setEventRate(q, g, 20000) == 0);
    int na = 0, ng = 0; i64 last = 0;
    while (na < 30 || ng < 10) {
        data = 0; id = ALooper_pollAll(2000, 0, &ev, &data); OK(id == 3 && data == &seven); n--;
        for (i64 c; (c = ASensorEventQueue_getEvents(q, e, 8)) > 0;) for (int i = 0; i < c; i++) {
            if (e[i].version != 104 || e[i].v.status != 3) return -100;
            if (e[i].type == 1) { if (e[i].v.y < 9.7f || e[i].v.y > 9.9f || e[i].v.x > .1f || e[i].v.x < -.1f) return -101; if (last && (e[i].time - last) % 10000000) return -102; last = e[i].time; na++; }
            else if (e[i].type == 4) { /* (a busy computer hears late how it is held, and catches up) */ if (e[i].v.y > 20 || e[i].v.y < 0) return -103; ng++; } else return -104;
        }
    }
    OK(na >= ng); OK(ASensorEventQueue_disableSensor(q, a) == 0 && ASensorEventQueue_disableSensor(q, g) == 0); OK(ALooper_pollAll(50, 0, 0, 0) == -3); ASensorManager_destroyEventQueue(m, q);
    // by a call, once
    q = ASensorManager_createEventQueue(m, loop, 0, hear, &seven); ASensorEventQueue_enableSensor(q, a); ALooper_pollAll(500, 0, 0, 0); OK(called == 7); ASensorManager_destroyEventQueue(m, q); called = 0;
    return 0;
}
