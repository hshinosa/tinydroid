// The native half of the scene "muat" (Muat.java), like the libraries of a game that loads: threads that unpack piece after piece, and on the way ask for memory,
// wake each other (mostly nobody waits), look at a number of the system, and now and then ask the kernel about a file, which only one of them may do at a time.
typedef unsigned long u64;
int pthread_create(u64 *, void *, void *(*)(void *), void *), pthread_join(u64, void **), pthread_mutex_lock(void *), pthread_mutex_unlock(void *);
void *malloc(u64), free(void *), *memcpy(void *, const void *, u64); long syscall(long, ...); unsigned __system_property_area_serial(void);
static volatile int over, nobody, other = 1; static volatile long units; static long shared[8]; static u64 who[8]; static int many;
static void *unpack(void *x) {
    static unsigned char from[8][4096]; unsigned char *a = from[(long)x], b[4096], st[256]; unsigned h = 1;
    for (long n = 0; !over; n++) {
        for (int k = 0; k < 8; k++) { memcpy(b, a, 4096); for (int i = 0; i < 4096; i += 4) h = (h ^ *(unsigned *)(b + i)) * 0x01000193; }
        void *p = malloc(64 + (h & 63)); free(p);
        syscall(98, &nobody, 129, 1, 0, 0, 0); syscall(98, &other, 128, 0, 0, 0, 0); __system_property_area_serial();
        if (n % 2 == 0) syscall(79, -100, "/system/build.prop", st, 0);
        if (n % 32 == 0) { static int lock[10]; pthread_mutex_lock(lock); shared[0]++; pthread_mutex_unlock(lock); }
        __sync_fetch_and_add(&units, 1);
    }
    return (void *)(u64)h;
}
void Java_id_tinydroid_ramai_Muat_mulai(void *env, void *cls, int n) { over = 0; many = n; for (long i = 0; i < n && i < 8; i++) pthread_create(&who[i], 0, unpack, (void *)i); }
long Java_id_tinydroid_ramai_Muat_sudah(void *env, void *cls) { return units; }
void Java_id_tinydroid_ramai_Muat_selesai(void *env, void *cls) { over = 1; for (int i = 0; i < many; i++) pthread_join(who[i], 0); }
